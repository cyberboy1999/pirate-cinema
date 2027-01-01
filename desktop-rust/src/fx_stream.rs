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
    dht::{DhtTracker, DhtTrackerBuilder},
    operation::{
        ConnectPeersOperation, CreatePiecesAndFilesOperation, DhtNodesOperation, DhtPeersOperation,
        Extension, MetadataOperation, Operation, TorrentOperationResult, TrackerPeersOperation,
        TrackersOperation,
    },
    peer::{
        extension::{DontHaveExtension, HolepunchExtension, MetadataExtension, PexExtension},
        PeerDiscovery, TcpPeerDiscovery,
    },
    piece_picker::{
        strategy::{
            PriorityStrategy, RarestFirstStrategy, SequentialStrategy, SuggestedOnlyStrategy,
        },
        FxPiecePicker,
    },
    proxy_transport::Socks5Endpoint,
    storage::{Extension as StorageExtension, Metrics},
    tracker::TrackerClient,
    Magnet, PieceIndex, PiecePriority, Sha1Hash, Sha256Hash, Torrent, TorrentConfig,
    TorrentContext, TorrentFlags, TorrentMetadata,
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
    resolve_magnet_with_route(
        magnet,
        true,
        crate::network_route::active_endpoint().map_err(anyhow::Error::msg)?,
    )
    .await
}

#[cfg(test)]
async fn resolve_magnet_from_peers(magnet: &str, enable_dht: bool) -> anyhow::Result<Vec<u8>> {
    resolve_magnet_with_route(magnet, enable_dht, None).await
}

fn default_dht_builder(enabled: bool) -> Option<DhtTrackerBuilder> {
    enabled.then(|| {
        let mut builder = DhtTracker::builder();
        builder.default_routing_nodes();
        builder
    })
}

async fn resolve_magnet_with_route(
    magnet: &str,
    enable_dht: bool,
    proxy: Option<Socks5Endpoint>,
) -> anyhow::Result<Vec<u8>> {
    resolve_magnet_with_dht(magnet, default_dht_builder(enable_dht), proxy).await
}

async fn resolve_magnet_with_dht(
    magnet: &str,
    dht: Option<DhtTrackerBuilder>,
    proxy: Option<Socks5Endpoint>,
) -> anyhow::Result<Vec<u8>> {
    let ram = Ram {
        state: Arc::default(),
        len: 0,
        limit: 0,
        piece_size: 16 * 1024,
        metrics: Metrics::default(),
        _slot: Arc::new(STREAM_SLOTS.clone().try_acquire_owned()?),
        arena: Arc::new(ArenaCharge { bytes: 0 }),
    };
    let torrent = create_torrent(
        TorrentMetadata::try_from(magnet.parse::<Magnet>()?)?,
        TorrentFlags::Metadata,
        ram,
        vec![],
        true,
        dht,
        proxy,
    )
    .await?;
    let metadata = tokio::time::timeout(Duration::from_secs(50), async {
        loop {
            let metadata = torrent.metadata().await?;
            if metadata.info.is_some() {
                return Ok::<_, fx_torrent::TorrentError>(metadata);
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    })
    .await??;
    Ok(Vec::try_from(&metadata)?)
}

#[derive(Debug, PartialEq, Eq)]
struct ExtensionPlan {
    metadata: bool,
    swarm: bool,
}

fn extension_plan(
    metadata: &TorrentMetadata,
    flags: TorrentFlags,
    enable_dht: bool,
) -> ExtensionPlan {
    let metadata_only =
        flags.contains(TorrentFlags::Metadata) && !flags.contains(TorrentFlags::DownloadMode);
    let known_private = metadata.info.as_ref().is_some_and(|info| info.private);
    let swarm = enable_dht && !metadata_only && !known_private;
    ExtensionPlan {
        metadata: flags.contains(TorrentFlags::Metadata) || swarm,
        swarm,
    }
}

fn has_supported_tracker(metadata: &TorrentMetadata) -> bool {
    metadata.tiered_trackers().values().flatten().any(|url| {
        url.host_str().is_some()
            && match url.scheme() {
                "http" | "https" => url.port_or_known_default().is_some_and(|port| port != 0),
                "udp" => url.port().is_some_and(|port| port != 0),
                _ => false,
            }
    })
}

async fn create_torrent(
    metadata: TorrentMetadata,
    flags: TorrentFlags,
    ram: Ram,
    mut operations: Vec<Operation>,
    discover: bool,
    dht: Option<DhtTrackerBuilder>,
    proxy: Option<Socks5Endpoint>,
) -> anyhow::Result<Torrent> {
    // FX copies one completed piece while flushing its internal cache.
    let picker_bytes = ram.arena.bytes.saturating_sub(ram.piece_size);
    let plan = extension_plan(&metadata, flags, dht.is_some());
    let tracker_available = discover && proxy.is_some() && has_supported_tracker(&metadata);
    let discovery = match proxy {
        Some(endpoint) => TcpPeerDiscovery::outbound_socks5(endpoint).await?,
        None => TcpPeerDiscovery::new().await?,
    };
    let mut request = Torrent::request();
    request
        .metadata(metadata)
        .options(flags)
        .config(
            TorrentConfig::builder()
                .client_name("Pirate Cinema")
                .peers_lower_limit(4)
                .peers_upper_limit(12)
                .peers_in_flight(4)
                .max_in_flight_pieces(PREFETCH_PIECES)
                .build(),
        )
        .peer_discovery(discovery.into())
        .storage(move |_| ram.into())
        .piece_picker(move |handle, max_outstanding, pool, storage, options| {
            FxPiecePicker::new(
                handle,
                pool,
                storage,
                vec![
                    RarestFirstStrategy::new().into(),
                    SuggestedOnlyStrategy::new().into(),
                    SequentialStrategy::new().into(),
                    PriorityStrategy::new().into(),
                ],
                picker_bytes,
                max_outstanding,
                options,
            )
            .into()
        });
    if discover {
        request.tracker(TrackerClient::new_with_proxy(Duration::from_secs(3), proxy).into());
        operations.extend([
            TrackersOperation::new().into(),
            TrackerPeersOperation::new().into(),
        ]);
    }
    if plan.metadata {
        request.extension(|| MetadataExtension::new().into());
    }
    if plan.swarm {
        request
            .extension(|| PexExtension::new(Duration::from_secs(90)).into())
            .extension(|| DontHaveExtension::new().into());
        if proxy.is_none() {
            request.extension(|| HolepunchExtension::new().into());
        }
    }
    if let Some(mut builder) = dht {
        if let Some(endpoint) = proxy {
            builder.socks5(endpoint);
        }
        match tokio::time::timeout(Duration::from_secs(8), builder.build()).await {
            Ok(Ok(dht)) => {
                if proxy.is_some() {
                    crate::network_route::set_dht_unavailable(false);
                }
                request.tracker(dht.into());
                operations.extend([
                    DhtNodesOperation::new().into(),
                    DhtPeersOperation::new().into(),
                ]);
            }
            result if proxy.is_some() => {
                // A failed DHT bootstrap must not discard an independently
                // configured strict tracker/peer route. No direct fallback:
                // both existing tracker transports and peer discovery still
                // hold the explicitly selected SOCKS endpoint.
                crate::network_route::set_dht_unavailable(true);
                let reason = match result {
                    Ok(Err(error)) => error.to_string(),
                    Err(_) => "DHT initialization timed out".to_owned(),
                    Ok(Ok(_)) => unreachable!(),
                };
                if !tracker_available {
                    anyhow::bail!("Строгий SOCKS5: DHT недоступен и нет подходящих HTTP/HTTPS/UDP-трекеров. Проверьте поддержку UDP в SOCKS5; прямого подключения нет. ({reason})");
                }
                eprintln!("fx-torrent: strict SOCKS5 DHT unavailable ({reason}); using configured trackers through the same SOCKS5 endpoint only");
            }
            _ => eprintln!("fx-torrent: DHT unavailable; using torrent trackers"),
        }
    }
    operations.push(ConnectPeersOperation::new(false).into());
    if flags.contains(TorrentFlags::Metadata) {
        operations.push(MetadataOperation::new(None).into());
    }
    Ok(request.operations(operations).build()?)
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
    arena: Arc<ArenaCharge>,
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
            Entry::Occupied(entry) => {
                // The page already holds the arena allocation. Any remaining
                // reservation for this piece would otherwise be counted
                // twice until a later cleanup path released it.
                let released = reserved.remove(piece).unwrap_or(0);
                if released > 0 {
                    ram_budget::release(released);
                }
                entry.into_mut()
            }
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
    requests: Mutex<mpsc::Receiver<Eviction>>,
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
    piece_size: usize,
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
const PREFETCH_TARGET_BYTES: usize = 4 * MIB;
const MAX_PREFETCH_PIECES: usize = 32;

fn prefetch_window(limit: usize, piece_size: usize) -> usize {
    let piece_size = piece_size.max(1);
    let max_pieces = (limit / piece_size).max(1);
    let desired = PREFETCH_TARGET_BYTES
        .div_ceil(piece_size)
        .clamp(PREFETCH_PIECES, MAX_PREFETCH_PIECES);
    desired.min((max_pieces / 2).max(1))
}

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
    fn page_present(&self, piece: PieceIndex) -> bool {
        self.ram.state.lock().unwrap().pages.contains_key(&piece)
    }

    fn window_pieces(&self) -> usize {
        prefetch_window(self.ram.limit, self.ram.piece_size)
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
        tokio::time::timeout(Duration::from_secs(5), async {
            for done in acks {
                done.await.map_err(io::Error::other)?;
            }
            Ok::<_, io::Error>(())
        })
        .await
        .map_err(|_| io::Error::other("piece eviction timed out"))??;
        Ok(freed)
    }

    /// Moves completed look-ahead pieces to the eviction queue.
    async fn reap_ready(&mut self) {
        let mut done = Vec::new();
        for piece in self.prioritized.clone() {
            if self.page_present(piece) && self.torrent.has_piece(&piece).await {
                done.push(piece);
            }
        }
        if done.is_empty() {
            return;
        }
        let lowers = done
            .iter()
            .map(|piece| (*piece, PiecePriority::None))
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
        let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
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
                || tokio::time::Instant::now() >= deadline
            {
                return Err(io::Error::other("shared RAM budget unavailable"));
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    }

    /// Ensures the requested piece and a bounded look-ahead window are
    /// prioritized and have reserved RAM capacity.
    async fn ensure_planned(&mut self, piece: PieceIndex) -> io::Result<()> {
        if self.prioritized.contains(&piece) {
            self.torrent
                .prioritize_pieces(vec![(piece, PiecePriority::Now)])
                .await;
            return Ok(());
        }
        let window = self.window_pieces();
        let total_pieces = self.ram.len.div_ceil(self.ram.piece_size);
        let mut planned = Vec::new();
        for offset in 0..window {
            let candidate = piece + offset;
            if candidate >= total_pieces {
                break;
            }
            if self.prioritized.contains(&candidate) {
                continue;
            }
            if self.lru.contains(&candidate) && self.page_present(candidate) {
                self.lru.retain(|c| *c != candidate);
                self.lru.push_back(candidate);
                continue;
            }
            if let Err(error) = self.ensure_capacity(candidate).await {
                if offset == 0 {
                    return Err(error);
                }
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
        if !planned.is_empty() {
            self.torrent.prioritize_pieces(planned).await;
        }
        Ok(())
    }

    async fn serve(mut self, mut requests: mpsc::Receiver<Fetch>) {
        let mut pending = VecDeque::new();
        loop {
            let incoming = if pending.is_empty() {
                requests.recv().await
            } else {
                tokio::select! {
                    request = requests.recv() => request,
                    _ = tokio::time::sleep(Duration::from_millis(20)) => None,
                }
            };
            if let Some(request) = incoming {
                pending.push_back((
                    request,
                    tokio::time::Instant::now() + Duration::from_secs(30),
                    false,
                ));
            } else if requests.is_closed() {
                return;
            }
            self.reap_ready().await;
            for _ in 0..pending.len() {
                let (request, deadline, planned) = pending.pop_front().unwrap();
                if request.reply.is_closed() {
                    continue;
                }
                let piece = request.start / self.ram.piece_size;
                let result = if self.lru.contains(&piece) && self.page_present(piece) {
                    self.read_ready(request.start, request.end).await
                } else if tokio::time::Instant::now() >= deadline {
                    if self.prioritized.contains(&piece) {
                        self.prioritized.retain(|candidate| *candidate != piece);
                        self.torrent
                            .prioritize_pieces(vec![(piece, PiecePriority::None)])
                            .await;
                        self.ram.release_reserved(piece);
                    }
                    Err(io::Error::other("timed out waiting for piece"))
                } else {
                    if !planned || !self.prioritized.contains(&piece) {
                        if let Err(error) = self.ensure_planned(piece).await {
                            let _ = request.reply.send(Err(error));
                            continue;
                        }
                    }
                    pending.push_back((request, deadline, true));
                    continue;
                };
                let _ = request.reply.send(result);
            }
        }
    }

    async fn read_ready(&mut self, start: usize, end: usize) -> io::Result<Bytes> {
        let size = self.ram.piece_size;
        let piece = start / size;
        let offset = start % size;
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
                let size = state.piece_size;
                let next = end
                    .min(start - start % size + size)
                    .min(start.saturating_add(MAX_HTTP_CHUNK));
                let bytes = match state.read(start, next).await {
                    Ok(bytes) => bytes,
                    Err(error) => {
                        // One diagnostic per failed read; FFmpeg otherwise only sees
                        // a truncated HTTP response and a generic I/O error.
                        eprintln!("FX HTTP read failed at {start}..{next}: {error}");
                        return Err(error);
                    }
                };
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

#[derive(Debug)]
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
    stop_server: Option<oneshot::Sender<()>>,
    fetcher: JoinHandle<()>,
    stats_id: u64,
}

impl Drop for Playback {
    fn drop(&mut self) {
        self.fetcher.abort();
        if let Some(stop) = self.stop_server.take() {
            let _ = stop.send(());
        }
        if let Ok(mut registry) = REGISTRY.lock() {
            registry.remove(&self.stats_id);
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
    start_with_route(
        bytes,
        extent,
        torrent_len,
        hash,
        id,
        CACHE_PER_STREAM,
        &[],
        crate::network_route::active_endpoint().map_err(anyhow::Error::msg)?,
    )
    .await
}

#[cfg(test)]
async fn start(
    bytes: &[u8],
    extent: std::ops::Range<usize>,
    torrent_len: usize,
    hash: &str,
    id: usize,
    limit: usize,
    local_peers: &[SocketAddr],
) -> anyhow::Result<Playback> {
    start_with_route(
        bytes,
        extent,
        torrent_len,
        hash,
        id,
        limit,
        local_peers,
        None,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn start_with_route(
    bytes: &[u8],
    extent: std::ops::Range<usize>,
    torrent_len: usize,
    hash: &str,
    id: usize,
    limit: usize,
    local_peers: &[SocketAddr],
    proxy: Option<Socks5Endpoint>,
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
    let arena_bytes = ram_budget::session_arena_bytes().max(2 * piece_size);
    let fair_share =
        (ram_budget::limit_bytes() / STREAM_SLOT_COUNT).min(ram_budget::alloc_limit_bytes());
    let session_limit = limit.min(fair_share.saturating_sub(arena_bytes));
    anyhow::ensure!(
        piece_size <= session_limit,
        "piece exceeds shared RAM buffer limit"
    );
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    while !ram_budget::try_reserve(arena_bytes) {
        anyhow::ensure!(
            !SHUTTING_DOWN.load(std::sync::atomic::Ordering::Acquire),
            "application is shutting down"
        );
        anyhow::ensure!(
            tokio::time::Instant::now() < deadline,
            "shared RAM budget unavailable"
        );
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    let arena_charge = Arc::new(ArenaCharge { bytes: arena_bytes });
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
        arena: arena_charge,
    };
    let (evict, eviction_requests) = mpsc::channel(128);
    let torrent = create_torrent(
        metadata,
        TorrentFlags::DownloadMode | TorrentFlags::Paused,
        ram.clone(),
        vec![
            CreatePiecesAndFilesOperation::new().into(),
            EvictCompleted {
                requests: Mutex::new(eviction_requests),
                ram: ram.clone(),
            }
            .into(),
        ],
        discover,
        default_dht_builder(enable_dht),
        proxy,
    )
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
    let (fetch, requests) = mpsc::channel::<Fetch>(MAX_READERS);
    let fetcher = Fetcher {
        torrent,
        ram: ram.clone(),
        evict,
        lru: VecDeque::new(),
        prioritized: VecDeque::new(),
    };
    let fetcher = tokio::spawn(fetcher.serve(requests));
    let app = Router::new().route(&route, get(video)).with_state(Server {
        fetch,
        len: extent.len(),
        offset: extent.start,
        piece_size,
        readers: Arc::new(Semaphore::new(MAX_READERS)),
    });
    let (stop_server, shutdown) = oneshot::channel();
    tokio::spawn(async move {
        let server = axum::serve(listener, app).with_graceful_shutdown(async {
            let _ = shutdown.await;
        });
        if let Err(error) = server.await {
            eprintln!("fx-torrent HTTP: {error}");
        }
    });
    REGISTRY.lock().unwrap().insert(
        stats_id,
        (hash.to_owned(), session_limit, state, started_at),
    );
    Ok(Playback {
        url,
        stop_server: Some(stop_server),
        fetcher,
        stats_id,
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn small_piece_prefetch_aims_for_four_mib_within_half_the_stream_budget() {
        assert_eq!(super::prefetch_window(16 * super::MIB, 128 * 1024), 32);
        assert_eq!(super::prefetch_window(2 * super::MIB, 128 * 1024), 8);
        assert_eq!(super::prefetch_window(16 * super::MIB, super::MIB), 8);
        assert_eq!(super::prefetch_window(128 * 1024, 128 * 1024), 1);
    }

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
        use std::sync::atomic::{AtomicUsize, Ordering};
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
        let two_sessions = std::env::var_os("PC_FX_TWO_SESSIONS").is_some();
        let peer_count = if two_sessions { 12 } else { 6 };
        for id in b'0'..b'0' + peer_count {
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
        let playback = start(
            &metadata,
            0..len,
            len,
            &hash,
            0,
            CACHE_PER_STREAM,
            &peers[..6],
        )
        .await?;
        // Each fixture listener serves one connection at a time.
        let second = if two_sessions {
            let playback = start(
                &metadata,
                0..len,
                len,
                &hash,
                1,
                CACHE_PER_STREAM,
                &peers[6..],
            )
            .await?;
            assert_eq!(super::stats_json()["sessions"], 2);
            Some(playback)
        } else {
            None
        };
        let progress = Arc::new(AtomicUsize::new(0));
        let lane = len.div_ceil(piece * MAX_READERS) * piece;
        let mut readers = tokio::task::JoinSet::new();
        for (index, first) in (0..len).step_by(lane).enumerate() {
            let last = (first + lane).min(len) - 1;
            let path = path.clone();
            let source = if index % 2 == 1 {
                second.as_ref().unwrap_or(&playback)
            } else {
                &playback
            };
            let url = source.url.clone();
            let progress = progress.clone();
            readers.spawn_blocking(move || -> anyhow::Result<()> {
                let agent: ureq::Agent = ureq::Agent::config_builder()
                    .proxy(None)
                    .timeout_global(Some(Duration::from_secs(1800)))
                    .build()
                    .into();
                let mut original = std::fs::File::open(path)?;
                original.seek(SeekFrom::Start(first as u64))?;
                let mut reply = agent
                    .get(&url)
                    .header("Range", format!("bytes={first}-{last}"))
                    .call()?;
                assert_eq!(reply.status().as_u16(), 206);
                let mut response = reply.body_mut().as_reader();
                let mut expected = vec![0; MAX_HTTP_CHUNK];
                let mut actual = vec![0; MAX_HTTP_CHUNK];
                for start in (first..=last).step_by(MAX_HTTP_CHUNK) {
                    let count = MAX_HTTP_CHUNK.min(last + 1 - start);
                    original.read_exact(&mut expected[..count])?;
                    response.read_exact(&mut actual[..count]).with_context(|| {
                        format!("HTTP stream at byte {start}: {}", super::stats_json())
                    })?;
                    assert!(actual[..count] == expected[..count], "byte offset {start}");
                    assert!(ram_budget::used_bytes() <= ram_budget::HARD_LIMIT_BYTES);
                    let before = progress.fetch_add(count, Ordering::Relaxed);
                    if before / (128 * MIB) != (before + count) / (128 * MIB) {
                        eprintln!("Verified {} MiB", (before + count) / MIB);
                    }
                }
                assert_eq!(response.read(&mut actual[..1])?, 0);
                Ok(())
            });
        }
        while let Some(result) = readers.join_next().await {
            result??;
        }
        assert_eq!(progress.load(Ordering::Relaxed), len);
        let before_seek = super::stats_json();
        assert!(before_seek["evictions"].as_u64().unwrap() > 0);
        let url = playback.url.clone();
        tokio::task::spawn_blocking(move || -> anyhow::Result<()> {
            let agent: ureq::Agent = ureq::Agent::config_builder()
                .proxy(None)
                .timeout_global(Some(Duration::from_secs(60)))
                .build()
                .into();
            let mut original = std::fs::File::open(path)?;
            let mut expected = vec![0; MAX_HTTP_CHUNK];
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
        assert!(
            super::stats_json()["downloaded_bytes"].as_u64().unwrap()
                > before_seek["downloaded_bytes"].as_u64().unwrap()
        );
        eprintln!(
            "Peak charged streaming bytes across {} session(s): {}",
            if second.is_some() { 2 } else { 1 },
            ram_budget::peak_bytes()
        );
        assert!(ram_budget::peak_bytes() <= ram_budget::HARD_LIMIT_BYTES);
        drop(second);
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
                .zip(hash.as_bytes().as_chunks::<2>().0)
                .all(|(byte, pair)| format!("{byte:02x}").as_bytes() == pair.as_slice())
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
        // A keepalive immediately before unchoke must preserve ordering.
        socket.write_all(&[0, 0, 0, 0, 0, 0, 0, 1, 1]).await?;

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
            .extension(|| MetadataExtension::new().into())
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
            .proxy(None)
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

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    #[ignore = "real-time retry cooldown integration test; loopback only"]
    async fn tracker_client_automatically_retries_and_publishes_new_peers() -> anyhow::Result<()> {
        use fx_torrent::{
            peer::PeerId,
            tracker::{AnnounceEvent, TrackerClient, TrackerEntry, TrackerState},
            InfoHash, Metrics,
        };
        use std::{
            str::FromStr,
            sync::atomic::{AtomicBool, Ordering},
        };
        let available = Arc::new(AtomicBool::new(false));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
        let address = listener.local_addr()?;
        let app = Router::new().route(
            "/announce",
            get({
                let available = available.clone();
                move || {
                    let available = available.clone();
                    async move {
                        if available.load(Ordering::SeqCst) {
                            let mut body = b"d8:intervali60e5:peers6:".to_vec();
                            body.extend_from_slice(&[127, 0, 0, 1, 0x1a, 0xe1]);
                            body.push(b'e');
                            (StatusCode::OK, body)
                        } else {
                            (
                                StatusCode::SERVICE_UNAVAILABLE,
                                b"temporary route failure".to_vec(),
                            )
                        }
                    }
                }
            }),
        );
        let server = tokio::spawn(async move { axum::serve(listener, app).await });
        let client = TrackerClient::new(Duration::from_secs(3));
        let hash = InfoHash::from_str(&"b".repeat(40))?;
        client
            .add_torrent(PeerId::new(), 6882, hash.clone(), Metrics::new())
            .await?;
        let handle = client
            .add_tracker_entry(TrackerEntry {
                tier: 0,
                url: format!("http://{address}/announce").parse()?,
            })
            .await?;
        let tracker = tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                if let Some(tracker) = client.get(&handle).await {
                    break tracker;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await?;
        for _ in 0..7 {
            client.announce_all(&hash, AnnounceEvent::Started).await;
        }
        assert_eq!(tracker.state().await, TrackerState::Disabled);
        assert!(client
            .discovered_peers(&hash)
            .await
            .unwrap_or_default()
            .is_empty());
        available.store(true, Ordering::SeqCst);
        let start = std::time::Instant::now();
        tokio::time::timeout(Duration::from_secs(35), async {
            loop {
                if client
                    .discovered_peers(&hash)
                    .await
                    .unwrap_or_default()
                    .contains(&"127.0.0.1:6881".parse().unwrap())
                {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
        })
        .await?;
        assert_eq!(tracker.state().await, TrackerState::Active);
        println!(
            "automatic tracker recovery and peer publication after {:.2}s",
            start.elapsed().as_secs_f64()
        );
        server.abort();
        Ok(())
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn udp_tracker_renegotiates_after_session_failure_and_ignores_old_packets(
    ) -> anyhow::Result<()> {
        use fx_torrent::{
            peer::PeerId,
            tracker::{AnnounceEvent, Announcement, Tracker},
            InfoHash,
        };
        use std::str::FromStr;
        let server = tokio::net::UdpSocket::bind("127.0.0.1:0").await?;
        let address = server.local_addr()?;
        let worker = tokio::spawn(async move {
            let mut buf = [0u8; 2048];
            let mut first_transaction = None;
            let mut transactions = std::collections::HashSet::new();
            for (step, action, id) in [
                (0, 0u32, 0x41727101980u64),
                (1, 1, 0x1111),
                (2, 0, 0x41727101980),
                (3, 1, 0x2222),
            ] {
                let (size, peer) =
                    tokio::time::timeout(Duration::from_secs(5), server.recv_from(&mut buf))
                        .await??;
                anyhow::ensure!(size >= 16);
                assert_eq!(u64::from_be_bytes(buf[..8].try_into()?), id);
                assert_eq!(u32::from_be_bytes(buf[8..12].try_into()?), action);
                let tx = u32::from_be_bytes(buf[12..16].try_into()?);
                assert!(transactions.insert(tx));
                let mut reply = Vec::new();
                match step {
                    0 | 2 => {
                        reply.extend_from_slice(&0u32.to_be_bytes());
                        reply.extend_from_slice(&tx.to_be_bytes());
                        reply.extend_from_slice(
                            &(if step == 0 { 0x1111u64 } else { 0x2222u64 }).to_be_bytes(),
                        );
                    }
                    1 => {
                        first_transaction = Some(tx);
                        reply.extend_from_slice(&3u32.to_be_bytes());
                        reply.extend_from_slice(&tx.to_be_bytes());
                        reply.extend_from_slice(b"connection id expired");
                    }
                    _ => {
                        let mut stale = 3u32.to_be_bytes().to_vec();
                        stale.extend_from_slice(&first_transaction.unwrap().to_be_bytes());
                        stale.extend_from_slice(b"stale");
                        server.send_to(&stale, peer).await?;
                        reply.extend_from_slice(&1u32.to_be_bytes());
                        reply.extend_from_slice(&tx.to_be_bytes());
                        reply.extend_from_slice(&60u32.to_be_bytes());
                        reply.extend_from_slice(&0u32.to_be_bytes());
                        reply.extend_from_slice(&1u32.to_be_bytes());
                        reply.extend_from_slice(&[127, 0, 0, 1, 0x1a, 0xe1]);
                    }
                }
                server.send_to(&reply, peer).await?;
            }
            Ok::<_, anyhow::Error>(())
        });
        let tracker = Tracker::builder()
            .url(format!("udp://{address}/announce").parse()?)
            .build()
            .await?;
        let announce = || Announcement {
            info_hash: InfoHash::from_str(&"a".repeat(40)).unwrap(),
            peer_id: PeerId::new(),
            peer_port: 6881,
            event: AnnounceEvent::Started,
            bytes_completed: 0,
            bytes_remaining: 100,
        };
        assert!(tracker.announce(announce()).await.is_err());
        let response = tracker.announce(announce()).await?;
        assert_eq!(
            response.peers,
            ["127.0.0.1:6881".parse::<std::net::SocketAddr>()?]
        );
        worker.await??;
        Ok(())
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn tracker_recovers_after_repeated_network_failures_without_head_probe(
    ) -> anyhow::Result<()> {
        use fx_torrent::{
            peer::PeerId,
            tracker::{AnnounceEvent, Announcement, Tracker, TrackerState},
            InfoHash,
        };
        use std::{
            str::FromStr,
            sync::atomic::{AtomicBool, AtomicUsize, Ordering},
        };
        let available = Arc::new(AtomicBool::new(false));
        let requests = Arc::new(AtomicUsize::new(0));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
        let address = listener.local_addr()?;
        let app = Router::new().route(
            "/announce",
            get({
                let available = available.clone();
                let requests = requests.clone();
                move || {
                    let available = available.clone();
                    let requests = requests.clone();
                    async move {
                        requests.fetch_add(1, Ordering::SeqCst);
                        if available.load(Ordering::SeqCst) {
                            (StatusCode::OK, "d8:intervali60e5:peers0:e")
                        } else {
                            (StatusCode::SERVICE_UNAVAILABLE, "temporary route failure")
                        }
                    }
                }
            }),
        );
        let server = tokio::spawn(async move { axum::serve(listener, app).await });
        let tracker = Tracker::builder()
            .url(format!("http://{address}/announce").parse()?)
            .build()
            .await?;
        assert_eq!(requests.load(Ordering::SeqCst), 0, "no speculative HEAD");
        let announce = || Announcement {
            info_hash: InfoHash::from_str(&"a".repeat(40)).unwrap(),
            peer_id: PeerId::new(),
            peer_port: 6881,
            event: AnnounceEvent::Started,
            bytes_completed: 0,
            bytes_remaining: 100,
        };
        for _ in 0..7 {
            assert!(tracker.announce(announce()).await.is_err());
        }
        assert_eq!(tracker.state().await, TrackerState::Disabled);
        available.store(true, Ordering::SeqCst);
        assert!(tracker.announce(announce()).await.is_ok());
        assert_eq!(tracker.state().await, TrackerState::Active);
        available.store(false, Ordering::SeqCst);
        assert!(tracker.announce(announce()).await.is_err());
        assert_eq!(
            tracker.state().await,
            TrackerState::Active,
            "cumulative errors must not disable a recovered tracker"
        );
        assert_eq!(requests.load(Ordering::SeqCst), 9);
        server.abort();
        Ok(())
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn magnet_receives_metadata_from_a_loopback_peer() -> anyhow::Result<()> {
        let _lock = TEST_BUDGET_LOCK.lock().await;
        let directory = tempfile::tempdir()?;
        let movie = vec![47; 16 * 1024];
        let metadata = fixture_torrent(&[("movie.mp4", movie.clone())], movie.len());
        let parsed = TorrentMetadata::try_from(metadata.as_slice())?;
        let hash = parsed.info_hash.v1_as_str().unwrap();
        std::fs::create_dir(directory.path().join("fixture"))?;
        std::fs::write(directory.path().join("fixture/movie.mp4"), movie)?;
        let (_seed, peer) = spawn_seed(directory.path(), &metadata, 1).await?;

        let mut compact_response = b"d8:intervali60e5:peers6:".to_vec();
        compact_response.extend_from_slice(&[127, 0, 0, 1]);
        compact_response.extend_from_slice(&peer.port().to_be_bytes());
        compact_response.push(b'e');
        let tracker = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
        let port = tracker.local_addr()?.port();
        let router = Router::new().route("/announce", get(move || async move { compact_response }));
        let tracker = tokio::spawn(async move { axum::serve(tracker, router).await });
        let magnet =
            format!("magnet:?xt=urn:btih:{hash}&tr=http%3A%2F%2F127.0.0.1%3A{port}%2Fannounce");
        let result = resolve_magnet_from_peers(&magnet, false).await;
        tracker.abort();
        let bytes = result?;
        let fetched = TorrentMetadata::try_from(bytes.as_slice())?;
        assert_eq!(fetched.info_hash, parsed.info_hash);
        assert!(fetched.info.is_some());
        Ok(())
    }

    #[derive(Clone, Copy)]
    enum OwnedDhtFailure {
        AssociationRefused,
        BootstrapSilent,
    }

    /// The advertised tracker/peer addresses are independent direct-connect
    /// traps. Only this SOCKS relay maps those addresses to the owned servers.
    /// UDP is deliberately refused or accepted-but-silent instead of forwarding.
    async fn owned_dht_failure_proxy(
        mode: OwnedDhtFailure,
        tracker: (SocketAddr, SocketAddr),
        peer: (SocketAddr, SocketAddr),
    ) -> anyhow::Result<(
        Socks5Endpoint,
        Arc<[std::sync::atomic::AtomicUsize; 3]>,
        JoinHandle<()>,
    )> {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
        let endpoint = Socks5Endpoint::new(listener.local_addr()?)?;
        // Counters: UDP association, tracker CONNECT, peer CONNECT.
        let counts = Arc::new([
            AtomicUsize::new(0),
            AtomicUsize::new(0),
            AtomicUsize::new(0),
        ]);
        let observed = counts.clone();
        let task = tokio::spawn(async move {
            while let Ok((mut client, _)) = listener.accept().await {
                let observed = observed.clone();
                tokio::spawn(async move {
                    let mut header = [0; 2];
                    client.read_exact(&mut header).await?;
                    assert_eq!(header[0], 5);
                    let mut methods = vec![0; header[1] as usize];
                    client.read_exact(&mut methods).await?;
                    assert!(methods.contains(&0));
                    client.write_all(&[5, 0]).await?;
                    let mut request = [0; 4];
                    client.read_exact(&mut request).await?;
                    assert_eq!(&request[..1], &[5]);
                    let host = match request[3] {
                        1 => {
                            let mut ip = [0; 4];
                            client.read_exact(&mut ip).await?;
                            std::net::Ipv4Addr::from(ip).to_string()
                        }
                        3 => {
                            let len = client.read_u8().await? as usize;
                            let mut name = vec![0; len];
                            client.read_exact(&mut name).await?;
                            String::from_utf8(name).unwrap()
                        }
                        _ => panic!("unexpected address type"),
                    };
                    let port = client.read_u16().await?;
                    if request[1] == 3 {
                        observed[0].fetch_add(1, Ordering::SeqCst);
                        match mode {
                            OwnedDhtFailure::AssociationRefused => {
                                client.write_all(&[5, 2, 0, 1, 127, 0, 0, 1, 0, 0]).await?;
                            }
                            OwnedDhtFailure::BootstrapSilent => {
                                let relay = tokio::net::UdpSocket::bind("127.0.0.1:0").await?;
                                let p = relay.local_addr()?.port().to_be_bytes();
                                client
                                    .write_all(&[5, 0, 0, 1, 127, 0, 0, 1, p[0], p[1]])
                                    .await?;
                                // Keep control alive and discard owned synthetic bootstrap
                                // datagrams; never resolve or send them anywhere.
                                let mut control = [0; 1];
                                let mut datagram = [0; 2048];
                                loop {
                                    tokio::select! {
                                        _ = client.read(&mut control) => break,
                                        result = relay.recv_from(&mut datagram) => {
                                            let (len, _) = result?;
                                            assert!(datagram[..len].windows(b"owned-dht.invalid".len()).any(|w| w == b"owned-dht.invalid"));
                                        }
                                    }
                                }
                            }
                        }
                    } else {
                        assert_eq!(request[1], 1);
                        let destination: SocketAddr = format!("{host}:{port}").parse().unwrap();
                        let (target, counter) = if destination == tracker.0 {
                            (tracker.1, 1)
                        } else if destination == peer.0 {
                            (peer.1, 2)
                        } else {
                            panic!("unexpected non-owned proxy destination");
                        };
                        observed[counter].fetch_add(1, Ordering::SeqCst);
                        let mut target = tokio::net::TcpStream::connect(target).await?;
                        client.write_all(&[5, 0, 0, 1, 127, 0, 0, 1, 0, 1]).await?;
                        tokio::io::copy_bidirectional(&mut client, &mut target).await?;
                    }
                    Ok::<_, io::Error>(())
                });
            }
        });
        Ok((endpoint, counts, task))
    }

    fn owned_dht_builder() -> DhtTrackerBuilder {
        let mut builder = DhtTracker::builder();
        builder.routing_node_url("owned-dht.invalid:12345");
        builder
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn strict_dht_failure_keeps_owned_tracker_and_peer_metadata_without_direct_fallback(
    ) -> anyhow::Result<()> {
        use std::sync::atomic::Ordering;
        let _lock = TEST_BUDGET_LOCK.lock().await;
        for mode in [
            OwnedDhtFailure::AssociationRefused,
            OwnedDhtFailure::BootstrapSilent,
        ] {
            let directory = tempfile::tempdir()?;
            let movie = vec![47; 16 * 1024];
            let metadata = fixture_torrent(&[("movie.mp4", movie.clone())], movie.len());
            let parsed = TorrentMetadata::try_from(metadata.as_slice())?;
            let hash = parsed.info_hash.v1_as_str().unwrap();
            std::fs::create_dir(directory.path().join("fixture"))?;
            std::fs::write(directory.path().join("fixture/movie.mp4"), movie)?;
            let (_seed, seed_addr) = spawn_seed(directory.path(), &metadata, 1).await?;
            let tracker_trap = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
            let peer_trap = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
            let (tracker_front, peer_front) = (tracker_trap.local_addr()?, peer_trap.local_addr()?);
            let mut compact_response = b"d8:intervali60e5:peers6:".to_vec();
            compact_response.extend_from_slice(&[127, 0, 0, 1]);
            compact_response.extend_from_slice(&peer_front.port().to_be_bytes());
            compact_response.push(b'e');
            let tracker = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
            let tracker_addr = tracker.local_addr()?;
            let router =
                Router::new().route("/announce", get(move || async move { compact_response }));
            let tracker_task = tokio::spawn(async move { axum::serve(tracker, router).await });
            let (endpoint, counts, proxy) = owned_dht_failure_proxy(
                mode,
                (tracker_front, tracker_addr),
                (peer_front, seed_addr),
            )
            .await?;
            let magnet = format!(
                "magnet:?xt=urn:btih:{hash}&tr=http%3A%2F%2F127.0.0.1%3A{}%2Fannounce",
                tracker_front.port()
            );
            let result = tokio::time::timeout(
                Duration::from_secs(30),
                resolve_magnet_with_dht(&magnet, Some(owned_dht_builder()), Some(endpoint)),
            )
            .await;
            proxy.abort();
            tracker_task.abort();
            let bytes = result??;
            let fetched = TorrentMetadata::try_from(bytes.as_slice())?;
            assert_eq!(fetched.info_hash, parsed.info_hash);
            assert!(fetched.info.is_some());
            assert!(
                crate::network_route::dht_unavailable(),
                "DHT degradation must be visible"
            );
            assert!(
                counts.iter().all(|count| count.load(Ordering::SeqCst) > 0),
                "must attempt DHT and use both proxied tracker and peer"
            );
            for trap in [&tracker_trap, &peer_trap] {
                assert!(
                    tokio::time::timeout(Duration::from_millis(100), trap.accept())
                        .await
                        .is_err(),
                    "strict mode reached a direct endpoint"
                );
            }
        }
        crate::network_route::set_dht_unavailable(false);
        Ok(())
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn strict_dht_failure_without_tracker_is_actionable_and_fail_closed() -> anyhow::Result<()>
    {
        use std::sync::atomic::Ordering;
        let _lock = TEST_BUDGET_LOCK.lock().await;
        for (mode, tracker, expected_reason) in [
            (
                OwnedDhtFailure::AssociationRefused,
                "",
                "SOCKS5 DHT UDP association failed",
            ),
            (
                OwnedDhtFailure::BootstrapSilent,
                "&tr=ftp%3A%2F%2F127.0.0.1%3A1%2Fannounce",
                "SOCKS5 DHT bootstrap did not return a verified numeric node",
            ),
        ] {
            let trap = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
            let address = trap.local_addr()?;
            let (endpoint, counts, proxy) =
                owned_dht_failure_proxy(mode, (address, address), (address, address)).await?;
            let magnet = format!("magnet:?xt=urn:btih:{}{tracker}", "a".repeat(40));
            let result = tokio::time::timeout(
                Duration::from_secs(8),
                resolve_magnet_with_dht(&magnet, Some(owned_dht_builder()), Some(endpoint)),
            )
            .await?;
            proxy.abort();
            let error = result.unwrap_err().to_string();
            assert!(error.contains("нет подходящих HTTP/HTTPS/UDP-трекеров"));
            assert!(error.contains(expected_reason), "{error}");
            assert!(counts[0].load(Ordering::SeqCst) > 0);
            assert!(counts[1..].iter().all(|c| c.load(Ordering::SeqCst) == 0));
            assert!(
                tokio::time::timeout(Duration::from_millis(100), trap.accept())
                    .await
                    .is_err()
            );
            assert!(crate::network_route::dht_unavailable());
        }
        crate::network_route::set_dht_unavailable(false);
        Ok(())
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    #[ignore = "requires explicit isolated loopback network namespace and temporary profile"]
    async fn rutor_search_adds_loopback_magnet_and_deduplicates() -> anyhow::Result<()> {
        use std::io::Write;

        anyhow::ensure!(
            std::env::var("PIRATE_CINEMA_RUTOR_QA").ok().as_deref() == Some("1"),
            "set PIRATE_CINEMA_RUTOR_QA=1 inside an isolated loopback-only network namespace"
        );
        let profile = std::path::PathBuf::from(
            std::env::var_os("PIRATE_CINEMA_DATA_DIR")
                .ok_or_else(|| anyhow::anyhow!("PIRATE_CINEMA_DATA_DIR is required"))?,
        );
        anyhow::ensure!(
            profile.is_dir(),
            "PIRATE_CINEMA_DATA_DIR must be an existing directory: {}",
            profile.display()
        );
        let mut entries = std::fs::read_dir(&profile)?;
        anyhow::ensure!(
            entries.next().is_none(),
            "PIRATE_CINEMA_DATA_DIR must be empty: {}",
            profile.display()
        );

        let _lock = TEST_BUDGET_LOCK.lock().await;
        let directory = tempfile::tempdir()?;
        let movie = vec![47; 16 * 1024];
        let metadata = fixture_torrent(&[("movie.mp4", movie.clone())], movie.len());
        let parsed = TorrentMetadata::try_from(metadata.as_slice())?;
        let hash = parsed
            .info_hash
            .v1_as_str()
            .ok_or_else(|| anyhow::anyhow!("missing v1 hash"))?
            .to_ascii_lowercase();
        std::fs::create_dir(directory.path().join("fixture"))?;
        std::fs::write(directory.path().join("fixture/movie.mp4"), &movie)?;
        let (_seed, peer) = spawn_seed(directory.path(), &metadata, 1).await?;

        let mut compact_response = b"d8:intervali60e5:peers6:".to_vec();
        compact_response.extend_from_slice(&[127, 0, 0, 1]);
        compact_response.extend_from_slice(&peer.port().to_be_bytes());
        compact_response.push(b'e');
        let tracker_listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
        let tracker_port = tracker_listener.local_addr()?.port();
        let router = Router::new().route("/announce", get(move || async move { compact_response }));
        let tracker = tokio::spawn(async move { axum::serve(tracker_listener, router).await });
        let magnet = format!(
            "magnet:?xt=urn:btih:{hash}&tr=http%3A%2F%2F127.0.0.1%3A{tracker_port}%2Fannounce"
        );

        let alias_hash = "b".repeat(40);
        let index = serde_json::json!([
            {
                "Title": "Rutor QA Loopback",
                "Name": "loopback-fixture",
                "Magnet": magnet.clone(),
                "Size": movie.len().to_string(),
                "Seed": 42,
                "Tracker": "Loopback QA"
            },
            {
                "Title": "Rutor QA Loopback",
                "Magnet": "magnet:?xt=urn:btih:invalid",
                "Hash": "invalid",
                "Seed": 999
            },
            {
                "Name": "Rutor Alias",
                "Hash": alias_hash.clone(),
                "Seed": 3
            }
        ]);
        let mut encoder = flate2::write::DeflateEncoder::new(Vec::new(), Default::default());
        encoder.write_all(index.to_string().as_bytes())?;
        let compressed = encoder.finish()?;
        let index_dir = profile.join("rqbit");
        std::fs::create_dir_all(&index_dir)?;
        std::fs::write(index_dir.join("rutor.ls"), compressed)?;

        let embedded =
            crate::embedded::search(&profile, "Rutor QA Loopback").map_err(anyhow::Error::msg)?;
        assert_eq!(embedded.len(), 1);
        assert_eq!(embedded[0].hash, hash);
        assert_eq!(embedded[0].magnet, magnet);
        let alias = crate::embedded::search(&profile, "Rutor Alias").map_err(anyhow::Error::msg)?;
        assert_eq!(alias.len(), 1);
        assert_eq!(alias[0].hash, alias_hash);
        assert!(crate::embedded::search(&profile, "Rutor QA Missing")
            .map_err(anyhow::Error::msg)?
            .is_empty());

        let found = tokio::task::spawn_blocking(|| {
            let query = "Rutor QA Loopback";
            crate::desktop_engine::search_source_titles("rutor", query, &[query.to_owned()])
                .map_err(anyhow::Error::msg)
        })
        .await??;
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].hash, hash);
        assert_eq!(found[0].magnet, magnet);

        let link = found[0].magnet.clone();
        let title = found[0].title.clone();
        let added = tokio::task::spawn_blocking({
            let link = link.clone();
            let title = title.clone();
            move || crate::desktop_engine::add_magnet("", &link, &title).map_err(anyhow::Error::msg)
        })
        .await??;
        assert!(!added.already_exists);
        assert_eq!(added.hash, hash);

        let (_, library) = tokio::task::spawn_blocking(|| {
            crate::desktop_engine::read_library("").map_err(anyhow::Error::msg)
        })
        .await??;
        assert_eq!(library.len(), 1);
        assert_eq!(library[0].hash, hash);

        let files = tokio::task::spawn_blocking({
            let hash = hash.clone();
            move || {
                crate::desktop_engine::torrent_video_files("", &hash).map_err(anyhow::Error::msg)
            }
        })
        .await??;
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].name, "movie.mp4");
        assert_eq!(files[0].path, "movie.mp4");
        assert_eq!(files[0].length, movie.len() as u64);

        let added_again = tokio::task::spawn_blocking({
            let link = link.clone();
            let title = title.clone();
            move || crate::desktop_engine::add_magnet("", &link, &title).map_err(anyhow::Error::msg)
        })
        .await??;
        assert!(added_again.already_exists);
        assert_eq!(added_again.hash, hash);
        let (_, library_again) = tokio::task::spawn_blocking(|| {
            crate::desktop_engine::read_library("").map_err(anyhow::Error::msg)
        })
        .await??;
        assert_eq!(library_again, library);

        let invalid = tokio::task::spawn_blocking(|| {
            crate::desktop_engine::add_magnet("", "magnet:?xt=urn:btih:not-a-valid-hash", "Invalid")
                .map_err(anyhow::Error::msg)
        })
        .await?;
        assert!(invalid.is_err());
        let (_, library_after_invalid) = tokio::task::spawn_blocking(|| {
            crate::desktop_engine::read_library("").map_err(anyhow::Error::msg)
        })
        .await??;
        assert_eq!(library_after_invalid, library);

        tracker.abort();
        Ok(())
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn strict_socks_owned_peer_stream_and_range() -> anyhow::Result<()> {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let _lock = TEST_BUDGET_LOCK.lock().await;
        let directory = tempfile::tempdir()?;
        let movie: Vec<u8> = (0..64 * 1024).map(|i| (i % 251) as u8).collect();
        let metadata = fixture_torrent(&[("movie.mp4", movie.clone())], 16 * 1024);
        let parsed = TorrentMetadata::try_from(metadata.as_slice())?;
        let hash = parsed.info_hash.v1_as_str().unwrap().to_ascii_lowercase();
        std::fs::create_dir(directory.path().join("fixture"))?;
        std::fs::write(directory.path().join("fixture/movie.mp4"), &movie)?;
        let (_seed, peer) = spawn_seed(directory.path(), &metadata, 4).await?;
        let proxy = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
        let endpoint = Socks5Endpoint::new(proxy.local_addr()?)?;
        let count = Arc::new(AtomicUsize::new(0));
        let counted = count.clone();
        let relay = tokio::spawn(async move {
            loop {
                let (mut client, _) = proxy.accept().await?;
                let counted = counted.clone();
                tokio::spawn(async move {
                    let mut greeting = [0; 3];
                    client.read_exact(&mut greeting).await?;
                    assert_eq!(greeting, [5, 1, 0]);
                    client.write_all(&[5, 0]).await?;
                    let mut request = [0; 10];
                    client.read_exact(&mut request).await?;
                    assert_eq!(&request[..8], &[5, 1, 0, 1, 127, 0, 0, 1]);
                    assert_eq!(u16::from_be_bytes([request[8], request[9]]), peer.port());
                    let mut target = tokio::net::TcpStream::connect(peer).await?;
                    counted.fetch_add(1, Ordering::SeqCst);
                    client.write_all(&[5, 0, 0, 1, 127, 0, 0, 1, 0, 1]).await?;
                    tokio::io::copy_bidirectional(&mut client, &mut target).await?;
                    Ok::<_, io::Error>(())
                });
            }
            #[allow(unreachable_code)]
            Ok::<_, io::Error>(())
        });
        let playback = start_with_route(
            &metadata,
            0..movie.len(),
            movie.len(),
            &hash,
            0,
            CACHE_PER_STREAM,
            &[peer],
            Some(endpoint),
        )
        .await?;
        let url = playback.url.clone();
        tokio::task::spawn_blocking(move || {
            fetch_range(&url, &movie, 32 * 1024, 48 * 1024 - 1)?;
            fetch_range(&url, &movie, 0, 16 * 1024 - 1)
        })
        .await??;
        assert!(
            count.load(Ordering::SeqCst) > 0,
            "peer traffic must use the owned SOCKS relay"
        );
        drop(playback);
        relay.abort();
        wait_released().await;
        Ok(())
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
                .proxy(None)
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
        #[cfg(feature = "desktop")]
        {
            let destination = directory.path().join("exported.mp4");
            let expected = expected.clone();
            let url = playback.url.clone();
            tokio::task::spawn_blocking(move || -> anyhow::Result<()> {
                crate::desktop_engine::save_video_stream(&url, expected.len() as u64, &destination)
                    .map_err(anyhow::Error::msg)?;
                assert_eq!(std::fs::read(destination)?, expected);
                Ok(())
            })
            .await??;
        }
        let url = playback.url.clone();
        tokio::task::spawn_blocking(move || -> anyhow::Result<()> {
            for (first, last) in [
                (0, 100),
                (3 * piece, 4 * piece + 200),
                (piece - 112, piece + 59),
                (0, 100),
                (expected.len() - 112, expected.len() - 1),
            ] {
                let agent: ureq::Agent = ureq::Agent::config_builder().proxy(None).build().into();
                let mut response = agent
                    .get(&url)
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

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn writing_into_existing_page_releases_its_reservation() -> anyhow::Result<()> {
        let _lock = TEST_BUDGET_LOCK.lock().await;
        let piece = 16 * 1024;
        let before = ram_budget::used_bytes();
        assert!(ram_budget::try_reserve(2 * piece));
        let mut initial = Pieces::default();
        initial.pages.insert(0, vec![0u8; piece].into_boxed_slice());
        initial.used = piece;
        initial.reserved.insert(0, piece);
        let state = Arc::new(Mutex::new(initial));
        let ram = Ram {
            state: state.clone(),
            len: piece,
            limit: 4 * piece,
            piece_size: piece,
            metrics: Metrics::default(),
            _slot: Arc::new(STREAM_SLOTS.clone().try_acquire_owned()?),
            arena: Arc::new(ArenaCharge { bytes: 0 }),
        };
        let payload = vec![0x5A; 1024];
        assert_eq!(
            StorageExtension::write(&ram, &payload, &0, 0).await?,
            payload.len()
        );
        {
            let state = state.lock().unwrap();
            assert!(state.reserved.is_empty());
            assert_eq!(state.pages[&0][..payload.len()], payload[..]);
        }
        assert_eq!(ram_budget::used_bytes(), before + piece);
        drop(ram);
        drop(state);
        assert_eq!(ram_budget::used_bytes(), before);
        Ok(())
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn buffer_status_reports_effective_headroom_for_small_limits() {
        let _lock = TEST_BUDGET_LOCK.lock().await;
        let _restore = RestoreLimit(ram_budget::limit_bytes());
        for (limit_mib, headroom_mib) in [(16, 2), (64, 8), (1536, 32)] {
            let applied = crate::desktop_engine::set_buffer_limit_mib(limit_mib);
            assert_eq!(applied, limit_mib);
            let status = crate::desktop_engine::buffer_status();
            assert_eq!(status["limit_bytes"], (limit_mib as u64) * MIB as u64);
            assert_eq!(
                status["headroom_reserve_bytes"],
                (headroom_mib as u64) * MIB as u64,
                "unexpected headroom reserve for {limit_mib} MiB limit"
            );
        }
    }

    #[test]
    fn extension_plan_keeps_private_and_metadata_only_sessions_minimal() {
        let bytes = fixture_torrent(&[("movie.mp4", vec![7; 16 * 1024])], 16 * 1024);
        let public = TorrentMetadata::try_from(bytes.as_slice()).unwrap();
        let mut private = public.clone();
        private.info.as_mut().unwrap().private = true;

        let metadata_only = extension_plan(&public, TorrentFlags::Metadata, false);
        assert_eq!(
            metadata_only,
            ExtensionPlan {
                metadata: true,
                swarm: false
            }
        );
        let metadata_with_dht = extension_plan(&public, TorrentFlags::Metadata, true);
        assert_eq!(
            metadata_with_dht,
            ExtensionPlan {
                metadata: true,
                swarm: false
            }
        );
        let public_download = extension_plan(
            &public,
            TorrentFlags::DownloadMode | TorrentFlags::Paused,
            true,
        );
        assert_eq!(
            public_download,
            ExtensionPlan {
                metadata: true,
                swarm: true
            }
        );
        let private_download = extension_plan(
            &private,
            TorrentFlags::DownloadMode | TorrentFlags::Paused,
            true,
        );
        assert_eq!(
            private_download,
            ExtensionPlan {
                metadata: false,
                swarm: false
            }
        );
        let local_only = extension_plan(
            &public,
            TorrentFlags::DownloadMode | TorrentFlags::Paused,
            false,
        );
        assert_eq!(
            local_only,
            ExtensionPlan {
                metadata: false,
                swarm: false
            }
        );
    }
    #[tokio::test]
    async fn completed_unwanted_pieces_do_not_trigger_endgame() -> anyhow::Result<()> {
        let piece_size = 16 * 1024;
        let bytes = fixture_torrent(&[("movie.mp4", vec![1; 3 * piece_size])], piece_size);
        let metadata = TorrentMetadata::try_from(bytes.as_slice())?;
        let hash = metadata.info_hash.clone();
        let _torrent = Torrent::request()
            .metadata(metadata)
            .storage(|_| fx_torrent::storage::MemoryStorage::new().into())
            .piece_picker(move |handle, max, pool, storage, options| {
                let mut picker =
                    FxPiecePicker::new(handle, pool, storage, vec![], piece_size, max, options);
                let pieces = (0..3)
                    .map(|id| fx_torrent::Piece::new(hash.clone(), id, id * piece_size, piece_size))
                    .collect::<Vec<_>>();
                picker.set_pieces(&pieces);
                for id in 0..2 {
                    picker.set_completed(&id);
                    picker.set_priority(&id, PiecePriority::None);
                }
                assert!(!picker.is_end_game());
                picker.into()
            })
            .build()?;
        Ok(())
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn ranges_continue_on_another_peer_after_disconnect() -> anyhow::Result<()> {
        let _lock = TEST_BUDGET_LOCK.lock().await;
        let directory = tempfile::tempdir()?;
        let path = directory.path().join("movie.mp4");
        let piece = 64 * 1024;
        let movie: Arc<[u8]> = (0..16 * piece)
            .map(|offset| ((offset >> 8) % 251) as u8)
            .collect();
        let len = movie.len();
        std::fs::write(&path, &movie)?;
        let metadata = fixture_torrent(&[("movie.mp4", movie.to_vec())], piece);
        let parsed = TorrentMetadata::try_from(metadata.as_slice())?;
        let hash = parsed.info_hash.v1_as_str().unwrap().to_ascii_lowercase();
        let primary = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
        let secondary = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
        let peers = [primary.local_addr()?, secondary.local_addr()?];
        let first = tokio::spawn({
            let path = path.clone();
            let hash = hash.clone();
            async move {
                let (socket, _) = primary.accept().await?;
                serve_owned_fixture(socket, &path, &hash, piece, len, b'0').await
            }
        });
        let playback = start(&metadata, 0..len, len, &hash, 0, 4 * piece, &peers).await?;
        let url = playback.url.clone();
        let expected = movie.clone();
        tokio::task::spawn_blocking(move || fetch_range(&url, &expected, 0, piece - 1)).await??;
        first.abort();
        let _ = first.await;
        let url = playback.url.clone();
        let expected = movie.clone();
        let far =
            tokio::task::spawn_blocking(move || fetch_range(&url, &expected, len - piece, len - 1));
        tokio::time::timeout(Duration::from_secs(5), async {
            let last = len / piece - 1;
            loop {
                let waiting = REGISTRY
                    .lock()
                    .unwrap()
                    .values()
                    .any(|(_, _, state, _)| state.lock().unwrap().reserved.contains_key(&last));
                if waiting {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await?;
        let url = playback.url.clone();
        tokio::time::timeout(
            Duration::from_secs(5),
            tokio::task::spawn_blocking(move || fetch_range(&url, &movie, 0, piece - 1)),
        )
        .await???;
        let backup = tokio::spawn(async move {
            while let Ok((socket, _)) = secondary.accept().await {
                let _ = serve_owned_fixture(socket, &path, &hash, piece, len, b'1').await;
            }
        });
        far.await??;
        drop(playback);
        backup.abort();
        wait_released().await;
        Ok(())
    }
}
