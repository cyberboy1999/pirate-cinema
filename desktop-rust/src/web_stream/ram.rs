//! Bounded segment storage for experimental FX streams. The quota follows the
//! response body, so evicting an in-flight response does not return its slot.
use super::{command, nvenc_available, reply, video_encoding_args, Video, SEGMENT};
use crate::ram_budget;
use axum::{
    body::Bytes,
    http::{header, StatusCode},
    response::{IntoResponse, Response},
};
use std::{
    collections::VecDeque,
    io::Read,
    process::{Child, Stdio},
    sync::{
        atomic::{AtomicU64, AtomicUsize, Ordering},
        Arc, LazyLock, Mutex,
    },
    thread,
    time::{Duration, Instant},
};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

const CACHE_ENTRIES: usize = 2;
static SLOTS: LazyLock<Arc<Semaphore>> =
    LazyLock::new(|| Arc::new(Semaphore::new(ram_budget::HLS_SLOTS)));
static USED: AtomicUsize = AtomicUsize::new(0);
static SEGMENTS: AtomicU64 = AtomicU64::new(0);

pub(super) fn stats_json() -> serde_json::Value {
    let used = USED.load(Ordering::Acquire);
    serde_json::json!({
        "used_bytes": used,
        "limit_bytes": ram_budget::hls_limit_bytes(),
        "headroom_bytes": ram_budget::hls_limit_bytes().saturating_sub(used),
        "segments": SEGMENTS.load(Ordering::Relaxed),
        "slots_available": SLOTS.available_permits(),
    })
}

type Key = (i64, usize);

#[derive(Default)]
pub(super) struct Cache {
    entries: Mutex<VecDeque<(Key, Bytes)>>,
    encode: Arc<tokio::sync::Mutex<()>>,
}

impl Cache {
    pub(super) fn clear(&self) {
        self.entries.lock().unwrap().clear();
    }

    fn get(&self, key: Key) -> Option<Bytes> {
        let mut entries = self.entries.lock().unwrap();
        let index = entries.iter().position(|(id, _)| *id == key)?;
        let entry = entries.remove(index)?;
        let data = entry.1.clone();
        entries.push_back(entry);
        Some(data)
    }

    fn make_room(&self) {
        let mut entries = self.entries.lock().unwrap();
        while entries.len() >= CACHE_ENTRIES
            || (!entries.is_empty() && SLOTS.available_permits() == 0)
        {
            entries.pop_front();
        }
    }
}

struct Segment {
    bytes: Box<[u8]>,
    len: usize,
    charged: usize,
    _slot: OwnedSemaphorePermit,
}

impl Drop for Segment {
    fn drop(&mut self) {
        USED.fetch_sub(self.bytes.len(), Ordering::AcqRel);
        ram_budget::release(self.charged);
    }
}

impl AsRef<[u8]> for Segment {
    fn as_ref(&self) -> &[u8] {
        &self.bytes[..self.len]
    }
}

struct ChildGuard(Child);

impl Drop for ChildGuard {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn encode(
    video: &Video,
    index: usize,
    audio: i64,
    segment: &mut Segment,
    hardware: bool,
) -> Result<(), String> {
    let start = (index as f64 * SEGMENT).to_string();
    let mut cmd = command()?;
    cmd.args([
        "-hide_banner",
        "-loglevel",
        "error",
        "-nostdin",
        "-rw_timeout",
        "50000000",
        "-ss",
        &start,
    ]);
    crate::media_input::append(&mut cmd, &video.source);
    cmd.args(["-t", "3", "-map", "0:v:0"]);
    if audio < 0 {
        cmd.arg("-an");
    } else {
        cmd.args([
            "-map",
            &format!("0:{audio}"),
            "-c:a",
            "aac",
            "-b:a",
            "160k",
            "-ac",
            "2",
        ]);
    }
    let mut child = ChildGuard(
        cmd.args(video_encoding_args(hardware))
            .args([
                "-maxrate",
                "24000k",
                "-bufsize",
                "12000k",
                "-output_ts_offset",
                &start,
                "-muxdelay",
                "0",
                "-muxpreload",
                "0",
                "-f",
                "mpegts",
                "pipe:1",
            ])
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|error| error.to_string())?,
    );
    let mut pipe = child.0.stdout.take().ok_or("FFmpeg stdout unavailable")?;
    let deadline = Instant::now() + Duration::from_secs(60);
    let result = thread::scope(|scope| {
        let reader = scope.spawn(|| {
            segment.len = 0;
            while segment.len < segment.bytes.len() {
                let count = pipe.read(&mut segment.bytes[segment.len..])?;
                if count == 0 {
                    break;
                }
                segment.len += count;
            }
            drop(pipe);
            Ok::<_, std::io::Error>(())
        });
        let status = loop {
            match child.0.try_wait() {
                Ok(Some(status)) => break Ok(status),
                Ok(None) if !video.closed.load(Ordering::Acquire) && Instant::now() < deadline => {
                    thread::sleep(Duration::from_millis(20));
                }
                Ok(None) => {
                    let _ = child.0.kill();
                    let _ = child.0.wait();
                    break Err("FFmpeg segment cancelled or timed out".to_string());
                }
                Err(error) => {
                    let _ = child.0.kill();
                    let _ = child.0.wait();
                    break Err(error.to_string());
                }
            }
        };
        reader
            .join()
            .map_err(|_| "HLS reader panicked".to_string())?
            .map_err(|error| error.to_string())?;
        status
    })?;
    if !result.success() || segment.len == 0 || segment.len == segment.bytes.len() {
        return Err("FFmpeg segment failed or exceeded its RAM slot".into());
    }
    Ok(())
}

async fn get_segment(video: Arc<Video>, index: usize, audio: i64) -> Result<Bytes, String> {
    let key = (audio, index);
    let cache = &video.ram;
    if let Some(bytes) = cache.get(key) {
        return Ok(bytes);
    }
    let guard = cache.encode.clone().lock_owned().await;
    if video.closed.load(Ordering::Acquire) {
        return Err("Playback closed".into());
    }
    if let Some(bytes) = cache.get(key) {
        return Ok(bytes);
    }
    cache.make_room();
    let slot = tokio::time::timeout(Duration::from_secs(5), SLOTS.clone().acquire_owned())
        .await
        .map_err(|_| "HLS RAM budget is busy")?
        .map_err(|_| "HLS RAM budget closed")?;
    tokio::task::spawn_blocking(move || {
        let _guard = guard;
        if video.closed.load(Ordering::Acquire) {
            return Err("Playback closed".into());
        }
        // Charge the full segment slot against the shared ledger. The slot
        // scales down for small user limits; backpressure waits for
        // watched/evicted segments to release memory rather than allocating
        // past the global cap.
        let slot_bytes = ram_budget::hls_segment_bytes(ram_budget::limit_bytes());
        loop {
            if video.closed.load(Ordering::Acquire) {
                return Err("Playback closed".into());
            }
            if ram_budget::try_reserve(slot_bytes) {
                break;
            }
            thread::sleep(Duration::from_millis(25));
        }
        USED.fetch_add(slot_bytes, Ordering::AcqRel);
        SEGMENTS.fetch_add(1, Ordering::Relaxed);
        let mut segment = Segment {
            bytes: vec![0; slot_bytes].into_boxed_slice(),
            len: 0,
            charged: slot_bytes,
            _slot: slot,
        };
        let hardware =
            video.probe.uhd && !video.hardware_failed.load(Ordering::Acquire) && nvenc_available();
        if let Err(error) = encode(&video, index, audio, &mut segment, hardware) {
            if !hardware || video.closed.load(Ordering::Acquire) {
                return Err(error);
            }
            video.hardware_failed.store(true, Ordering::Release);
            encode(&video, index, audio, &mut segment, false)?;
        }
        let bytes = Bytes::from_owner(segment);
        let cache = &video.ram;
        let mut entries = cache.entries.lock().unwrap();
        if video.closed.load(Ordering::Acquire) {
            return Err("Playback closed".into());
        }
        entries.push_back((key, bytes.clone()));
        Ok(bytes)
    })
    .await
    .map_err(|error| error.to_string())?
}

pub(super) async fn serve(video: Arc<Video>, index: usize, audio: i64) -> Response {
    if index >= (video.probe.duration / SEGMENT).ceil() as usize {
        return reply(StatusCode::NOT_FOUND, "text/plain", Vec::new());
    }
    match get_segment(video.clone(), index, audio).await {
        Ok(bytes) => (
            [
                (header::CONTENT_TYPE, "video/mp2t"),
                (header::ACCESS_CONTROL_ALLOW_ORIGIN, "*"),
                (header::CACHE_CONTROL, "no-store"),
            ],
            bytes,
        )
            .into_response(),
        Err(_) if video.closed.load(Ordering::Acquire) => {
            reply(StatusCode::GONE, "text/plain", b"Closed playback".to_vec())
        }
        Err(error) => {
            eprintln!("HLS RAM: {error}");
            reply(StatusCode::BAD_GATEWAY, "text/plain", error.into_bytes())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn evicted_response_keeps_its_slot_until_the_last_reader_drops() {
        USED.fetch_add(1, Ordering::AcqRel);
        let slots = Arc::new(Semaphore::new(1));
        let segment = Segment {
            bytes: Box::new([0]),
            len: 1,
            charged: 0,
            _slot: slots.clone().try_acquire_owned().unwrap(),
        };
        let data = Bytes::from_owner(segment);
        let cache = Cache::default();
        cache
            .entries
            .lock()
            .unwrap()
            .push_back(((0, 0), data.clone()));
        cache.clear();
        assert_eq!(slots.available_permits(), 0);
        drop(data);
        assert_eq!(slots.available_permits(), 1);
    }
}
