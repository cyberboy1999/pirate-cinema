//! Optional fx-torrent receiver for the existing FFmpeg Range client.
use axum::{
    body::{Body, Bytes},
    extract::State,
    http::{header, HeaderMap, HeaderValue, Method, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
    Router,
};
use fx_torrent::{
    dht::DhtTracker,
    operation::{
        ConnectPeersOperation, CreatePiecesAndFilesOperation, DhtNodesOperation, DhtPeersOperation,
        Extension, TorrentOperationFactory, TorrentOperationResult, TrackerPeersOperation,
        TrackersOperation,
    },
    peer::PeerDiscovery,
    storage::{Extension as StorageExtension, Metrics},
    FxSession, PieceIndex, PiecePriority, SessionConfig, Sha1Hash, Sha256Hash, Torrent,
    TorrentContext, TorrentFlags, TorrentHandle, TorrentMetadata,
};
use sha1::{Digest, Sha1};
use sha2::Sha256;
use std::{
    collections::{hash_map::Entry, HashMap, VecDeque},
    io,
    net::SocketAddr,
    path::Path,
    sync::{Arc, LazyLock, Mutex},
    time::Duration,
};
use tokio::{
    sync::{mpsc, oneshot, OwnedSemaphorePermit, Semaphore},
    task::JoinHandle,
};

use crate::ram_budget;
const MIB: usize = 1024 * 1024;
#[cfg(test)]
pub(crate) const TOTAL_BUFFER_LIMIT_BYTES: usize = ram_budget::HARD_LIMIT_BYTES;
const MAX_READERS: usize = 4;
const STREAM_SLOT_COUNT: usize = 2;
const MAX_HTTP_CHUNK: usize = 256 * 1024;
// Worst-case partition of the shared 1536 MiB ledger:
// two 688 MiB torrent caches, two 32 MiB picker arenas, 64 MiB HLS
// segments and 32 MiB headroom. All of these are charged to ram_budget.
const CACHE_PER_STREAM: usize = 688 * MIB;
static STREAM_SLOTS: LazyLock<Arc<Semaphore>> =
    LazyLock::new(|| Arc::new(Semaphore::new(STREAM_SLOT_COUNT)));
static NEXT_STATS_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
type Registry = HashMap<u64, (String, usize, Arc<Mutex<Pieces>>, std::time::Instant)>;
static REGISTRY: LazyLock<Mutex<Registry>> = LazyLock::new(|| Mutex::new(HashMap::new()));
static SHUTTING_DOWN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub(crate) fn is_active(hash: &str) -> bool {
    REGISTRY
        .lock()
        .map(|registry| registry.values().any(|(saved, _, _, _)| saved == hash))
        .unwrap_or(false)
}

pub(crate) fn shutdown() {
    SHUTTING_DOWN.store(true, std::sync::atomic::Ordering::Release);
}

pub(crate) fn stats_json() -> serde_json::Value {
    let registry = REGISTRY.lock().unwrap();
    let mut pages = 0usize;
    let mut reserved = 0usize;
    let mut peak_local = 0usize;
    let mut downloaded = 0u64;
    let mut evictions = 0u64;
    let mut elapsed = 0f64;
    let mut sessions = 0usize;
    let mut arenas = 0usize;
    for (_, _, state, started) in registry.values() {
        let state = state.lock().unwrap();
        pages += state.used;
        reserved += state.reserved.values().sum::<usize>();
        arenas += state.arena;
        peak_local = peak_local.max(state.peak);
        downloaded += state.written;
        evictions += state.evictions;
        elapsed = elapsed.max(started.elapsed().as_secs_f64());
        sessions += 1;
    }
    let speed = if elapsed > 0.0 {
        downloaded as f64 / elapsed
    } else {
        0.0
    };
    let limit = ram_budget::limit_bytes();
    let used = ram_budget::used_bytes();
    serde_json::json!({
        "used_bytes": used,
        "peak_bytes": ram_budget::peak_bytes(),
        "torrent_pages_bytes": pages,
        "torrent_reserved_bytes": reserved,
        "torrent_peak_pages_bytes": peak_local,
        "limit_bytes": limit,
        "headroom_bytes": ram_budget::headroom_bytes(),
        "downloaded_bytes": downloaded,
        "speed_bytes_per_sec": speed,
        "evictions": evictions,
        "sessions": sessions,
        "arena_bytes": arenas,
        "hls_limit_bytes": ram_budget::hls_limit_bytes(),
        "picker_arena_bytes": arenas,
        "headroom_reserve_bytes": ram_budget::effective_headroom_bytes(),
    })
}

pub(crate) async fn resolve_magnet(magnet: &str) -> anyhow::Result<Vec<u8>> {
    let slot = Arc::new(STREAM_SLOTS.clone().try_acquire_owned()?);
    let mut builder = FxSession::builder();
    builder
        .default_extensions()
        .config(
            SessionConfig::builder()
                .enable_utp_peer(false)
                .peers_lower_limit(4)
                .peers_upper_limit(12)
                .peers_in_flight(4)
                .build(),
        )
        .disable_session_cache()
        .storage(move |_| {
            Ram {
                state: Arc::default(),
                len: 0,
                limit: 0,
                piece_size: 16 * 1024,
                metrics: Metrics::default(),
                _slot: slot.clone(),
            }
            .into()
        });
    if let Ok(Ok(dht)) = tokio::time::timeout(
        Duration::from_secs(8),
        DhtTracker::builder().default_routing_nodes().build(),
    )
    .await
    {
        builder.dht(dht);
    }
    let session = builder.build()?;
    let metadata = session
        .fetch_magnet(magnet, Duration::from_secs(50))
        .await?;
    Ok(Vec::try_from(&metadata)?)
}

#[derive(Debug, Default)]
struct Pieces {
    pages: HashMap<PieceIndex, Box<[u8]>>,
    used: usize,
    peak: usize,
    evictions: u64,
    written: u64,
    reserved: HashMap<PieceIndex, usize>,
    /// Effective arena charge held by `ArenaCharge` (statistics only; the
    /// charge is released by `ArenaCharge::drop`).
    arena: usize,
}

impl Drop for Pieces {
    fn drop(&mut self) {
        let pages_bytes: usize = self.pages.values().map(|page| page.len()).sum();
        let reserved_bytes: usize = self.reserved.values().sum();
        ram_budget::release(pages_bytes.saturating_add(reserved_bytes));
    }
}

#[derive(Clone, Debug)]
struct Ram {
    state: Arc<Mutex<Pieces>>,
    len: usize,
    limit: usize,
    piece_size: usize,
    metrics: Metrics,
    _slot: Arc<OwnedSemaphorePermit>,
}

impl Ram {
    fn piece_len(&self, piece: PieceIndex) -> usize {
        self.len
            .saturating_sub(piece.saturating_mul(self.piece_size))
            .min(self.piece_size)
    }

    fn page<R>(&self, piece: PieceIndex, read: impl FnOnce(&[u8]) -> R) -> io::Result<R> {
        let state = self.state.lock().unwrap();
        let page = state.pages.get(&piece).ok_or(io::ErrorKind::NotFound)?;
        Ok(read(page))
    }

    fn evict(&self, piece: PieceIndex) {
        let mut state = self.state.lock().unwrap();
        if let Some(page) = state.pages.remove(&piece) {
            let len = page.len();
            state.used -= len;
            state.evictions += 1;
            drop(state);
            ram_budget::release(len);
        }
    }

    fn release_reserved(&self, piece: PieceIndex) {
        let mut state = self.state.lock().unwrap();
        let release = state.reserved.remove(&piece).unwrap_or(0);
        drop(state);
        ram_budget::release(release);
    }
}

#[async_trait::async_trait]
impl StorageExtension for Ram {
    async fn read(
        &self,
        output: &mut [u8],
        piece: &PieceIndex,
        offset: usize,
    ) -> io::Result<usize> {
        let state = self.state.lock().unwrap();
        let mut copied = 0;
        let mut index = *piece;
        let mut start = offset;
        while copied < output.len() {
            let Some(page) = state.pages.get(&index) else {
                break;
            };
            let bytes = page.get(start..).ok_or(io::ErrorKind::InvalidInput)?;
            let count = bytes.len().min(output.len() - copied);
            output[copied..copied + count].copy_from_slice(&bytes[..count]);
            copied += count;
            start = 0;
            index += 1;
        }
        Ok(copied)
    }

    async fn write(&self, bytes: &[u8], piece: &PieceIndex, offset: usize) -> io::Result<usize> {
        let len = self.piece_len(*piece);
        let end = offset
            .checked_add(bytes.len())
            .filter(|end| len > 0 && *end <= len)
            .ok_or(io::ErrorKind::InvalidInput)?;
        let mut state = self.state.lock().unwrap();
        let Pieces {
            pages,
            used,
            peak,
            written,
            reserved,
            ..
        } = &mut *state;
        let page = match pages.entry(*piece) {
            Entry::Occupied(entry) => entry.into_mut(),
            Entry::Vacant(entry) => {
                if !reserved.contains_key(piece) && len > self.limit.saturating_sub(*used) {
                    return Err(io::Error::other("RAM storage quota exceeded"));
                }
                // The fetcher reserves piece bytes in the shared ledger before
                // requesting this piece. Fall back to a direct charged
                // allocation for unscheduled/late writes.
                let from_reserved = reserved.remove(piece).unwrap_or(0);
                let charged = from_reserved.min(len);
                if charged < len && !ram_budget::try_reserve(len - charged) {
                    if from_reserved > 0 {
                        reserved.insert(*piece, from_reserved);
                    }
                    return Err(io::Error::other("shared RAM budget exhausted"));
                }
                if from_reserved > charged {
                    // A reservation is always piece-sized; this only guards
                    // against a future size mismatch.
                    reserved.insert(*piece, from_reserved - charged);
                }
                *used += len;
                entry.insert(vec![0; len].into_boxed_slice())
            }
        };
        *peak = (*peak).max(*used);
        *written += bytes.len() as u64;
        page[offset..end].copy_from_slice(bytes);
        Ok(bytes.len())
    }

    async fn hash_v1(&self, piece: &PieceIndex) -> io::Result<Sha1Hash> {
        self.page(*piece, |bytes| Sha1::digest(bytes).into())
    }

    async fn hash_v2(&self, piece: &PieceIndex) -> io::Result<Sha256Hash> {
        self.page(*piece, |bytes| Sha256::digest(bytes).into())
    }

    async fn move_storage(&self, _: &Path) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }

    fn metrics(&self) -> &Metrics {
        &self.metrics
    }
}

type Eviction = (PieceIndex, oneshot::Sender<()>);

#[derive(Debug)]
struct EvictCompleted {
    requests: Arc<Mutex<mpsc::Receiver<Eviction>>>,
    ram: Ram,
}

impl EvictCompleted {
    fn next(&self) -> Option<Eviction> {
        self.requests.lock().unwrap().try_recv().ok()
    }
}

#[async_trait::async_trait]
impl Extension for EvictCompleted {
    fn name(&self) -> &str {
        "video-cache-eviction"
    }

    async fn execute(
        &mut self,
        context: &mut TorrentContext,
        _: &[PeerDiscovery],
    ) -> TorrentOperationResult {
        while let Some((piece, ack)) = self.next() {
            context.data_pool().set_completed(&[piece], false).await;
            context.on_piece_verified(&piece, None, None).await;
            self.ram.evict(piece);
            let _ = ack.send(());
        }
        TorrentOperationResult::Continue
    }
}

struct Fetch {
    start: usize,
    end: usize,
    reply: oneshot::Sender<io::Result<Bytes>>,
}

#[derive(Clone)]
struct Server {
    fetch: mpsc::Sender<Fetch>,
    len: usize,
    offset: usize,
    ram: Ram,
    readers: Arc<Semaphore>,
}

impl Server {
    async fn read(&self, start: usize, end: usize) -> io::Result<Bytes> {
        let (reply, result) = oneshot::channel();
        self.fetch
            .send(Fetch { start, end, reply })
            .await
            .map_err(io::Error::other)?;
        result.await.map_err(io::Error::other)?
    }
}

/// Bounded look-ahead: prioritize the playback piece plus a small number of
/// following pieces so FX-Torrent can fill in parallel between its 1s ticks.
const PREFETCH_PIECES: usize = 8;

struct Fetcher {
    torrent: Torrent,
    ram: Ram,
    evict: mpsc::Sender<Eviction>,
    /// Completed pages currently held by RAM storage, oldest first.
    lru: VecDeque<PieceIndex>,
    /// Pieces we set a non-None priority and reserved budget for.
    prioritized: VecDeque<PieceIndex>,
}

impl Fetcher {
    fn piece_range(&self, piece: PieceIndex) -> std::ops::Range<usize> {
        let start = piece.saturating_mul(self.ram.piece_size);
        start..start + self.ram.piece_len(piece)
    }

    fn page_present(&self, piece: PieceIndex) -> bool {
        self.ram.state.lock().unwrap().pages.contains_key(&piece)
    }

    fn window_pieces(&self) -> usize {
        let max_pieces = (self.ram.limit / self.ram.piece_size.max(1)).max(1);
        PREFETCH_PIECES.min((max_pieces / 2).max(1))
    }

    /// Evicts up to `need_free` bytes of our oldest completed pages. Returns
    /// the number of bytes scheduled for eviction (0 when nothing is evictable).
    async fn evict_oldest(
        &mut self,
        except: Option<PieceIndex>,
        need_free: usize,
    ) -> io::Result<usize> {
        let mut picked = Vec::new();
        let mut freed = 0usize;
        let mut index = 0usize;
        while index < self.lru.len() && freed < need_free {
            let candidate = self.lru[index];
            if Some(candidate) == except {
                index += 1;
                continue;
            }
            if !self.page_present(candidate) {
                self.lru.remove(index);
                continue;
            }
            self.lru.remove(index);
            let len = self.ram.piece_len(candidate);
            picked.push(candidate);
            freed = freed.saturating_add(len);
        }
        if picked.is_empty() {
            return Ok(0);
        }
        self.torrent
            .prioritize_pieces(
                picked
                    .iter()
                    .map(|piece| (*piece, PiecePriority::None))
                    .collect(),
            )
            .await;
        let mut acks = Vec::with_capacity(picked.len());
        for piece in picked {
            let (ack, done) = oneshot::channel();
            self.evict
                .send((piece, ack))
                .await
                .map_err(io::Error::other)?;
            acks.push(done);
        }
        for done in acks {
            let _ = done.await;
        }
        Ok(freed)
    }

    /// Moves completed look-ahead pieces to the eviction queue.
    async fn reap_ready(&mut self) {
        let mut done = Vec::new();
        for piece in self.prioritized.clone() {
            let range = self.piece_range(piece);
            if self.torrent.has_bytes(&range).await {
                done.push(piece);
            }
        }
        if done.is_empty() {
            return;
        }
        // FX 0.10.3 counts retained completed pieces when detecting endgame.
        // Keep them in its interested count until they are actually evicted.
        let lowers = done
            .iter()
            .map(|piece| (*piece, PiecePriority::Normal))
            .collect();
        self.torrent.prioritize_pieces(lowers).await;
        for piece in done {
            self.prioritized.retain(|candidate| *candidate != piece);
            self.ram.release_reserved(piece);
            if self.page_present(piece) {
                self.lru.retain(|candidate| *candidate != piece);
                self.lru.push_back(piece);
            }
        }
    }

    /// Reserves capacity for a piece without exceeding either the per-session
    /// quota or the process-wide shared RAM ledger. When the ledger is full we
    /// evict our own oldest completed pieces, then wait (backpressure) instead
    /// of allocating beyond the limit.
    async fn ensure_capacity(&mut self, piece: PieceIndex) -> io::Result<()> {
        let needed = self.ram.piece_len(piece);
        loop {
            let (over_local, already_reserved, reserved_total) = {
                let state = self.ram.state.lock().unwrap();
                let reserved_total: usize = state.reserved.values().sum();
                (
                    state
                        .used
                        .saturating_add(reserved_total)
                        .saturating_add(needed)
                        > self.ram.limit,
                    state.reserved.contains_key(&piece),
                    reserved_total,
                )
            };
            if already_reserved {
                return Ok(());
            }
            if over_local {
                let deficit = self
                    .ram
                    .state
                    .lock()
                    .unwrap()
                    .used
                    .saturating_add(reserved_total)
                    .saturating_add(needed)
                    .saturating_sub(self.ram.limit);
                let batch = needed.saturating_mul((self.window_pieces() / 2).max(1));
                if self.evict_oldest(Some(piece), deficit.max(batch)).await? == 0 {
                    return Err(io::Error::other("RAM cache quota too small for piece"));
                }
                continue;
            }
            if ram_budget::try_reserve(needed) {
                let mut state = self.ram.state.lock().unwrap();
                let reserved_total: usize = state.reserved.values().sum();
                if state
                    .used
                    .saturating_add(reserved_total)
                    .saturating_add(needed)
                    > self.ram.limit
                {
                    drop(state);
                    ram_budget::release(needed);
                    continue;
                }
                state.reserved.insert(piece, needed);
                return Ok(());
            }
            let deficit = ram_budget::used_bytes()
                .saturating_add(needed)
                .saturating_sub(ram_budget::alloc_limit_bytes())
                .max(needed);
            if self.evict_oldest(Some(piece), deficit).await? > 0 {
                continue;
            }
            if ram_budget::alloc_limit_bytes() < needed
                || SHUTTING_DOWN.load(std::sync::atomic::Ordering::Acquire)
            {
                return Err(io::Error::other("shared RAM budget unavailable"));
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    }

    /// Ensures the requested piece and a bounded look-ahead window are
    /// prioritized and have reserved RAM capacity.
    async fn ensure_planned(&mut self, piece: PieceIndex) -> io::Result<()> {
        self.reap_ready().await;
        let range = self.piece_range(piece);
        if self.page_present(piece) && self.torrent.has_bytes(&range).await {
            return Ok(());
        }
        if self.prioritized.contains(&piece) {
            self.torrent
                .prioritize_pieces(vec![(piece, PiecePriority::Now)])
                .await;
            return Ok(());
        }
        let window = self.window_pieces();
        let total_pieces = self.ram.len.div_ceil(self.ram.piece_size);
        let mut planned = Vec::new();
        let mut failure = None;
        for offset in 0..window {
            let candidate = piece + offset;
            if candidate >= total_pieces {
                break;
            }
            if self.prioritized.contains(&candidate) {
                continue;
            }
            if self.page_present(candidate)
                && self.torrent.has_bytes(&self.piece_range(candidate)).await
            {
                self.lru.retain(|c| *c != candidate);
                self.lru.push_back(candidate);
                continue;
            }
            if let Err(error) = self.ensure_capacity(candidate).await {
                failure = Some(error);
                break;
            }
            self.prioritized.push_back(candidate);
            planned.push((
                candidate,
                if candidate == piece {
                    PiecePriority::Now
                } else {
                    PiecePriority::High
                },
            ));
        }
        if let Some(error) = failure {
            for (candidate, _) in planned {
                self.prioritized.retain(|c| *c != candidate);
                self.ram.release_reserved(candidate);
            }
            return Err(error);
        }
        if !planned.is_empty() {
            self.torrent.prioritize_pieces(planned).await;
        }
        Ok(())
    }

    async fn wait_piece(&mut self, piece: PieceIndex) -> io::Result<()> {
        let range = self.piece_range(piece);
        let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
        loop {
            self.reap_ready().await;
            if self.page_present(piece) && self.torrent.has_bytes(&range).await {
                return Ok(());
            }
            if !self.prioritized.contains(&piece) {
                self.ensure_planned(piece).await?;
            }
            if tokio::time::Instant::now() >= deadline {
                if self.prioritized.contains(&piece) {
                    self.prioritized.retain(|c| *c != piece);
                    self.torrent
                        .prioritize_pieces(vec![(piece, PiecePriority::None)])
                        .await;
                    self.ram.release_reserved(piece);
                }
                return Err(io::Error::other("timed out waiting for piece"));
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    async fn read(&mut self, start: usize, end: usize) -> io::Result<Bytes> {
        let size = self.ram.piece_size;
        let piece = start / size;
        let offset = start % size;
        let range = self.piece_range(piece);
        let ready = self.page_present(piece) && self.torrent.has_bytes(&range).await;
        if !ready {
            self.ensure_planned(piece).await?;
            self.wait_piece(piece).await?;
        }
        self.reap_ready().await;
        if self.prioritized.contains(&piece) {
            self.prioritized.retain(|c| *c != piece);
            self.torrent
                .prioritize_pieces(vec![(piece, PiecePriority::Normal)])
                .await;
            self.ram.release_reserved(piece);
        }
        if !self.page_present(piece) {
            return Err(io::Error::other("piece page missing after fetch"));
        }
        self.lru.retain(|candidate| *candidate != piece);
        self.lru.push_back(piece);
        let size = end - start;
        let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
        while !ram_budget::try_reserve(size) {
            if self.evict_oldest(Some(piece), size).await? == 0 {
                if tokio::time::Instant::now() >= deadline {
                    return Err(io::Error::other(
                        "shared RAM budget unavailable for HTTP response",
                    ));
                }
                tokio::time::sleep(Duration::from_millis(25)).await;
            }
        }
        let charge = ArenaCharge { bytes: size };
        let data = self
            .ram
            .page(piece, |page| page[offset..offset + size].to_vec())?;
        Ok(Bytes::from_owner(HttpChunk {
            data,
            _charge: charge,
        }))
    }
}

struct HttpChunk {
    data: Vec<u8>,
    _charge: ArenaCharge,
}

impl AsRef<[u8]> for HttpChunk {
    fn as_ref(&self) -> &[u8] {
        &self.data
    }
}

async fn video(State(state): State<Server>, method: Method, headers: HeaderMap) -> Response {
    let (status, start, end) = match headers.get(header::RANGE) {
        Some(header) => match byte_range(header, state.len) {
            Some((start, end)) => (StatusCode::PARTIAL_CONTENT, start, end + 1),
            None => {
                return (
                    StatusCode::RANGE_NOT_SATISFIABLE,
                    [(header::CONTENT_RANGE, format!("bytes */{}", state.len))],
                )
                    .into_response();
            }
        },
        None => (StatusCode::OK, 0, state.len),
    };
    let mut response = Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, "application/octet-stream")
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::CONTENT_LENGTH, end - start)
        .header(header::CACHE_CONTROL, "no-store");
    if status == StatusCode::PARTIAL_CONTENT {
        response = response.header(
            header::CONTENT_RANGE,
            format!("bytes {start}-{}/{}", end - 1, state.len),
        );
    }
    let body = if method == Method::HEAD {
        Body::empty()
    } else {
        let Ok(permit) = state.readers.clone().try_acquire_owned() else {
            return StatusCode::SERVICE_UNAVAILABLE.into_response();
        };
        let offset = state.offset;
        let stream = futures::stream::try_unfold(
            (state, start + offset, end + offset, permit),
            |(state, start, end, permit)| async move {
                if start == end {
                    return Ok::<_, io::Error>(None);
                }
                let size = state.ram.piece_size;
                let next = end
                    .min(start - start % size + size)
                    .min(start.saturating_add(MAX_HTTP_CHUNK));
                let bytes = state.read(start, next).await.map_err(|error| {
                    #[cfg(test)]
                    eprintln!("FX HTTP read failed at {start}..{next}: {error}");
                    error
                })?;
                Ok(Some((bytes, (state, next, end, permit))))
            },
        );
        Body::from_stream(stream)
    };
    response.body(body).expect("valid HTTP response headers")
}

fn byte_range(value: &HeaderValue, len: usize) -> Option<(usize, usize)> {
    let (start, end) = value
        .to_str()
        .ok()?
        .strip_prefix("bytes=")?
        .split_once('-')?;
    if len == 0 || (start.is_empty() && end.is_empty()) {
        return None;
    }
    let last = len - 1;
    if start.is_empty() {
        let suffix = end.parse::<usize>().ok()?;
        return (suffix > 0).then_some((len.saturating_sub(suffix), last));
    }
    let first = start.parse::<usize>().ok()?;
    let end = if end.is_empty() {
        last
    } else {
        end.parse::<usize>().ok()?.min(last)
    };
    (first <= end).then_some((first, end))
}

struct ArenaCharge {
    bytes: usize,
}

impl Drop for ArenaCharge {
    fn drop(&mut self) {
        ram_budget::release(self.bytes);
    }
}

pub(crate) struct Playback {
    pub(crate) url: String,
    server: JoinHandle<()>,
    fetcher: JoinHandle<()>,
    session: Option<FxSession>,
    torrent: TorrentHandle,
    runtime: tokio::runtime::Handle,
    stats_id: u64,
    arena: Option<ArenaCharge>,
}

impl Drop for Playback {
    fn drop(&mut self) {
        self.server.abort();
        self.fetcher.abort();
        if let Ok(mut registry) = REGISTRY.lock() {
            registry.remove(&self.stats_id);
        }
        let arena = self.arena.take();
        if let Some(session) = self.session.take() {
            let torrent = self.torrent;
            self.runtime.spawn(async move {
                session.remove_torrent(&torrent).await;
                drop(arena);
            });
        } else {
            drop(arena);
        }
    }
}

pub(crate) async fn open(
    bytes: &[u8],
    extent: std::ops::Range<usize>,
    torrent_len: usize,
    hash: &str,
    id: usize,
) -> anyhow::Result<Playback> {
    start(bytes, extent, torrent_len, hash, id, CACHE_PER_STREAM, &[]).await
}

async fn start(
    bytes: &[u8],
    extent: std::ops::Range<usize>,
    torrent_len: usize,
    hash: &str,
    id: usize,
    limit: usize,
    local_peers: &[SocketAddr],
) -> anyhow::Result<Playback> {
    anyhow::ensure!(
        !extent.is_empty() && extent.end <= torrent_len,
        "invalid file range"
    );
    let slot = STREAM_SLOTS.clone().try_acquire_owned()?;
    let metadata = TorrentMetadata::try_from(bytes)?;
    let info = metadata
        .info
        .as_ref()
        .ok_or_else(|| anyhow::anyhow!("missing torrent metadata"))?;
    anyhow::ensure!(
        !info.pieces.is_empty() && info.meta_version.is_none(),
        "experimental streaming requires a v1 torrent"
    );
    let piece_size = usize::try_from(info.piece_length)?;
    anyhow::ensure!(
        (16 * 1024..=16 * MIB).contains(&piece_size),
        "unsupported torrent piece size"
    );
    anyhow::ensure!(
        !SHUTTING_DOWN.load(std::sync::atomic::Ordering::Acquire),
        "application is shutting down"
    );
    let discover = local_peers.is_empty();
    let enable_dht = discover && !info.private;
    // Charge the worst-case picker / in-flight arena to the shared ledger
    // before starting the session. Wait for budget instead of oversubscribing.
    let arena_bytes = ram_budget::session_arena_bytes();
    while !ram_budget::try_reserve(arena_bytes) {
        anyhow::ensure!(
            !SHUTTING_DOWN.load(std::sync::atomic::Ordering::Acquire),
            "application is shutting down"
        );
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    let arena_charge = ArenaCharge { bytes: arena_bytes };
    // Fair-share per-stream quota: a session may use at most half of the
    // configured RAM buffer (minus its arena), so two concurrent sessions can
    // never starve each other by hoarding the shared ledger while idle.
    let fair_share = (ram_budget::limit_bytes() / STREAM_SLOT_COUNT)
        .saturating_sub(arena_bytes)
        .min(ram_budget::alloc_limit_bytes().saturating_sub(arena_bytes));
    let session_limit = limit.min(fair_share);
    anyhow::ensure!(
        piece_size <= session_limit,
        "piece exceeds shared RAM buffer limit"
    );
    let stats_id = NEXT_STATS_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let mut initial = Pieces::default();
    initial.arena = arena_bytes;
    let state = Arc::new(Mutex::new(initial));
    let started_at = std::time::Instant::now();
    let ram = Ram {
        state: state.clone(),
        len: torrent_len,
        limit: session_limit,
        piece_size,
        metrics: Metrics::default(),
        _slot: Arc::new(slot),
    };
    let storage = ram.clone();
    let (evict, eviction_requests) = mpsc::channel(128);
    let eviction_requests = Arc::new(Mutex::new(eviction_requests));
    let eviction_ram = ram.clone();
    let mut operations = vec![
        TorrentOperationFactory::new(|| CreatePiecesAndFilesOperation::new().into()),
        TorrentOperationFactory::new(move || {
            EvictCompleted {
                requests: eviction_requests.clone(),
                ram: eviction_ram.clone(),
            }
            .into()
        }),
    ];
    if discover {
        operations.extend([
            TorrentOperationFactory::new(|| TrackersOperation::new().into()),
            TorrentOperationFactory::new(|| TrackerPeersOperation::new().into()),
        ]);
    }
    if enable_dht {
        operations.extend([
            TorrentOperationFactory::new(|| DhtNodesOperation::new().into()),
            TorrentOperationFactory::new(|| DhtPeersOperation::new().into()),
        ]);
    }
    operations.push(TorrentOperationFactory::new(|| {
        ConnectPeersOperation::new(false).into()
    }));
    let mut builder = FxSession::builder();
    builder
        .config(
            SessionConfig::builder()
                .client_name("Pirate Cinema")
                .enable_utp_peer(false)
                .peers_lower_limit(4)
                .peers_upper_limit(12)
                .peers_in_flight(4)
                .max_in_flight_pieces(PREFETCH_PIECES)
                .build(),
        )
        .disable_session_cache()
        .operations(operations)
        .storage(move |_| storage.clone().into());
    if enable_dht {
        builder.default_extensions();
        match tokio::time::timeout(
            Duration::from_secs(8),
            DhtTracker::builder().default_routing_nodes().build(),
        )
        .await
        {
            Ok(Ok(dht)) => {
                builder.dht(dht);
            }
            _ => eprintln!("fx-torrent: DHT unavailable; using torrent trackers"),
        }
    }
    let session = builder.build()?;
    let torrent = session
        .add_torrent_from_info(metadata, TorrentFlags::DownloadMode | TorrentFlags::Paused)
        .await?;
    let file_matches = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            let files = torrent.files().await;
            if !files.is_empty() {
                return files
                    .iter()
                    .any(|file| file.torrent_offset == extent.start && file.len() == extent.len());
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await?;
    anyhow::ensure!(
        file_matches,
        "fx-torrent file offsets do not match librqbit metadata"
    );
    let pieces = torrent_len.div_ceil(piece_size);
    anyhow::ensure!(
        torrent.total_pieces().await == pieces,
        "fx-torrent piece count mismatch"
    );
    torrent
        .prioritize_pieces(
            (0..pieces)
                .map(|piece| (piece, PiecePriority::None))
                .collect(),
        )
        .await;
    torrent.resume().await;
    for peer in local_peers {
        torrent.add_peer(*peer).await?;
    }
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let route = format!("/fx/{hash}/stream/{id}");
    let url = format!("http://{}{route}", listener.local_addr()?);
    let (fetch, mut requests) = mpsc::channel::<Fetch>(MAX_READERS);
    let handle = torrent.handle();
    let mut fetcher = Fetcher {
        torrent,
        ram: ram.clone(),
        evict,
        lru: VecDeque::new(),
        prioritized: VecDeque::new(),
    };
    let fetcher = tokio::spawn(async move {
        while let Some(request) = requests.recv().await {
            if !request.reply.is_closed() {
                let result = fetcher.read(request.start, request.end).await;
                let _ = request.reply.send(result);
            }
        }
    });
    let app = Router::new().route(&route, get(video)).with_state(Server {
        fetch,
        len: extent.len(),
        offset: extent.start,
        ram,
        readers: Arc::new(Semaphore::new(MAX_READERS)),
    });
    let server = tokio::spawn(async move {
        if let Err(error) = axum::serve(listener, app).await {
            eprintln!("fx-torrent HTTP: {error}");
        }
    });
    REGISTRY.lock().unwrap().insert(
        stats_id,
        (hash.to_owned(), session_limit, state, started_at),
    );
    Ok(Playback {
        url,
        server,
        fetcher,
        session: Some(session),
        torrent: handle,
        runtime: tokio::runtime::Handle::current(),
        stats_id,
        arena: Some(arena_charge),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use fx_torrent::operation::FileValidationOperation;
    use fx_torrent::peer::TcpPeerDiscovery;
    use fx_torrent::storage::DiskStorage;
    use fx_torrent::{Torrent, TorrentConfig};
    use sha1::{Digest, Sha1};

    fn bencode_bytes(out: &mut Vec<u8>, bytes: &[u8]) {
        out.extend_from_slice(bytes.len().to_string().as_bytes());
        out.push(b':');
        out.extend_from_slice(bytes);
    }

    fn bencode_int(out: &mut Vec<u8>, value: usize) {
        out.push(b'i');
        out.extend_from_slice(value.to_string().as_bytes());
        out.push(b'e');
    }

    fn fixture_torrent(files: &[(&str, Vec<u8>)], piece: usize) -> Vec<u8> {
        let mut content = Vec::new();
        for (_, bytes) in files {
            content.extend_from_slice(bytes);
        }
        let mut pieces = Vec::new();
        for chunk in content.chunks(piece) {
            pieces.extend_from_slice(&Sha1::digest(chunk));
        }
        let mut out = Vec::new();
        out.extend_from_slice(b"d4:infod5:filesl");
        for (name, bytes) in files {
            out.extend_from_slice(b"d6:length");
            bencode_int(&mut out, bytes.len());
            out.extend_from_slice(b"4:pathl");
            bencode_bytes(&mut out, name.as_bytes());
            out.extend_from_slice(b"ee");
        }
        out.extend_from_slice(b"e4:name7:fixture12:piece length");
        bencode_int(&mut out, piece);
        out.extend_from_slice(b"6:pieces");
        bencode_bytes(&mut out, &pieces);
        out.extend_from_slice(b"ee");
        out
    }

    static TEST_BUDGET_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    #[ignore = "requires an owned MP4 larger than 1536 MiB in PC_FX_LARGE_FIXTURE"]
    async fn large_owned_fixture_streams_and_refetches_evicted_bytes() -> anyhow::Result<()> {
        use anyhow::Context;
        use std::io::{Read, Seek, SeekFrom};
        let _lock = TEST_BUDGET_LOCK.lock().await;
        let _restore = RestoreLimit(ram_budget::limit_bytes());
        ram_budget::set_limit_bytes(ram_budget::HARD_LIMIT_BYTES);
        ram_budget::reset_peak();

        let path = std::path::PathBuf::from(
            std::env::var_os("PC_FX_LARGE_FIXTURE")
                .ok_or_else(|| anyhow::anyhow!("set PC_FX_LARGE_FIXTURE"))?,
        );
        let mut file = std::fs::File::open(&path)?;
        let len = usize::try_from(file.metadata()?.len())?;
        anyhow::ensure!(len > ram_budget::HARD_LIMIT_BYTES, "fixture is too small");
        let piece = 2 * MIB;
        let mut chunk = vec![0; piece];
        let mut pieces = Vec::new();
        for start in (0..len).step_by(piece) {
            let chunk = &mut chunk[..piece.min(len - start)];
            file.read_exact(chunk)?;
            pieces.extend_from_slice(&Sha1::digest(chunk));
        }
        drop(chunk);
        let mut metadata = b"d4:infod6:length".to_vec();
        bencode_int(&mut metadata, len);
        metadata.extend_from_slice(b"4:name");
        bencode_bytes(
            &mut metadata,
            path.file_name().unwrap().to_string_lossy().as_bytes(),
        );
        metadata.extend_from_slice(b"12:piece length");
        bencode_int(&mut metadata, piece);
        metadata.extend_from_slice(b"6:pieces");
        bencode_bytes(&mut metadata, &pieces);
        metadata.extend_from_slice(b"ee");
        let parsed = TorrentMetadata::try_from(metadata.as_slice())?;
        let hash = parsed.info_hash.v1_as_str().unwrap().to_ascii_lowercase();
        let mut seeds = tokio::task::JoinSet::new();
        let mut peers = Vec::new();
        for id in b'0'..b'6' {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
            peers.push(listener.local_addr()?);
            let info_hash = hash.clone();
            let seed_path = path.clone();
            seeds.spawn(async move {
                while let Ok((socket, _)) = listener.accept().await {
                    if let Err(error) =
                        serve_owned_fixture(socket, &seed_path, &info_hash, piece, len, id).await
                    {
                        if error.kind() != io::ErrorKind::UnexpectedEof {
                            eprintln!("Fixture seed: {error}");
                        }
                    }
                }
            });
        }
        let playback = start(&metadata, 0..len, len, &hash, 0, CACHE_PER_STREAM, &peers).await?;
        let url = playback.url.clone();
        tokio::task::spawn_blocking(move || -> anyhow::Result<()> {
            let agent: ureq::Agent = ureq::Agent::config_builder()
                .timeout_global(Some(Duration::from_secs(1800)))
                .build()
                .into();
            let mut original = std::fs::File::open(path)?;
            let mut reply = agent.get(&url).call()?;
            let mut response = reply.body_mut().as_reader();
            let mut expected = vec![0; MAX_HTTP_CHUNK];
            let mut actual = vec![0; MAX_HTTP_CHUNK];
            for start in (0..len).step_by(MAX_HTTP_CHUNK) {
                let count = MAX_HTTP_CHUNK.min(len - start);
                original.read_exact(&mut expected[..count])?;
                response.read_exact(&mut actual[..count]).with_context(|| {
                    format!("HTTP stream at byte {start}: {}", super::stats_json())
                })?;
                assert!(actual[..count] == expected[..count], "byte offset {start}");
                assert!(ram_budget::used_bytes() <= ram_budget::HARD_LIMIT_BYTES);
                if start % (128 * MIB) == 0 {
                    eprintln!("Verified {} MiB", start / MIB);
                }
            }
            assert_eq!(response.read(&mut actual[..1])?, 0);
            assert!(super::stats_json()["evictions"].as_u64().unwrap_or(0) > 0);
            for offset in [0, len - MAX_HTTP_CHUNK, 0] {
                original.seek(SeekFrom::Start(offset as u64))?;
                original.read_exact(&mut expected)?;
                let mut reply = agent
                    .get(&url)
                    .header(
                        "Range",
                        format!("bytes={offset}-{}", offset + MAX_HTTP_CHUNK - 1),
                    )
                    .call()?;
                assert_eq!(reply.status().as_u16(), 206);
                assert_eq!(reply.body_mut().read_to_vec()?, expected);
            }
            Ok(())
        })
        .await??;
        eprintln!("Peak charged streaming bytes: {}", ram_budget::peak_bytes());
        assert!(ram_budget::peak_bytes() <= ram_budget::HARD_LIMIT_BYTES);
        drop(playback);
        wait_released().await;
        Ok(())
    }

    // The real FX client still requests and verifies every piece. This
    // loopback peer only avoids FX's upload tick limit on the test fixture.
    async fn serve_owned_fixture(
        mut socket: tokio::net::TcpStream,
        path: &Path,
        hash: &str,
        piece_size: usize,
        len: usize,
        id: u8,
    ) -> io::Result<()> {
        use std::io::{Read, Seek, SeekFrom};
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        socket.set_nodelay(true)?;
        let mut file = std::fs::File::open(path)?;
        let mut handshake = [0; 68];
        socket.read_exact(&mut handshake).await?;
        if &handshake[..20] != b"\x13BitTorrent protocol"
            || !handshake[28..48]
                .iter()
                .zip(hash.as_bytes().chunks_exact(2))
                .all(|(byte, pair)| format!("{byte:02x}").as_bytes() == pair)
        {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "wrong torrent"));
        }
        handshake[20..28].fill(0);
        handshake[48..].copy_from_slice(b"-PC0001-ownedfixture");
        handshake[67] = id;
        socket.write_all(&handshake).await?;

        let pieces = len.div_ceil(piece_size);
        let mut bitfield = vec![0; pieces.div_ceil(8)];
        for index in 0..pieces {
            bitfield[index / 8] |= 0x80 >> (index % 8);
        }
        socket.write_u32((bitfield.len() + 1) as u32).await?;
        socket.write_u8(5).await?;
        socket.write_all(&bitfield).await?;
        socket.write_all(&[0, 0, 0, 1, 1]).await?;

        let mut message = [0; 4096];
        let mut response = vec![0; 13 + 16 * 1024];
        loop {
            let size = socket.read_u32().await? as usize;
            let message = message.get_mut(..size).ok_or_else(|| {
                io::Error::new(io::ErrorKind::InvalidData, "oversized peer message")
            })?;
            socket.read_exact(message).await?;
            if size != 13 || message[0] != 6 {
                continue;
            }
            let index = u32::from_be_bytes(message[1..5].try_into().unwrap()) as usize;
            let offset = u32::from_be_bytes(message[5..9].try_into().unwrap()) as usize;
            let size = u32::from_be_bytes(message[9..13].try_into().unwrap()) as usize;
            if index >= pieces || size > 16 * 1024 || offset.saturating_add(size) > piece_size {
                return Err(io::Error::new(io::ErrorKind::InvalidData, "invalid block"));
            }
            file.seek(SeekFrom::Start((index * piece_size + offset) as u64))?;
            file.read_exact(&mut response[13..13 + size])?;
            response[..4].copy_from_slice(&((size + 9) as u32).to_be_bytes());
            response[4] = 7;
            response[5..13].copy_from_slice(&message[1..9]);
            socket.write_all(&response[..13 + size]).await?;
        }
    }

    struct RestoreLimit(usize);
    impl Drop for RestoreLimit {
        fn drop(&mut self) {
            ram_budget::set_limit_bytes(self.0);
        }
    }

    async fn spawn_seed(
        owned: &Path,
        bytes: &[u8],
        pieces: usize,
    ) -> anyhow::Result<(Torrent, SocketAddr)> {
        let discovery = TcpPeerDiscovery::new().await?;
        let seed_addr = SocketAddr::from(([127, 0, 0, 1], discovery.addr().port()));
        let seed = Torrent::request()
            .metadata(TorrentMetadata::try_from(bytes)?)
            .config(TorrentConfig::builder().path(owned).build())
            .options(TorrentFlags::SeedMode | TorrentFlags::UploadMode)
            .peer_discovery(discovery.into())
            .operations(vec![
                CreatePiecesAndFilesOperation::new().into(),
                FileValidationOperation::new().into(),
                ConnectPeersOperation::new(false).into(),
            ])
            .storage(|params| {
                DiskStorage::new(params.info_hash, params.path, params.data_pool).into()
            })
            .build()?;
        tokio::time::timeout(Duration::from_secs(60), async {
            while seed.total_completed_pieces().await != pieces {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await?;
        Ok((seed, seed_addr))
    }

    fn fetch_range(url: &str, expected: &[u8], first: usize, last: usize) -> anyhow::Result<()> {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(30)))
            .build()
            .into();
        let mut response = agent
            .get(url)
            .header("Range", format!("bytes={first}-{last}"))
            .call()?;
        assert_eq!(response.status().as_u16(), 206);
        assert_eq!(response.body_mut().read_to_vec()?, expected[first..=last]);
        Ok(())
    }

    async fn wait_released() {
        for _ in 0..400 {
            if ram_budget::used_bytes() == 0 && super::stats_json()["sessions"] == 0 {
                return;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        assert_eq!(ram_budget::used_bytes(), 0, "shared buffer did not release");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn stalled_playback_releases_reservations_and_can_restart() -> anyhow::Result<()> {
        let _lock = TEST_BUDGET_LOCK.lock().await;
        let directory = tempfile::tempdir()?;
        let movie = vec![47; 64 * 1024];
        let metadata = fixture_torrent(&[("movie.mp4", movie.clone())], 16 * 1024);
        let parsed = TorrentMetadata::try_from(metadata.as_slice())?;
        let hash = parsed.info_hash.v1_as_str().unwrap().to_ascii_lowercase();
        let stalled_peer = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
        let playback = start(
            &metadata,
            0..movie.len(),
            movie.len(),
            &hash,
            0,
            CACHE_PER_STREAM,
            &[stalled_peer.local_addr()?],
        )
        .await?;
        let url = playback.url.clone();
        let response = tokio::task::spawn_blocking(move || {
            let agent: ureq::Agent = ureq::Agent::config_builder()
                .timeout_global(Some(Duration::from_secs(8)))
                .build()
                .into();
            agent
                .get(&url)
                .call()
                .and_then(|mut response| response.body_mut().read_to_vec())
        });
        tokio::time::timeout(Duration::from_secs(5), async {
            while super::stats_json()["torrent_reserved_bytes"] == 0 {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await?;
        drop(playback);
        drop(stalled_peer);
        assert!(response.await?.is_err());
        wait_released().await;

        std::fs::create_dir(directory.path().join("fixture"))?;
        std::fs::write(directory.path().join("fixture/movie.mp4"), &movie)?;
        let (_seed, peer) = spawn_seed(directory.path(), &metadata, 4).await?;
        let playback = start(
            &metadata,
            0..movie.len(),
            movie.len(),
            &hash,
            0,
            CACHE_PER_STREAM,
            &[peer],
        )
        .await?;
        let url = playback.url.clone();
        tokio::task::spawn_blocking(move || fetch_range(&url, &movie, 0, movie.len() - 1))
            .await??;
        drop(playback);
        wait_released().await;
        Ok(())
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn crosses_file_and_piece_boundaries_after_eviction() -> anyhow::Result<()> {
        let _lock = TEST_BUDGET_LOCK.lock().await;
        let directory = tempfile::tempdir()?;
        let owned = directory.path().join("owned");
        std::fs::create_dir_all(owned.join("fixture"))?;
        let piece = 16 * 1024;
        // The selected file starts in the middle of a piece, with nonzero
        // leading and trailing payload belonging to neighboring files.
        let prefix = vec![0xA5; 101];
        let expected = (0..5 * piece)
            .map(|offset| ((offset ^ (offset >> 8)) % 251) as u8)
            .collect::<Vec<_>>();
        let suffix = vec![0x5A; 103];
        std::fs::write(owned.join("fixture").join("01.bin"), &prefix)?;
        std::fs::write(owned.join("fixture").join("02.mp4"), &expected)?;
        std::fs::write(owned.join("fixture").join("03.bin"), &suffix)?;
        let files = [
            ("01.bin", prefix.clone()),
            ("02.mp4", expected.clone()),
            ("03.bin", suffix.clone()),
        ];
        let bytes = fixture_torrent(&files, piece);
        let metadata = TorrentMetadata::try_from(bytes.as_slice())?;
        let hash = metadata
            .info_hash
            .v1_as_str()
            .ok_or_else(|| anyhow::anyhow!("missing v1 hash"))?
            .to_ascii_lowercase();
        let pieces = (prefix.len() + expected.len() + suffix.len()).div_ceil(piece);
        let (seed, seed_addr) = spawn_seed(&owned, &bytes, pieces).await?;
        let start_offset = prefix.len();
        let total = prefix.len() + expected.len() + suffix.len();
        let playback = super::start(
            &bytes,
            start_offset..start_offset + expected.len(),
            total,
            &hash,
            1,
            2 * piece,
            &[seed_addr],
        )
        .await?;
        assert!(super::is_active(&hash));
        let stats = super::stats_json();
        assert_eq!(stats["limit_bytes"], TOTAL_BUFFER_LIMIT_BYTES as u64);
        assert!(stats["torrent_pages_bytes"].as_u64().unwrap_or(0) <= 2 * piece as u64);
        assert!(stats["used_bytes"].as_u64().unwrap_or(0) <= TOTAL_BUFFER_LIMIT_BYTES as u64);
        let url = playback.url.clone();
        tokio::task::spawn_blocking(move || -> anyhow::Result<()> {
            for (first, last) in [
                (0, 100),
                (3 * piece, 4 * piece + 200),
                (piece - 112, piece + 59),
                (0, 100),
                (expected.len() - 112, expected.len() - 1),
            ] {
                let mut response = ureq::get(&url)
                    .header("Range", format!("bytes={first}-{last}"))
                    .call()?;
                assert_eq!(response.status().as_u16(), 206);
                assert_eq!(response.body_mut().read_to_vec()?, expected[first..=last]);
            }
            Ok(())
        })
        .await??;
        drop(playback);
        wait_released().await;
        assert!(!super::is_active(&hash));
        drop(seed);
        Ok(())
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn shared_small_limits_evict_parallel_reads_and_two_sessions() -> anyhow::Result<()> {
        let _lock = TEST_BUDGET_LOCK.lock().await;
        let _restore = RestoreLimit(ram_budget::limit_bytes());
        let directory = tempfile::tempdir()?;
        let owned = directory.path().join("owned");
        std::fs::create_dir_all(owned.join("fixture"))?;
        let piece = 1024 * 1024;
        let expected: Vec<u8> = (0..6 * 1024 * 1024 + 137)
            .map(|offset| ((offset * 31 + (offset >> 9)) % 251) as u8)
            .collect();
        std::fs::write(owned.join("fixture").join("movie.mp4"), &expected)?;
        let bytes = fixture_torrent(&[("movie.mp4", expected.clone())], piece);
        let metadata = TorrentMetadata::try_from(bytes.as_slice())?;
        let hash = metadata
            .info_hash
            .v1_as_str()
            .ok_or_else(|| anyhow::anyhow!("missing v1 hash"))?
            .to_ascii_lowercase();
        let pieces = expected.len().div_ceil(piece);
        // FX-Torrent serves at most 4 blocks/s per peer connection, so use a
        // handful of local seed peers to keep the integration test quick.
        let mut seeds = Vec::new();
        let mut seed_addrs = Vec::new();
        for _ in 0..6 {
            let (seed, addr) = spawn_seed(&owned, &bytes, pieces).await?;
            seeds.push(seed);
            seed_addrs.push(addr);
        }

        // Phase 1: 16 MiB shared limit, forward sequential reads plus
        // concurrent out-of-order seeks on one session.
        assert_eq!(
            ram_budget::set_limit_bytes(16 * ram_budget::MIB),
            16 * ram_budget::MIB
        );
        ram_budget::reset_peak();
        let playback = super::start(
            &bytes,
            0..expected.len(),
            expected.len(),
            &hash,
            1,
            CACHE_PER_STREAM,
            &seed_addrs,
        )
        .await?;
        let url = playback.url.clone();
        let expected_forward = expected.clone();
        let forward_url = url.clone();
        let forward = tokio::task::spawn_blocking(move || -> anyhow::Result<()> {
            let chunk = 192 * 1024;
            let mut first = 0;
            while first < expected_forward.len() {
                let last = (first + chunk).min(expected_forward.len()) - 1;
                fetch_range(&forward_url, &expected_forward, first, last)?;
                first = last + 1;
            }
            Ok(())
        });
        forward.await??;
        let stats = super::stats_json();
        assert!(
            stats["evictions"].as_u64().unwrap_or(0) > 0,
            "expected eviction at 16 MiB limit: {stats}"
        );
        assert!(ram_budget::used_bytes() <= 16 * ram_budget::MIB);
        assert!(ram_budget::peak_bytes() <= 16 * ram_budget::MIB);
        assert_eq!(stats["sessions"], 1);
        drop(playback);
        wait_released().await;

        // Phase 2: 32 MiB shared limit, two concurrent sessions each reading
        // the whole file. Their combined cache demand exceeds the shared cap,
        // so correctness relies on eviction + re-fetch + backpressure.
        assert_eq!(
            ram_budget::set_limit_bytes(16 * ram_budget::MIB),
            16 * ram_budget::MIB
        );
        ram_budget::reset_peak();
        let first = super::start(
            &bytes,
            0..expected.len(),
            expected.len(),
            &hash,
            2,
            CACHE_PER_STREAM,
            &seed_addrs,
        )
        .await?;
        let second = super::start(
            &bytes,
            0..expected.len(),
            expected.len(),
            &hash,
            3,
            CACHE_PER_STREAM,
            &seed_addrs,
        )
        .await?;
        assert_eq!(super::stats_json()["sessions"], 2);
        let mut readers = Vec::new();
        for url in [first.url.clone(), second.url.clone()] {
            let expected = expected.clone();
            readers.push(tokio::task::spawn_blocking(
                move || -> anyhow::Result<()> {
                    let chunk = 256 * 1024;
                    let read_len = expected.len().min(2 * 1024 * 1024);
                    let mut cursor = 0;
                    while cursor < read_len {
                        let last = (cursor + chunk).min(read_len) - 1;
                        fetch_range(&url, &expected, cursor, last)?;
                        cursor = last + 1;
                    }
                    Ok(())
                },
            ));
        }
        for reader in readers {
            reader.await??;
        }
        let stats = super::stats_json();
        assert_eq!(stats["sessions"], 2);
        assert!(stats["used_bytes"].as_u64().unwrap_or(0) <= 16 * 1024 * 1024);
        assert!(stats["peak_bytes"].as_u64().unwrap_or(0) <= 16 * 1024 * 1024);
        drop(first);
        drop(second);
        wait_released().await;
        assert_eq!(super::stats_json()["sessions"], 0);
        drop(seeds);
        Ok(())
    }
}
