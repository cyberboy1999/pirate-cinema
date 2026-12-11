//! Local HLS preparation for ArtPlayer. No external player or service is launched.
use crate::{
    desktop_engine::{self, StreamLease},
    VideoFile,
};
use axum::{
    extract::{Path as RoutePath, Query},
    http::{header, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
    Router,
};
use serde::Deserialize;
use std::{
    collections::HashMap,
    io::Read,
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc, Mutex, Once, OnceLock,
    },
    time::{Duration, Instant},
};

const SEGMENT: f64 = 3.0;
const WINDOW: usize = 20;
const VIDEO_ENCODING_ARGS: &[&str] = &[
    "-vf",
    "scale=trunc(iw/2)*2:trunc(ih/2)*2",
    "-c:v",
    "libx264",
    "-preset",
    "ultrafast",
    "-crf",
    "18",
    "-pix_fmt",
    "yuv420p",
    "-g",
    "9999",
    "-keyint_min",
    "1",
    "-sc_threshold",
    "0",
    "-force_key_frames",
    "expr:gte(t,n_forced*3)",
];
static SERVICE: Mutex<Option<Service>> = Mutex::new(None);
static NEXT: AtomicUsize = AtomicUsize::new(1);
static EPOCH: AtomicUsize = AtomicUsize::new(0);
static CACHE_CLEANED: Once = Once::new();
static NVENC: OnceLock<bool> = OnceLock::new();

fn nvenc_available() -> bool {
    *NVENC.get_or_init(|| {
        let Ok(mut cmd) = command() else { return false };
        let Ok(mut child) = cmd
            .args([
                "-nostdin",
                "-f",
                "lavfi",
                "-i",
                "color=size=128x128:rate=1",
                "-frames:v",
                "1",
                "-c:v",
                "h264_nvenc",
                "-forced-idr",
                "1",
                "-f",
                "null",
                "-",
            ])
            .spawn()
        else {
            return false;
        };
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            match child.try_wait() {
                Ok(Some(status)) => return status.success(),
                Ok(None) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(50))
                }
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return false;
                }
            }
        }
    })
}

fn video_encoding_args(hardware: bool) -> Vec<&'static str> {
    if !hardware {
        return VIDEO_ENCODING_ARGS.to_vec();
    }
    let mut args = vec![
        "-c:v",
        "h264_nvenc",
        "-forced-idr",
        "1",
        "-preset",
        "p4",
        "-rc",
        "vbr",
        "-cq",
        "18",
        "-b:v",
        "0",
    ];
    args.extend_from_slice(&VIDEO_ENCODING_ARGS[8..]);
    // Keep the existing pixel format and source dimensions/frame rate.
    args.splice(0..0, VIDEO_ENCODING_ARGS[..2].iter().copied());
    args
}

fn keep_segment(
    segment: usize,
    track: i64,
    index: usize,
    audio: i64,
    encoder: Option<&Encoder>,
) -> bool {
    encoder.is_some_and(|e| e.audio == track && segment >= e.start && segment < e.end)
        || track == audio && segment.abs_diff(index) <= WINDOW
}
#[derive(Default)]
struct SessionSet {
    items: HashMap<String, Arc<Video>>,
    active: Option<String>,
    pending: Option<String>,
}
type Sessions = Arc<Mutex<SessionSet>>;
struct Service {
    endpoint: String,
    task: tokio::task::JoinHandle<()>,
    sessions: Sessions,
}
struct Encoder {
    child: Child,
    start: usize,
    end: usize,
    audio: i64,
    hardware: bool,
}
impl Drop for Encoder {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
struct Video {
    source: String,
    dir: PathBuf,
    probe: Probe,
    encoder: Mutex<Option<Encoder>>,
    closed: AtomicBool,
    hardware_failed: AtomicBool,
    _stream: StreamLease,
}
impl Drop for Video {
    fn drop(&mut self) {
        self.stop();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}
#[derive(Clone, Debug)]
struct Probe {
    uhd: bool,
    duration: f64,
    tracks: Vec<serde_json::Value>,
}
#[derive(Deserialize, Default)]
struct Options {
    audio: Option<i64>,
}

pub fn executable() -> Result<PathBuf, String> {
    let beside = std::env::current_exe()
        .map_err(|e| e.to_string())?
        .parent()
        .ok_or("Папка приложения недоступна")?
        .join("ffmpeg/ffmpeg.exe");
    if beside.is_file() {
        return Ok(beside);
    }
    if let Some(path) = std::env::var_os("PIRATE_CINEMA_FFMPEG") {
        let path = PathBuf::from(path);
        if path.is_file() {
            return Ok(path);
        }
    }
    #[cfg(not(windows))]
    for path in ["/usr/bin/ffmpeg", "/usr/local/bin/ffmpeg"] {
        if std::path::Path::new(path).is_file() {
            return Ok(path.into());
        }
    }
    Err("Локальный FFmpeg не найден рядом с приложением".into())
}
fn command() -> Result<Command, String> {
    let mut cmd = Command::new(executable()?);
    configure_local_transport(&mut cmd);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    Ok(cmd)
}
fn probe(source: &str, epoch: usize) -> Result<Probe, String> {
    let mut cmd = command()?;
    let mut child = cmd
        .args([
            "-hide_banner",
            "-nostdin",
            "-rw_timeout",
            "60000000",
            "-i",
            source,
        ])
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let stderr = child.stderr.take().ok_or("Нет вывода FFmpeg")?;
    let reader = std::thread::spawn(move || {
        let mut text = Vec::new();
        let mut source = stderr;
        let mut buf = [0u8; 8192];
        while let Ok(n) = source.read(&mut buf) {
            if n == 0 {
                break;
            }
            if text.len() < 1024 * 1024 {
                text.extend_from_slice(&buf[..n]);
            }
        }
        String::from_utf8_lossy(&text).into_owned()
    });
    let deadline = Instant::now() + Duration::from_secs(90);
    loop {
        if child.try_wait().map_err(|e| e.to_string())?.is_some() {
            break;
        }
        if EPOCH.load(Ordering::Acquire) != epoch {
            let _ = child.kill();
            let _ = child.wait();
            let _ = reader.join();
            return Err("Подготовка воспроизведения отменена".into());
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            let _ = reader.join();
            return Err("Не получены параметры видео за 90 секунд. Раздача не успела отдать данные для запуска.".into());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let output = reader.join().map_err(|_| "Ошибка чтения FFmpeg")?;
    parse_probe(&output).map_err(|error| {
        if output.contains("Error number -138") || output.to_ascii_lowercase().contains("connection timed out") {
            let details=source.split("/torrents/").nth(1).and_then(|tail|tail.split('/').next()).map(desktop_engine::network_diagnostic).unwrap_or_default();
            return format!("Тайм-аут чтения торрент-потока: за 60 секунд не поступили необходимые данные видео. {details}");
        }
        let tail = output
            .lines()
            .rev()
            .take(3)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect::<Vec<_>>()
            .join(" · ");
        if tail.is_empty() {
            error
        } else {
            format!("{error}: {tail}")
        }
    })
}
fn parse_probe(text: &str) -> Result<Probe, String> {
    let time = text
        .split("Duration: ")
        .nth(1)
        .and_then(|s| s.split(',').next())
        .ok_or("FFmpeg не определил длительность")?;
    let parts = time
        .trim()
        .split(':')
        .map(str::parse::<f64>)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| "Неизвестная длительность видео")?;
    if parts.len() != 3 {
        return Err("Некорректная длительность".into());
    }
    let duration = parts[0] * 3600.0 + parts[1] * 60.0 + parts[2];
    if !duration.is_finite() || !(0.0..=172800.0).contains(&duration) || duration == 0.0 {
        return Err("Неподдерживаемая длительность видео".into());
    }
    let mut tracks = Vec::new();
    let lines = text.lines().collect::<Vec<_>>();
    for (line_number, line) in lines
        .iter()
        .enumerate()
        .filter(|(_, s)| s.contains(": Audio:"))
    {
        let Some(rest) = line.split("Stream #0:").nth(1) else {
            continue;
        };
        let index = rest
            .chars()
            .take_while(char::is_ascii_digit)
            .collect::<String>()
            .parse::<i64>()
            .map_err(|_| "Некорректная звуковая дорожка")?;
        let lang = rest
            .split('(')
            .nth(1)
            .and_then(|s| s.split(')').next())
            .unwrap_or("");
        let mut title = None;
        let mut language = lang.to_owned();
        let mut metadata = false;
        for next in lines.iter().skip(line_number + 1) {
            let next = next.trim();
            if next.starts_with("Stream #")
                || next.starts_with("Chapter #")
                || next.starts_with("Output #")
            {
                break;
            }
            if next == "Metadata:" {
                metadata = true;
                continue;
            }
            if next == "Side data:" {
                break;
            }
            if !metadata {
                continue;
            }
            if let Some((key, value)) = next.split_once(':') {
                let value = value.trim();
                if value.is_empty() {
                    continue;
                }
                match key.trim().to_ascii_lowercase().as_str() {
                    "title" => title = Some(value.chars().take(256).collect::<String>()),
                    "language" => language = value.chars().take(32).collect(),
                    _ => {}
                }
            }
        }
        let title = title.unwrap_or_else(|| format!("Дорожка {}", tracks.len() + 1));
        tracks.push(
            serde_json::json!({"Type":"audio","Index":index,"Language":language,"Title":title}),
        );
    }
    if !text.contains(": Video:") {
        return Err("В раздаче не найден видеопоток".into());
    }
    let uhd = text
        .lines()
        .filter(|line| line.contains(": Video:"))
        .any(|line| {
            line.split(|c: char| c.is_whitespace() || c == ',')
                .any(|part| {
                    part.split_once('x').is_some_and(|(w, h)| {
                        w.parse::<u32>().is_ok_and(|w| w >= 3000)
                            && h.parse::<u32>().is_ok_and(|h| h >= 1600)
                    })
                })
        });
    Ok(Probe {
        duration,
        tracks,
        uhd,
    })
}
fn playlist(duration: f64, audio: i64) -> String {
    let count = (duration / SEGMENT).ceil() as usize;
    let mut text=String::from("#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-TARGETDURATION:3\n#EXT-X-MEDIA-SEQUENCE:0\n#EXT-X-PLAYLIST-TYPE:VOD\n#EXT-X-INDEPENDENT-SEGMENTS\n");
    for index in 0..count {
        text.push_str(&format!(
            "#EXTINF:{:.6},\nsegment-{index:06}.ts?audio={audio}\n",
            (duration - index as f64 * SEGMENT).min(SEGMENT)
        ));
    }
    text.push_str("#EXT-X-ENDLIST\n");
    text
}
impl Video {
    fn stop(&self) {
        self.closed.store(true, Ordering::Release);
        if let Ok(mut encoder) = self.encoder.lock() {
            encoder.take();
        }
    }
    fn audio(&self, requested: Option<i64>) -> Result<i64, String> {
        let default = self
            .probe
            .tracks
            .first()
            .and_then(|v| v["Index"].as_i64())
            .unwrap_or(-1);
        let audio = requested.unwrap_or(default);
        if audio == -1 && self.probe.tracks.is_empty()
            || self
                .probe
                .tracks
                .iter()
                .any(|v| v["Index"].as_i64() == Some(audio))
        {
            Ok(audio)
        } else {
            Err("Звуковая дорожка не найдена".into())
        }
    }
    fn path(&self, index: usize, audio: i64) -> PathBuf {
        self.dir
            .join(audio.to_string())
            .join(format!("segment-{index:06}.ts"))
    }
    fn ensure(&self, index: usize, audio: i64) -> Result<(), String> {
        if self.closed.load(Ordering::Acquire) {
            return Err("Воспроизведение закрыто".into());
        }
        if index >= (self.probe.duration / SEGMENT).ceil() as usize {
            return Err("Сегмент вне видео".into());
        }
        let mut encoder = self
            .encoder
            .lock()
            .map_err(|_| "Состояние кодировщика повреждено")?;
        if self.closed.load(Ordering::Acquire) {
            return Err("Воспроизведение закрыто".into());
        }
        self.evict(index, audio, encoder.as_ref());
        if self.path(index, audio).is_file() {
            return Ok(());
        }
        if let Some(previous) = encoder.as_mut() {
            if previous.hardware
                && matches!(previous.child.try_wait(), Ok(Some(status)) if !status.success())
            {
                self.hardware_failed.store(true, Ordering::Release);
            }
        }
        if encoder.as_mut().is_some_and(|e| {
            e.audio == audio
                && index >= e.start
                && index < e.end
                && matches!(e.child.try_wait(), Ok(None))
        }) {
            return Ok(());
        }
        encoder.take();
        let dir = self.dir.join(audio.to_string());
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let start = index;
        let seconds = start as f64 * SEGMENT;
        let window = (self.probe.duration - seconds).min(WINDOW as f64 * SEGMENT);
        let mut cmd = command()?;
        cmd.args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-nostdin",
            "-y",
            "-rw_timeout",
            "60000000",
            "-ss",
            &seconds.to_string(),
            "-i",
            &self.source,
            "-t",
            &window.to_string(),
            "-map",
            "0:v:0",
        ]);
        if audio >= 0 {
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
        } else {
            cmd.arg("-an");
        }
        let hardware =
            self.probe.uhd && !self.hardware_failed.load(Ordering::Acquire) && nvenc_available();
        cmd.args(video_encoding_args(hardware))
            .args([
                "-output_ts_offset",
                &seconds.to_string(),
                "-f",
                "hls",
                "-hls_time",
                "3",
                "-hls_playlist_type",
                "vod",
                "-hls_flags",
                "temp_file+independent_segments",
                "-start_number",
                &start.to_string(),
                "-hls_segment_filename",
            ])
            .arg(dir.join("segment-%06d.ts"))
            .arg(dir.join("work.m3u8"));
        let child = cmd
            .spawn()
            .map_err(|e| format!("Не удалось подготовить HLS: {e}"))?;
        *encoder = Some(Encoder {
            child,
            start,
            end: start + WINDOW,
            audio,
            hardware,
        });
        Ok(())
    }

    fn evict(&self, index: usize, audio: i64, encoder: Option<&Encoder>) {
        let Ok(dirs) = std::fs::read_dir(&self.dir) else {
            return;
        };
        for dir in dirs.flatten() {
            let Ok(track) = dir.file_name().to_string_lossy().parse::<i64>() else {
                continue;
            };
            let Ok(files) = std::fs::read_dir(dir.path()) else {
                continue;
            };
            for file in files.flatten() {
                let name = file.file_name();
                let name = name.to_string_lossy();
                let Some(segment) = name
                    .strip_prefix("segment-")
                    .and_then(|s| s.strip_suffix(".ts"))
                    .and_then(|s| s.parse::<usize>().ok())
                else {
                    continue;
                };
                if !keep_segment(segment, track, index, audio, encoder) {
                    let _ = std::fs::remove_file(file.path());
                }
            }
        }
    }
}
fn reply(status: StatusCode, kind: &'static str, body: Vec<u8>) -> Response {
    (
        status,
        [
            (header::CONTENT_TYPE, kind),
            (header::ACCESS_CONTROL_ALLOW_ORIGIN, "*"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        body,
    )
        .into_response()
}
async fn route(
    axum::extract::State(sessions): axum::extract::State<Sessions>,
    RoutePath((id, asset)): RoutePath<(String, String)>,
    Query(options): Query<Options>,
) -> Response {
    let video = sessions
        .lock()
        .ok()
        .and_then(|sessions| sessions.items.get(&id).cloned());
    let Some(video) = video else {
        return reply(
            StatusCode::NOT_FOUND,
            "text/plain",
            b"Closed playback".to_vec(),
        );
    };
    if asset == "probe" {
        return reply(
            StatusCode::OK,
            "application/json",
            serde_json::to_vec(
                &serde_json::json!({"Tracks":video.probe.tracks,"Duration":video.probe.duration}),
            )
            .unwrap(),
        );
    }
    if asset == "heartbeat" {
        return reply(StatusCode::OK, "application/json", b"{}".to_vec());
    }
    let audio = match video.audio(options.audio) {
        Ok(v) => v,
        Err(e) => return reply(StatusCode::BAD_REQUEST, "text/plain", e.into_bytes()),
    };
    if asset == "master.m3u8" {
        if video.closed.load(Ordering::Acquire) {
            return reply(StatusCode::GONE, "text/plain", b"Closed playback".to_vec());
        }
        let retired = if let Ok(mut sessions) = sessions.lock() {
            if !sessions
                .items
                .get(&id)
                .is_some_and(|current| Arc::ptr_eq(current, &video))
                || video.closed.load(Ordering::Acquire)
            {
                return reply(StatusCode::GONE, "text/plain", b"Closed playback".to_vec());
            }
            if sessions.pending.as_deref() == Some(&id) {
                sessions.active = Some(id.clone());
                sessions.pending = None;
                let stale = sessions
                    .items
                    .keys()
                    .filter(|key| *key != &id)
                    .cloned()
                    .collect::<Vec<_>>();
                stale
                    .into_iter()
                    .filter_map(|key| sessions.items.remove(&key))
                    .collect::<Vec<_>>()
            } else if sessions.active.as_deref() == Some(&id) {
                Vec::new()
            } else {
                return reply(StatusCode::GONE, "text/plain", b"Closed playback".to_vec());
            }
        } else {
            Vec::new()
        };
        for old in retired {
            old.stop();
        }
        return reply(
            StatusCode::OK,
            "application/vnd.apple.mpegurl",
            playlist(video.probe.duration, audio).into_bytes(),
        );
    }
    let index = asset
        .strip_prefix("segment-")
        .and_then(|s| s.strip_suffix(".ts"))
        .and_then(|s| s.parse::<usize>().ok());
    let Some(index) = index else {
        return reply(StatusCode::NOT_FOUND, "text/plain", Vec::new());
    };
    let selected = video.clone();
    match tokio::task::spawn_blocking(move || selected.ensure(index, audio)).await {
        Ok(Ok(())) => {}
        _ => {
            return reply(
                StatusCode::BAD_GATEWAY,
                "text/plain",
                b"HLS preparation failed".to_vec(),
            )
        }
    }
    let deadline = tokio::time::Instant::now() + Duration::from_secs(60);
    loop {
        if video.closed.load(Ordering::Acquire) {
            return reply(StatusCode::GONE, "text/plain", b"Closed playback".to_vec());
        }
        let path = video.path(index, audio);
        if let Ok(meta) = std::fs::metadata(&path) {
            if meta.len() > 128 * 1024 * 1024 {
                return reply(StatusCode::PAYLOAD_TOO_LARGE, "text/plain", Vec::new());
            }
            if let Ok(bytes) = std::fs::read(path) {
                return reply(StatusCode::OK, "video/mp2t", bytes);
            }
        }
        if tokio::time::Instant::now() >= deadline {
            return reply(
                StatusCode::GATEWAY_TIMEOUT,
                "text/plain",
                b"Segment timeout".to_vec(),
            );
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
        // Re-enter ensure only after hardware failure, not on every file poll.
        let failed = video.encoder.lock().ok().is_some_and(|mut encoder| {
            encoder.as_mut().is_some_and(|e| {
                e.hardware && matches!(e.child.try_wait(), Ok(Some(status)) if !status.success())
            })
        });
        if failed {
            let selected = video.clone();
            if !matches!(
                tokio::task::spawn_blocking(move || selected.ensure(index, audio)).await,
                Ok(Ok(()))
            ) {
                return reply(
                    StatusCode::BAD_GATEWAY,
                    "text/plain",
                    b"HLS preparation failed".to_vec(),
                );
            }
        }
    }
}
pub fn epoch() -> usize {
    EPOCH.load(Ordering::Acquire)
}

pub fn prepare(hash: &str, file: &VideoFile) -> Result<(String, String, String), String> {
    prepare_at(hash, file, epoch())
}

pub fn prepare_at(
    hash: &str,
    file: &VideoFile,
    expected_epoch: usize,
) -> Result<(String, String, String), String> {
    let epoch = expected_epoch;
    if EPOCH.load(Ordering::Acquire) != epoch {
        return Err("Подготовка воспроизведения отменена".into());
    }
    CACHE_CLEANED.call_once(|| {
        if let Ok(profile) = desktop_engine::profile_dir() {
            let _ = std::fs::remove_dir_all(profile.join("web-hls"));
        }
    });
    let stream = StreamLease::new(hash)?;
    if EPOCH.load(Ordering::Acquire) != epoch {
        return Err("Подготовка воспроизведения отменена".into());
    }
    let source = desktop_engine::stream_url("", hash, file)?;
    if EPOCH.load(Ordering::Acquire) != epoch {
        return Err("Подготовка воспроизведения отменена".into());
    }
    let probe = probe(&source, epoch)?;
    let dir = desktop_engine::profile_dir()?.join("web-hls").join(format!(
        "{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let video = Arc::new(Video {
        source,
        dir,
        probe,
        encoder: Mutex::new(None),
        closed: AtomicBool::new(false),
        hardware_failed: AtomicBool::new(false),
        _stream: stream,
    });
    let mut service = SERVICE.lock().map_err(|_| "Состояние HLS повреждено")?;
    if EPOCH.load(Ordering::Acquire) != epoch {
        return Err("Подготовка воспроизведения отменена".into());
    }
    if service.is_none() {
        let sessions = Arc::new(Mutex::new(SessionSet::default()));
        let state = sessions.clone();
        let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).map_err(|e| e.to_string())?;
        let port = listener.local_addr().map_err(|e| e.to_string())?.port();
        listener.set_nonblocking(true).map_err(|e| e.to_string())?;
        let task = desktop_engine::runtime()?.spawn(async move {
            if let Ok(listener) = tokio::net::TcpListener::from_std(listener) {
                let app = Router::new()
                    .route("/watch/{id}/{asset}", get(route))
                    .with_state(state);
                let _ = axum::serve(listener, app).await;
            }
        });
        *service = Some(Service {
            endpoint: format!("http://127.0.0.1:{port}"),
            task,
            sessions,
        });
    }
    let service = service.as_mut().unwrap();
    let id = format!(
        "{}-{}-{}",
        hash,
        file.id,
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    );
    let mut sessions = service
        .sessions
        .lock()
        .map_err(|_| "Состояние HLS повреждено")?;
    let pending = sessions.pending.take();
    let stale_pending = pending
        .filter(|pending| sessions.active.as_ref() != Some(pending))
        .and_then(|pending| sessions.items.remove(&pending));
    if let Some(video) = stale_pending {
        video.stop();
    }
    sessions.pending = Some(id.clone());
    sessions.items.insert(id.clone(), video);
    let base = format!("{}/watch/{id}", service.endpoint);
    Ok((
        format!("{base}/master.m3u8"),
        format!("{base}/probe"),
        format!("{base}/heartbeat"),
    ))
}

pub fn release(manifest_url: &str) {
    let Some(id) = manifest_url
        .split('?')
        .next()
        .and_then(|url| url.strip_suffix("/master.m3u8"))
        .and_then(|url| url.rsplit('/').next())
    else {
        return;
    };
    let video = SERVICE.lock().ok().and_then(|service| {
        let sessions = &service.as_ref()?.sessions;
        let mut sessions = sessions.lock().ok()?;
        if sessions.active.as_deref() == Some(id) {
            sessions.active = None;
        }
        if sessions.pending.as_deref() == Some(id) {
            sessions.pending = None;
        }
        sessions.items.remove(id)
    });
    if let Some(video) = video {
        video.stop();
    }
}

pub fn close() {
    EPOCH.fetch_add(1, Ordering::AcqRel);
    if let Ok(mut service) = SERVICE.lock() {
        if let Some(service) = service.take() {
            service.task.abort();
            if let Ok(mut sessions) = service.sessions.lock() {
                for video in sessions.items.values() {
                    video.stop();
                }
                sessions.items.clear();
                sessions.active = None;
                sessions.pending = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn audio_titles_belong_to_their_streams() {
        let info = parse_probe("Duration: 00:01:00.00, start: 0\nStream #0:0: Video: h264\n    Metadata:\n      title : Video title\nStream #0:2(rus): Audio: aac\n    Metadata:\n      title : Студия: Дубляж\nStream #0:4(eng): Audio: ac3\n    Metadata:\n      title : Original\nStream #0:5: Audio: aac\nStream #0:6: Subtitle: srt\n    Metadata:\n      title : Subtitles").unwrap();
        assert_eq!(info.tracks[0]["Title"], "Студия: Дубляж");
        assert_eq!(info.tracks[0]["Language"], "rus");
        assert_eq!(info.tracks[1]["Title"], "Original");
        assert_eq!(info.tracks[1]["Index"], 4);
        assert_eq!(info.tracks[2]["Title"], "Дорожка 3");
    }
    #[test]
    fn probe_and_vod_seek_timeline() {
        let info=parse_probe("Duration: 00:01:02.50, start: 0\nStream #0:0: Video: h264\nStream #0:2(rus): Audio: aac").unwrap();
        assert_eq!(info.duration, 62.5);
        assert_eq!(info.tracks[0]["Index"], 2);
        let text = playlist(info.duration, 2);
        assert!(text.contains("#EXTINF:2.500000"));
        assert!(text.contains("segment-000020.ts?audio=2"));
        assert!(text.ends_with("#EXT-X-ENDLIST\n"));
        assert!(parse_probe("Duration: N/A").is_err());
    }

    #[test]
    fn hls_keeps_source_frame_rate_and_uses_transparent_quality() {
        assert!(!VIDEO_ENCODING_ARGS.contains(&"-r"));
        assert_eq!(
            VIDEO_ENCODING_ARGS
                .windows(2)
                .find(|pair| pair[0] == "-crf")
                .map(|pair| pair[1]),
            Some("18")
        );
    }

    #[test]
    fn hardware_encoding_preserves_timeline_and_quality() {
        let args = video_encoding_args(true);
        assert!(args.windows(2).any(|p| p == ["-cq", "18"]));
        assert!(args.windows(2).any(|p| p == ["-c:v", "h264_nvenc"]));
        assert!(args
            .windows(2)
            .any(|p| p == ["-force_key_frames", "expr:gte(t,n_forced*3)"]));
        assert!(!args.contains(&"-r"));
        assert_eq!(video_encoding_args(false), VIDEO_ENCODING_ARGS);
    }

    #[test]
    fn cache_retains_only_nearby_selected_track() {
        assert!(keep_segment(80, 2, 100, 2, None));
        assert!(keep_segment(120, 2, 100, 2, None));
        assert!(!keep_segment(79, 2, 100, 2, None));
        assert!(!keep_segment(100, 3, 100, 2, None));
        assert!(!keep_segment(usize::MAX, 2, 0, 2, None));
    }
}

/// FFmpeg input is always our numeric loopback server, never a public URL.
pub(crate) fn configure_local_transport(command: &mut Command) {
    for name in [
        "http_proxy",
        "HTTP_PROXY",
        "https_proxy",
        "HTTPS_PROXY",
        "all_proxy",
        "ALL_PROXY",
    ] {
        command.env_remove(name);
    }
    command.env("no_proxy", "127.0.0.1,localhost,::1");
    command.env("NO_PROXY", "127.0.0.1,localhost,::1");
}

#[cfg(test)]
mod local_transport_tests {
    use super::*;
    #[test]
    fn ffmpeg_loopback_does_not_inherit_proxy() {
        let mut command = Command::new("ffmpeg");
        command.env("http_proxy", "http://127.0.0.1:9");
        configure_local_transport(&mut command);
        let value = command
            .get_envs()
            .find(|(name, _)| *name == std::ffi::OsStr::new("http_proxy"))
            .unwrap()
            .1;
        assert!(value.is_none());
    }
}
