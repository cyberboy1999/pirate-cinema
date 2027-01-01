//! Synchronous desktop boundary around the shared asynchronous engine.
//! All calls are made from blocking workers; the engine owns a separate runtime.
use crate::{magnet_info_hash, AddResult, SearchResult, Torrent, VideoFile};
use std::{
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};

static ENGINE_SHUTTING_DOWN: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
static RUNTIME: OnceLock<tokio::runtime::Runtime> = OnceLock::new();

fn catalog() -> Result<rusqlite::Connection, String> {
    catalog_at(&profile_dir()?.join("history.sqlite"))
}

fn catalog_at(path: &Path) -> Result<rusqlite::Connection, String> {
    crate::history::HistoryStore::open(path).map_err(|e| e.to_string())?;
    let mut db = rusqlite::Connection::open(path).map_err(|e| e.to_string())?;
    db.busy_timeout(std::time::Duration::from_secs(5))
        .map_err(|e| e.to_string())?;
    let transaction = db.transaction().map_err(|e| e.to_string())?;
    let exists: bool = transaction.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='engine_library')", [], |row| row.get(0)).map_err(|e| e.to_string())?;
    if !exists {
        // Import cached card identities once, without contacting the former service.
        transaction.execute_batch("CREATE TABLE engine_library(hash TEXT PRIMARY KEY,title TEXT NOT NULL);
            INSERT OR IGNORE INTO engine_library SELECT torrent_hash,title FROM media_metadata;
            INSERT OR IGNORE INTO engine_library SELECT torrent_hash,MAX(file_name) FROM media_file_history GROUP BY torrent_hash;")
            .map_err(|e| e.to_string())?;
    }
    transaction.commit().map_err(|e| e.to_string())?;
    Ok(db)
}

pub(crate) fn runtime() -> Result<&'static tokio::runtime::Runtime, String> {
    if let Some(runtime) = RUNTIME.get() {
        return Ok(runtime);
    }
    let runtime = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
    let _ = RUNTIME.set(runtime);
    RUNTIME
        .get()
        .ok_or("Runtime torrent-движка недоступен".into())
}

pub fn profile_dir() -> Result<PathBuf, String> {
    if let Some(root) = std::env::var_os("PIRATE_CINEMA_DATA_DIR") {
        return Ok(root.into());
    }
    #[cfg(all(target_os = "linux", feature = "desktop"))]
    if let Some(root) = crate::linux_profile::active_flatpak_profile() {
        return Ok(root);
    }
    if let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
    {
        let portable = dir.join("portable-data");
        if portable.is_dir() {
            return Ok(portable);
        }
    }
    #[cfg(windows)]
    let root = PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA не задан")?);
    #[cfg(not(windows))]
    let root = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".local/share")))
        .ok_or("HOME не задан")?;
    Ok(root.join("Pirate Cinema"))
}

// Kept as a data-directory helper for existing history/cache callers.
pub fn default_data_dir() -> Result<PathBuf, String> {
    Ok(profile_dir()?.join("rqbit"))
}

pub fn health_version(_: &str) -> Result<String, String> {
    if ENGINE_SHUTTING_DOWN.load(std::sync::atomic::Ordering::Acquire) {
        return Err("Приложение завершает работу".into());
    }
    runtime()?;
    Ok("FX-Torrent 0.10.3".into())
}
pub fn read_library(endpoint: &str) -> Result<(String, Vec<Torrent>), String> {
    let version = health_version(endpoint)?;
    let mut db = catalog()?;
    crate::fx_catalog::import_legacy_library(&mut db, &profile_dir()?)
        .map_err(|error| error.to_string())?;
    let mut query = db
        .prepare("SELECT hash,title FROM engine_library ORDER BY rowid DESC")
        .map_err(|e| e.to_string())?;
    let torrents = query
        .query_map([], |row| {
            Ok(Torrent {
                hash: row.get(0)?,
                title: row.get(1)?,
            })
        })
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    Ok((version, torrents))
}
pub fn torrent_video_files(_: &str, hash: &str) -> Result<Vec<VideoFile>, String> {
    Ok(fx_metadata(hash, None)?.files())
}
pub fn stream_url(_: &str, hash: &str, file: &VideoFile) -> Result<String, String> {
    open_playback(hash, file).map(|playback| playback.url)
}

pub(crate) struct PlaybackSource {
    pub(crate) url: String,
    _playback: crate::fx_stream::Playback,
}

fn fx_error(error: anyhow::Error, stage: &str) -> String {
    if error.is::<tokio::time::error::Elapsed>() {
        return format!("FX-Torrent: истекло время ожидания ({stage}). Проверьте соединение и повторите попытку.");
    }
    format!("fx-torrent: {error:#}")
}

fn fx_metadata(hash: &str, magnet: Option<&str>) -> Result<crate::fx_catalog::Metadata, String> {
    use crate::fx_catalog::{self, Metadata};
    let db = catalog()?;
    fx_catalog::create_table(&db).map_err(|error| error.to_string())?;
    if let Some(metadata) = fx_catalog::load(&db, hash).map_err(|error| error.to_string())? {
        return Ok(metadata);
    }
    let fallback = format!("magnet:?xt=urn:btih:{hash}");
    let bytes = runtime()?
        .block_on(crate::fx_stream::resolve_magnet(
            magnet.unwrap_or(&fallback),
        ))
        .map_err(|error| fx_error(error, "получение метаданных"))?;
    let metadata = Metadata::parse(bytes).map_err(|error| error.to_string())?;
    if metadata.hash != hash {
        return Err("fx-torrent: хэш метаданных не совпадает с magnet".into());
    }
    fx_catalog::store(&db, &metadata).map_err(|error| error.to_string())?;
    Ok(metadata)
}

pub(crate) fn open_playback(hash: &str, file: &VideoFile) -> Result<PlaybackSource, String> {
    let metadata = fx_metadata(hash, None)?;
    let playback = runtime()?
        .block_on(metadata.playback(file))
        .map_err(|error| fx_error(error, "подготовка воспроизведения"))?;
    Ok(PlaybackSource {
        url: playback.url.clone(),
        _playback: playback,
    })
}
/// Writes the original selected file to an explicit destination. The FX
/// playback lease keeps the loopback stream alive until the copy completes.
#[cfg(feature = "desktop")]
pub fn save_video_file(hash: &str, file: &VideoFile, destination: &Path) -> Result<(), String> {
    if destination.exists() {
        return Err("Destination file already exists".into());
    }
    let source = open_playback(hash, file)?;
    save_video_stream(&source.url, file.length, destination)
}

#[cfg(feature = "desktop")]
pub(crate) fn save_video_stream(url: &str, length: u64, destination: &Path) -> Result<(), String> {
    if !crate::loopback_url(url) {
        return Err("Video copy requires an app-owned loopback source".into());
    }
    const COPY_BUDGET: usize = 64 * 1024;
    struct CopyCharge;
    impl Drop for CopyCharge {
        fn drop(&mut self) {
            crate::ram_budget::release(COPY_BUDGET);
        }
    }

    if !crate::ram_budget::try_reserve(COPY_BUDGET) {
        return Err("Shared media buffer is full".into());
    }
    let _charge = CopyCharge;
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .proxy(None)
        .max_redirects(0)
        .input_buffer_size(16 * 1024)
        .output_buffer_size(16 * 1024)
        .timeout_recv_response(Some(std::time::Duration::from_secs(30)))
        .build()
        .into();
    let mut response = agent.get(url).call().map_err(|error| error.to_string())?;
    if response.status().as_u16() != 200 {
        return Err(format!("Unexpected source status {}", response.status()));
    }
    publish_video_copy(response.body_mut().as_reader(), length, destination)
        .map_err(|error| error.to_string())
}

#[cfg(feature = "desktop")]
fn publish_video_copy(
    mut source: impl std::io::Read,
    length: u64,
    destination: &Path,
) -> std::io::Result<()> {
    use std::io::Read;
    let dir = destination
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "Missing destination directory",
            )
        })?;
    let mut output = tempfile::Builder::new()
        .prefix(".pirate-cinema-")
        .suffix(".part")
        .tempfile_in(dir)?;
    let bytes = std::io::copy(&mut source.by_ref().take(length), &mut output)?;
    if bytes != length || source.read(&mut [0])? != 0 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "Unexpected source size",
        ));
    }
    output.as_file().sync_all()?;
    output
        .persist_noclobber(destination)
        .map_err(|error| error.error)?;
    Ok(())
}

pub fn is_active(hash: &str) -> Result<bool, String> {
    Ok(crate::fx_stream::is_active(hash))
}

pub fn add_magnet(_: &str, magnet: &str, title: &str) -> Result<AddResult, String> {
    if magnet.starts_with("http://") || magnet.starts_with("https://") {
        let preferences = crate::settings::load_preferences(&profile_dir()?.join("settings.json"))?;
        let origin = |url: &str| url.split('/').take(3).collect::<Vec<_>>().join("/");
        if preferences.torznab_url.is_empty() || origin(magnet) != origin(&preferences.torznab_url)
        {
            return Err("Ссылка загрузки не принадлежит настроенному Torznab".into());
        }
        let agent = crate::torznab_agent(magnet, Duration::from_secs(20));
        let mut response = agent
            .get(magnet)
            .call()
            .map_err(|_| "Torznab: не удалось скачать torrent")?;
        if !response.status().is_success() {
            return Err("Torznab: сервер не вернул файл torrent напрямую".into());
        }
        let bytes = response
            .body_mut()
            .with_config()
            .limit(8 * 1024 * 1024)
            .read_to_vec()
            .map_err(|_| "Torznab: ошибка чтения torrent")?;
        let db = catalog()?;
        let metadata =
            crate::fx_catalog::Metadata::parse(bytes).map_err(|error| error.to_string())?;
        let already_exists = fx_library_contains(&db, &metadata.hash)?;
        let hash = save_fx_torrent(db, metadata, title, true)?;
        return Ok(AddResult {
            hash,
            already_exists,
        });
    }
    let hash = magnet_info_hash(magnet).ok_or("Нужна корректная magnet-ссылка")?;
    let db = catalog()?;
    let already_exists = fx_library_contains(&db, &hash)?;
    let metadata = fx_metadata(&hash, Some(magnet))?;
    let hash = save_fx_torrent(db, metadata, title, true)?;
    Ok(AddResult {
        hash,
        already_exists,
    })
}

pub fn import_torrent_file(path: &Path, title: &str) -> Result<String, String> {
    use std::io::Read;
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .map_err(|e| e.to_string())?
        .take(8 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    let metadata = crate::fx_catalog::Metadata::parse(bytes).map_err(|error| error.to_string())?;
    save_fx_torrent(catalog()?, metadata, title, false)
}
pub fn remove_torrent(_: &str, hash: &str) -> Result<(), String> {
    let mut db = catalog()?;
    crate::fx_catalog::create_table(&db).map_err(|error| error.to_string())?;
    let transaction = db.transaction().map_err(|error| error.to_string())?;
    for sql in [
        "DELETE FROM fx_torrent_metadata WHERE hash=?1",
        "DELETE FROM engine_library WHERE hash=?1",
    ] {
        transaction
            .execute(sql, [hash])
            .map_err(|error| error.to_string())?;
    }
    transaction.commit().map_err(|error| error.to_string())
}

fn fx_library_contains(db: &rusqlite::Connection, hash: &str) -> Result<bool, String> {
    db.query_row(
        "SELECT EXISTS(SELECT 1 FROM engine_library WHERE hash=?1)",
        [hash],
        |row| row.get(0),
    )
    .map_err(|error| error.to_string())
}

fn save_fx_torrent(
    mut db: rusqlite::Connection,
    metadata: crate::fx_catalog::Metadata,
    title: &str,
    update_title: bool,
) -> Result<String, String> {
    crate::fx_catalog::create_table(&db).map_err(|error| error.to_string())?;
    let transaction = db.transaction().map_err(|error| error.to_string())?;
    crate::fx_catalog::store(&transaction, &metadata).map_err(|error| error.to_string())?;
    let sql = if update_title {
        "INSERT INTO engine_library(hash,title) VALUES(?1,?2) ON CONFLICT(hash) DO UPDATE SET title=excluded.title"
    } else {
        "INSERT OR IGNORE INTO engine_library(hash,title) VALUES(?1,?2)"
    };
    transaction
        .execute(sql, (&metadata.hash, title))
        .map_err(|error| error.to_string())?;
    transaction.commit().map_err(|error| error.to_string())?;
    Ok(metadata.hash)
}
pub fn search_all_sources(
    _: &str,
    selected_source: &str,
    query: &str,
) -> Result<Vec<SearchResult>, String> {
    let mut titles = vec![query.trim().to_owned()];
    let movie = crate::metadata::lookup_search(query).ok().flatten();
    if let Some(movie) = movie {
        titles.extend(alternate_search_titles(
            query,
            [&movie.title, &movie.original_title],
        ));
    }
    search_source_titles(selected_source, query, &titles)
}

pub fn alternate_search_titles(query: &str, candidates: [&str; 2]) -> Vec<String> {
    let mut titles: Vec<String> = Vec::new();
    for title in candidates.map(str::trim) {
        if !title.is_empty()
            && !query.trim().eq_ignore_ascii_case(title)
            && !titles.iter().any(|other| other.eq_ignore_ascii_case(title))
        {
            titles.push(title.to_owned());
        }
    }
    titles
}

/// Search the selected source using already resolved titles, without a metadata lookup.
pub fn search_source_titles(
    selected_source: &str,
    original_query: &str,
    titles: &[String],
) -> Result<Vec<SearchResult>, String> {
    search_source_titles_at(&profile_dir()?, selected_source, original_query, titles)
}

fn search_source_titles_at(
    root: &Path,
    selected_source: &str,
    original_query: &str,
    titles: &[String],
) -> Result<Vec<SearchResult>, String> {
    let path = root.join("settings.json");
    let source = if selected_source.is_empty() {
        crate::settings::search_source(&path)?
    } else {
        selected_source.to_owned()
    };
    let preferences = crate::settings::load_preferences(&path)?;
    let mut found = Vec::new();
    let mut errors = Vec::new();
    let mut succeeded = false;
    let cached = if matches!(source.as_str(), "torrents_csv" | "torznab") {
        None
    } else {
        crate::embedded::search_cached_aliases(root, titles)
    };
    if source == "torznab" {
        found = search_torznab_titles(
            &preferences.torznab_url,
            &preferences.torznab_api_key,
            titles,
        )?;
        succeeded = true;
    } else if let Some(items) = cached {
        succeeded = true;
        found = items;
    } else {
        for query in titles.iter().take(3) {
            let response = match source.as_str() {
                "torrents_csv" => search_torrents_csv(query),
                _ => crate::embedded::search(root, query),
            };
            match response {
                Ok(items) => {
                    succeeded = true;
                    found.extend(items);
                }
                Err(error) => errors.push(error),
            }
        }
    }
    if !succeeded {
        return Err(errors.join("; "));
    }
    let wanted_year = crate::catalog::clean_title(original_query).1;
    let mut seen = std::collections::HashSet::new();
    found.retain(|item| {
        let year = crate::catalog::clean_title(&item.title).1;
        !wanted_year.is_some_and(|wanted| year.is_some_and(|actual| actual != wanted))
            && seen.insert(item.hash.clone())
    });
    Ok(found)
}
pub fn shutdown() {
    ENGINE_SHUTTING_DOWN.store(true, std::sync::atomic::Ordering::Release);
    crate::fx_stream::shutdown();
    // Legacy librqbit data under <profile>/rqbit is intentionally preserved.
}
fn encode(value: &str) -> String {
    value
        .bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

fn relevant_results(results: Vec<SearchResult>, query: &str) -> Vec<SearchResult> {
    let words = |text: &str| {
        text.to_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    let wanted = words(query);
    let mut seen = std::collections::HashSet::new();
    results
        .into_iter()
        .filter(|item| {
            let title = words(&item.title);
            wanted.iter().all(|word| title.contains(word))
                && !title.iter().any(|word| {
                    [
                        "mp3",
                        "flac",
                        "repack",
                        "fitgirl",
                        "igruha",
                        "soundtrack",
                        "ost",
                    ]
                    .contains(&word.as_str())
                })
                && seen.insert(item.hash.clone())
        })
        .collect()
}
fn search_torrents_csv(query: &str) -> Result<Vec<SearchResult>, String> {
    if query.trim().chars().count() < 3 {
        return Err("Torrents.csv: минимум 3 символа".into());
    }
    let encoded = encode(query.trim());
    // Keep the first successful page even if the VPN stalls on pagination.
    let first: ureq::Agent = crate::http_agent_config()
        .timeout_connect(Some(Duration::from_secs(5)))
        .timeout_global(Some(Duration::from_secs(12)))
        .build()
        .into();
    let more: ureq::Agent = crate::http_agent_config()
        .timeout_connect(Some(Duration::from_secs(3)))
        .timeout_global(Some(Duration::from_secs(3)))
        .build()
        .into();
    search_csv_pages(query, |cursor| {
        let (agent, url) = match cursor {
            None => (
                &first,
                format!("https://torrents-csv.com/service/search?size=100&q={encoded}"),
            ),
            Some(cursor) => (
                &more,
                format!("https://torrents-csv.com/service/search?q={encoded}&after={cursor}"),
            ),
        };
        let mut response = agent
            .get(url)
            .call()
            .map_err(|_| "Torrents.csv: сервис недоступен")?;
        response
            .body_mut()
            .with_config()
            .limit(4 * 1024 * 1024)
            .read_to_string()
            .map_err(|_| "Torrents.csv: не удалось прочитать ответ".into())
    })
}

fn search_csv_pages(
    query: &str,
    mut fetch: impl FnMut(Option<u64>) -> Result<String, String>,
) -> Result<Vec<SearchResult>, String> {
    let mut found = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut next = None;
    for _ in 0..4 {
        let page = fetch(next).and_then(|body| {
            let items = parse_torrents_csv(&body)?;
            let following = serde_json::from_str::<serde_json::Value>(&body)
                .ok()
                .and_then(|v| v.get("next").and_then(|n| n.as_u64()));
            Ok((items, following))
        });
        let (items, following) = match page {
            Ok(page) => page,
            Err(error) if found.is_empty() => return Err(error),
            Err(_) => break,
        };
        for item in relevant_results(items, query) {
            if seen.insert(item.hash.clone()) {
                found.push(item);
            }
        }
        if following.is_none() || following == next || found.len() >= 100 {
            break;
        }
        next = following;
    }
    Ok(found)
}

fn parse_torrents_csv(body: &str) -> Result<Vec<SearchResult>, String> {
    let value: serde_json::Value = serde_json::from_str(body)
        .map_err(|_| "Torrents.csv: ожидался JSON, возможно включена защита сайта")?;
    let torrents = value
        .get("torrents")
        .and_then(|v| v.as_array())
        .ok_or("Torrents.csv: неверный формат ответа")?;
    Ok(torrents
        .iter()
        .filter_map(|item| {
            let hash = item.get("infohash")?.as_str()?.to_ascii_lowercase();
            let title = item.get("name")?.as_str()?.trim();
            if hash.len() != 40 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) || title.is_empty()
            {
                return None;
            }
            Some(SearchResult {
                magnet: format!("magnet:?xt=urn:btih:{hash}&dn={}", encode(title)),
                hash,
                title: title.to_owned(),
                size: format!(
                    "{:.2} GiB",
                    item.get("size_bytes").and_then(|v| v.as_u64()).unwrap_or(0) as f64
                        / 1073741824.0
                ),
                seeders: item
                    .get("seeders")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0)
                    .min(i64::MAX as u64) as i64,
                source: "Torrents.csv".into(),
                tracker: String::new(),
            })
        })
        .take(100)
        .collect())
}
fn video_categories(xml: &str) -> Result<Vec<String>, String> {
    use quick_xml::{events::Event, Reader};
    let mut reader = Reader::from_str(xml);
    let mut categories = Vec::new();
    loop {
        match reader
            .read_event()
            .map_err(|_| "Torznab: некорректный t=caps")?
        {
            Event::Start(tag) | Event::Empty(tag)
                if matches!(tag.local_name().as_ref(), b"category" | b"subcat") =>
            {
                for attribute in tag.attributes().flatten() {
                    if attribute.key.as_ref() == b"id" {
                        let id = attribute
                            .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                            .map_err(|_| "Torznab: неверная категория")?;
                        if let Ok(number) = id.parse::<u32>() {
                            if ((2000..3000).contains(&number)
                                || (5000..6000).contains(&number)
                                || (8000..8100).contains(&number))
                                && !categories.iter().any(|saved| saved == id.as_ref())
                            {
                                categories.push(id.into_owned());
                            }
                        }
                    }
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    if categories.is_empty() {
        return Err("Torznab: индексер не сообщил категории видео".into());
    }
    Ok(categories)
}
// A single short-lived capability entry avoids fetching t=caps for every
// alias and subsequent query. Successful capabilities only, scoped to the
// exact configured endpoint and API key; never logged or persisted.
struct CachedTorznabCaps {
    endpoint: String,
    key: String,
    categories: String,
    at: Instant,
}
static TORZNAB_CAPS: Mutex<Option<CachedTorznabCaps>> = Mutex::new(None);

fn torznab_categories(agent: &ureq::Agent, endpoint: &str, key: &str) -> Result<String, String> {
    if let Ok(cache) = TORZNAB_CAPS.lock() {
        if let Some(cached) = cache.as_ref() {
            if cached.endpoint == endpoint
                && cached.key == key
                && cached.at.elapsed() < Duration::from_secs(300)
            {
                return Ok(cached.categories.clone());
            }
        }
    }
    let separator = if endpoint.contains('?') { '&' } else { '?' };
    let caps_url = format!("{endpoint}{separator}t=caps&apikey={}", encode(key));
    let mut response = agent
        .get(caps_url)
        .call()
        .map_err(|_| "Torznab: не удалось получить категории t=caps")?;
    if !response.status().is_success() {
        return Err("Torznab: перенаправление или ошибка t=caps".into());
    }
    let caps = response
        .body_mut()
        .with_config()
        .limit(1024 * 1024)
        .read_to_string()
        .map_err(|_| "Torznab: ошибка чтения t=caps")?;
    let categories = video_categories(&caps)?.join(",");
    if let Ok(mut cache) = TORZNAB_CAPS.lock() {
        *cache = Some(CachedTorznabCaps {
            endpoint: endpoint.to_owned(),
            key: key.to_owned(),
            categories: categories.clone(),
            at: Instant::now(),
        });
    }
    Ok(categories)
}

fn search_torznab_titles(
    host: &str,
    key: &str,
    titles: &[String],
) -> Result<Vec<SearchResult>, String> {
    crate::settings::validate_torznab(host, key)?;
    let host = host.trim();
    let key = key.trim();
    if host.is_empty() || titles.is_empty() {
        return Err("Torznab: укажите настройки и название".into());
    }
    let endpoint = crate::torznab_endpoint(host);
    let caps = torznab_categories(
        &crate::torznab_agent(&endpoint, Duration::from_secs(8)),
        &endpoint,
        key,
    )?;
    let agent = crate::torznab_agent(&endpoint, Duration::from_secs(15));
    // At most three independent searches. Preserve title order and retain
    // successes even if another alias times out on the tunnel.
    let replies = std::thread::scope(|scope| {
        let workers: Vec<_> = titles
            .iter()
            .take(3)
            .map(|query| {
                let agent = &agent;
                let endpoint = &endpoint;
                let caps = &caps;
                scope.spawn(move || search_torznab_query(agent, endpoint, key, caps, query))
            })
            .collect();
        workers
            .into_iter()
            .map(|worker| {
                worker
                    .join()
                    .unwrap_or_else(|_| Err("Torznab: ошибка фонового поиска".into()))
            })
            .collect::<Vec<_>>()
    });
    let mut found = Vec::new();
    let mut errors = Vec::new();
    let mut succeeded = false;
    for reply in replies {
        match reply {
            Ok(items) => {
                succeeded = true;
                found.extend(items);
            }
            Err(error) if !errors.contains(&error) => errors.push(error),
            Err(_) => {}
        }
    }
    if succeeded {
        Ok(found)
    } else {
        Err(errors.join("; "))
    }
}

fn search_torznab_query(
    agent: &ureq::Agent,
    endpoint: &str,
    key: &str,
    categories: &str,
    query: &str,
) -> Result<Vec<SearchResult>, String> {
    let separator = if endpoint.contains('?') { '&' } else { '?' };
    let mut response = agent
        .get(format!(
            "{endpoint}{separator}t=search&cat={categories}&limit=100&apikey={}&q={}",
            encode(key),
            encode(query)
        ))
        .call()
        .map_err(|_| "Jackett/Torznab: ошибка запроса (адрес и ключ скрыты)")?;
    if !response.status().is_success() {
        return Err("Torznab: перенаправление или ошибка поиска".into());
    }
    use std::io::Read;
    let mut body = String::new();
    response
        .body_mut()
        .as_reader()
        .take(4 * 1024 * 1024 + 1)
        .read_to_string(&mut body)
        .map_err(|_| "Jackett/Torznab: ошибка чтения")?;
    if body.len() > 4 * 1024 * 1024 {
        return Err("Jackett/Torznab: слишком большой ответ".into());
    }
    Ok(relevant_results(parse_torznab(&body)?, query))
}

fn parse_torznab(body: &str) -> Result<Vec<SearchResult>, String> {
    use quick_xml::{events::Event, Reader};
    let mut reader = Reader::from_str(body);
    reader.config_mut().trim_text(true);
    let mut found = Vec::new();
    let mut item: Option<SearchResult> = None;
    let mut rss = false;
    loop {
        match reader
            .read_event()
            .map_err(|_| "Некорректный XML Jackett/Torznab")?
        {
            Event::Start(tag) => {
                let name = tag.local_name();
                if name.as_ref() == b"rss" {
                    rss = true;
                }
                if name.as_ref() == b"item" {
                    item = Some(SearchResult {
                        title: String::new(),
                        magnet: String::new(),
                        hash: String::new(),
                        size: String::new(),
                        seeders: 0,
                        source: "Jackett/Torznab".into(),
                        tracker: String::new(),
                    });
                }
                if let Some(item) = item.as_mut() {
                    let field = name.as_ref();
                    if matches!(field, b"title" | b"link" | b"size") {
                        let raw = reader
                            .read_text(tag.name())
                            .map_err(|_| "Некорректный текст Torznab")?;
                        let raw = raw.decode().map_err(|_| "Некорректный текст Torznab")?;
                        let text = quick_xml::escape::unescape(raw.trim())
                            .map_err(|_| "Некорректный текст Torznab")?;
                        match field {
                            b"title" => item.title.push_str(&text),
                            b"link"
                                if text.starts_with("magnet:?")
                                    || text.starts_with("http://")
                                    || text.starts_with("https://") =>
                            {
                                item.magnet = text.into_owned();
                            }
                            b"size" => item.size = text.into_owned(),
                            _ => {}
                        }
                    }
                }
            }
            Event::Empty(tag) if item.is_some() => {
                let mut name = String::new();
                let mut value = String::new();
                let mut enclosure_size = None;
                for attribute in tag.attributes() {
                    let attribute = attribute.map_err(|_| "Некорректные атрибуты Torznab")?;
                    let text = attribute
                        .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                        .map_err(|_| "Некорректный XML Torznab")?
                        .into_owned();
                    match attribute.key.as_ref() {
                        b"name" => name = text,
                        b"value" | b"url" => value = text,
                        b"length" => enclosure_size = text.parse::<u64>().ok(),
                        _ => {}
                    }
                }
                let item = item.as_mut().unwrap();
                if item.size.is_empty() {
                    if let Some(bytes) = enclosure_size {
                        item.size = bytes.to_string();
                    }
                }
                match name.as_str() {
                    "magneturl" => item.magnet = value,
                    "infohash" => item.hash = value,
                    "seeders" => item.seeders = value.parse::<i64>().unwrap_or(0).max(0),
                    "size" => item.size = value,
                    _ if tag.local_name().as_ref() == b"enclosure"
                        && (value.starts_with("magnet:?")
                            || value.starts_with("http://")
                            || value.starts_with("https://")) =>
                    {
                        item.magnet = value
                    }
                    _ => {}
                }
            }
            Event::End(tag) => {
                if tag.local_name().as_ref() == b"item" {
                    if let Some(mut item) = item.take() {
                        if let Ok(bytes) = item.size.trim().parse::<u64>() {
                            item.size = if bytes >= 1073741824 {
                                format!("{:.2} GiB", bytes as f64 / 1073741824.0)
                            } else {
                                format!("{:.1} MiB", bytes as f64 / 1048576.0)
                            };
                        }
                        if let Some(hash) = magnet_info_hash(&item.magnet)
                            .or_else(|| crate::normalize_info_hash(&item.hash))
                        {
                            item.hash = hash.clone();
                            if item.magnet.is_empty() {
                                item.magnet = format!("magnet:?xt=urn:btih:{hash}");
                            }
                            if !found.iter().any(|saved: &SearchResult| saved.hash == hash) {
                                found.push(item);
                            }
                        } else if item.magnet.starts_with("http://")
                            || item.magnet.starts_with("https://")
                        {
                            use std::hash::{Hash, Hasher};
                            let mut id = std::collections::hash_map::DefaultHasher::new();
                            item.magnet.hash(&mut id);
                            item.hash = format!("torznab:{:016x}", id.finish());
                            if !found
                                .iter()
                                .any(|saved: &SearchResult| saved.hash == item.hash)
                            {
                                found.push(item);
                            }
                        }
                    }
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    if !rss {
        return Err("Jackett/Torznab вернул ответ без RSS".into());
    }
    Ok(found)
}

/// Live summary of bounded RAM buffers for the player/diagnostics UI.
pub fn ram_stats() -> serde_json::Value {
    crate::fx_stream::stats_json()
}

pub fn hls_stats() -> serde_json::Value {
    #[cfg(feature = "desktop")]
    {
        crate::web_stream::ram_stats()
    }
    // Headless engine builds have no HLS service.
    #[cfg(not(feature = "desktop"))]
    {
        serde_json::json!({})
    }
}

pub fn network_diagnostic(_hash: &str) -> String {
    let stats = ram_stats();
    let used = stats["used_bytes"].as_u64().unwrap_or(0);
    let limit = stats["limit_bytes"].as_u64().unwrap_or(0);
    format!(
        "fx-torrent: RAM-буфер {:.1} / {:.1} МиБ, сессий: {}",
        used as f64 / 1048576.0,
        limit as f64 / 1048576.0,
        stats["sessions"].as_u64().unwrap_or(0)
    )
}

/// Applies the user buffer limit (clamped to the agreed 1536 MiB cap).
pub fn set_buffer_limit_mib(mib: u32) -> u32 {
    let clamped = crate::settings::clamp_buffer_limit_mib(mib);
    crate::ram_budget::set_limit_bytes(clamped as usize * crate::ram_budget::MIB);
    clamped
}

/// Combined live buffer status for UI and diagnostics. All bytes are charged
/// to the single process-wide ledger, so `used_bytes` never exceeds the cap.
pub fn buffer_status() -> serde_json::Value {
    let fx = ram_stats();
    let hls = hls_stats();
    let sessions = fx["sessions"].as_u64().unwrap_or(0);
    let hls_segments = hls["segments"].as_u64().unwrap_or(0);
    let used = crate::ram_budget::used_bytes() as u64;
    let limit = crate::ram_budget::limit_bytes() as u64;
    let headroom = crate::ram_budget::headroom_bytes() as u64;
    let playing = sessions > 0;
    serde_json::json!({
        "used_bytes": used,
        "limit_bytes": limit,
        "headroom_bytes": headroom,
        "hard_limit_bytes": crate::ram_budget::HARD_LIMIT_BYTES as u64,
        "peak_bytes": crate::ram_budget::peak_bytes() as u64,
        "torrent_used_bytes": fx["torrent_pages_bytes"].as_u64().unwrap_or(0),
        "torrent_reserved_bytes": fx["torrent_reserved_bytes"].as_u64().unwrap_or(0),
        "arena_bytes": fx["arena_bytes"].as_u64().unwrap_or(0),
        "hls_used_bytes": hls["used_bytes"].as_u64().unwrap_or(0),
        "speed_bytes_per_sec": fx["speed_bytes_per_sec"].as_f64().unwrap_or(0.0),
        "evictions": fx["evictions"].as_u64().unwrap_or(0),
        "sessions": sessions,
        "hls_segments": hls_segments,
        "playback_status": if playing { "playing" } else { "idle" },
        "headroom_reserve_bytes": crate::ram_budget::effective_headroom_bytes() as u64,
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn torznab_downloads_use_a_direct_response() {
        assert_eq!(
            crate::torznab_agent("http://localhost:9117", Duration::from_secs(20))
                .config()
                .max_redirects(),
            0
        );
        assert!(crate::loopback_url("http://127.0.0.1:9117/api"));
        assert!(crate::loopback_url("http://[::1]:9117/api"));
        assert!(crate::loopback_url("http://localhost:9117/api"));
        assert!(!crate::loopback_url("https://localhost.example.com/api"));
        assert!(!crate::loopback_url("http://192.168.1.1:9117/api"));
        assert!(!crate::loopback_url("https://example.com/api"));
        assert!(
            crate::torznab_agent("http://localhost:9117", Duration::from_secs(8))
                .config()
                .proxy()
                .is_none()
        );
        let external = crate::torznab_agent("https://example.com/api", Duration::from_secs(8));
        let default: ureq::Agent = ureq::Agent::config_builder().build().into();
        assert_eq!(
            external.config().proxy().is_some(),
            default.config().proxy().is_some()
        );
        assert_eq!(
            crate::torznab_endpoint(
                "http://localhost:9117/api/v2.0/indexers/all/results/torznab?foo=bar"
            ),
            "http://localhost:9117/api/v2.0/indexers/all/results/torznab/api?foo=bar"
        );
        assert_eq!(
            crate::torznab_endpoint(
                "http://localhost:9117/api/v2.0/indexers/all/results/torznab/api"
            ),
            "http://localhost:9117/api/v2.0/indexers/all/results/torznab/api"
        );
    }

    #[test]
    fn csv_keeps_relevant_first_page_when_next_page_stalls() {
        let hash = "a".repeat(40);
        let first = serde_json::json!({"torrents":[{"infohash":hash,"name":"Synthetic QA video","size_bytes":10,"seeders":2}],"next":10}).to_string();
        let mut calls = Vec::new();
        let result = super::search_csv_pages("Synthetic QA", |cursor| {
            calls.push(cursor);
            if cursor.is_none() {
                Ok(first.clone())
            } else {
                Err("network timeout".into())
            }
        })
        .unwrap();
        assert_eq!(calls, [None, Some(10)]);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].hash, hash);
        assert!(
            super::search_csv_pages("Synthetic QA", |_| Err("network timeout".into())).is_err()
        );
    }

    #[test]
    fn torznab_caps_are_reused_and_alias_errors_keep_successes() {
        use std::{
            io::{BufRead, BufReader, Write},
            net::TcpListener,
        };
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("http://{}/api", listener.local_addr().unwrap());
        let requests = std::sync::Arc::new(Mutex::new(Vec::new()));
        let captured = requests.clone();
        let activity = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let peak = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let measured_peak = peak.clone();
        let deadline = Instant::now() + Duration::from_secs(8);
        let worker = std::thread::spawn(move || {
            let mut workers = Vec::new();
            while workers.len() < 4 && Instant::now() < deadline {
                let (mut stream, _) = match listener.accept() {
                    Ok(connection) => connection,
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                        continue;
                    }
                    Err(e) => panic!("{e}"),
                };
                let requests = captured.clone();
                let activity = activity.clone();
                let peak = peak.clone();
                workers.push(std::thread::spawn(move || {
                    // Accepted sockets may inherit the listener's nonblocking mode on Windows.
                    stream.set_nonblocking(false).unwrap();
                    stream.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
                    let mut reader = BufReader::new(&stream);
                    let mut request = String::new();
                    reader.read_line(&mut request).unwrap();
                    loop { let mut header=String::new(); if reader.read_line(&mut header).unwrap() == 0 || header == "\r\n" { break; } }
                    drop(reader);
                    requests.lock().unwrap().push(request.clone());
                    if request.contains("t=search") {
                        use std::sync::atomic::Ordering::SeqCst;
                        let active = activity.fetch_add(1, SeqCst) + 1;
                        peak.fetch_max(active, SeqCst);
                        std::thread::sleep(Duration::from_millis(150));
                        activity.fetch_sub(1, SeqCst);
                    }
                    let (status, body) = if request.contains("t=caps") {
                        ("200 OK", "<caps><categories><category id=\"2000\"/></categories></caps>".to_owned())
                    } else if request.contains("Synthetic%20Bad") {
                        ("503 Service Unavailable", " unavailable".to_owned())
                    } else {
                        ("200 OK", format!("<rss><channel><item><title>Synthetic QA video</title><link>magnet:?xt=urn:btih:{}</link></item></channel></rss>", "a".repeat(40)))
                    };
                    write!(stream, "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
                }));
            }
            for handle in workers {
                handle.join().unwrap();
            }
        });
        let first = super::search_torznab_titles(
            &url,
            "qa-key",
            &["Synthetic Bad".into(), "Synthetic QA".into()],
        )
        .unwrap();
        assert_eq!(first.len(), 1);
        assert_eq!(
            super::search_torznab_titles(&url, "qa-key", &["Synthetic QA".into()])
                .unwrap()
                .len(),
            1
        );
        worker.join().unwrap();
        assert_eq!(measured_peak.load(std::sync::atomic::Ordering::SeqCst), 2);
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 4);
        assert_eq!(requests.iter().filter(|r| r.contains("t=caps")).count(), 1);
        assert_eq!(
            requests.iter().filter(|r| r.contains("t=search")).count(),
            3
        );
    }

    #[test]
    fn search_aliases_skip_the_original_and_duplicate_titles() {
        assert_eq!(
            super::alternate_search_titles("  Rutor QA ", ["rutor qa", " Original title "]),
            ["Original title"],
        );
        assert_eq!(
            super::alternate_search_titles("Different", ["Title", "title"]),
            ["Title"],
        );
        assert!(super::alternate_search_titles("Original", ["", " "]).is_empty());
    }

    #[test]
    fn cached_alias_search_preserves_source_year_and_hash_filters() {
        use std::io::Write;
        let dir = tempfile::tempdir().unwrap();
        let index = dir.path().join("rqbit");
        std::fs::create_dir(&index).unwrap();
        let shared = "a".repeat(40);
        let wrong_year = "b".repeat(40);
        let other = "c".repeat(40);
        let rows = serde_json::json!([
            {"Title":"Alpha QA (2020)", "Hash":shared, "Seed":2},
            {"Title":"Alpha QA (2021)", "Hash":wrong_year, "Seed":999},
            {"Title":"Beta QA (2020)", "Hash":shared, "Seed":50},
            {"Title":"Beta QA (2020)", "Hash":other, "Seed":10}
        ]);
        let mut encoder = flate2::write::DeflateEncoder::new(Vec::new(), Default::default());
        encoder.write_all(rows.to_string().as_bytes()).unwrap();
        std::fs::write(index.join("rutor.ls"), encoder.finish().unwrap()).unwrap();
        let titles = ["Alpha QA".to_string(), "Beta QA".to_string()];
        let results = super::search_source_titles_at(dir.path(), "", "QA (2020)", &titles).unwrap();
        assert_eq!(
            results
                .iter()
                .map(|item| item.hash.as_str())
                .collect::<Vec<_>>(),
            [shared.as_str(), other.as_str()]
        );
        assert_eq!(results[0].title, "Alpha QA (2020)");
        assert_eq!(results[0].seeders, 2);
    }

    #[test]
    fn fx_timeout_names_the_failed_stage() {
        let elapsed = super::runtime().unwrap().block_on(async {
            tokio::time::timeout(std::time::Duration::ZERO, std::future::pending::<()>())
                .await
                .unwrap_err()
        });
        let message = super::fx_error(elapsed.into(), "получение метаданных");
        assert!(message.contains("получение метаданных"));
        assert!(message.contains("истекло время ожидания"));
        assert_eq!(
            super::fx_error(anyhow::anyhow!("invalid metadata"), "получение метаданных"),
            "fx-torrent: invalid metadata"
        );
    }

    #[cfg(feature = "desktop")]
    #[test]
    fn explicit_video_copy_keeps_incomplete_and_duplicate_outputs_off_the_destination() {
        let directory = tempfile::tempdir().unwrap();
        let destination = directory.path().join("video.mp4");
        for bad in [&b"short"[..], &b"too long"[..]] {
            let error = super::publish_video_copy(bad, 6, &destination).unwrap_err();
            assert_eq!(error.kind(), std::io::ErrorKind::InvalidData);
            assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 0);
        }
        super::publish_video_copy(&b"video!"[..], 6, &destination).unwrap();
        assert!(super::publish_video_copy(&b"other!"[..], 6, &destination).is_err());
        assert_eq!(std::fs::read(&destination).unwrap(), b"video!");
        assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 1);
    }

    use super::*;
    #[test]
    fn cached_card_import_is_once_and_forgetting_never_reimports_history() {
        let root = std::env::temp_dir().join(format!("pc-catalog-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let path = root.join("history.sqlite");
        let history = crate::history::HistoryStore::open(&path).unwrap();
        let hash = "a".repeat(40);
        history.set_title(&hash, "Cached title").unwrap();
        history.mark_played(&hash, 1, "Episode.mkv", None).unwrap();
        let db = catalog_at(&path).unwrap();
        assert_eq!(
            db.query_row("SELECT COUNT(*) FROM engine_library", [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            1
        );
        db.execute("DELETE FROM engine_library", []).unwrap();
        drop(db);
        let db = catalog_at(&path).unwrap();
        assert_eq!(
            db.query_row("SELECT COUNT(*) FROM engine_library", [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            0
        );
        assert!(history.get(&hash, 1).unwrap().is_some());
        drop(db);
        drop(history);
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(root).unwrap();
    }
    #[test]
    fn direct_torznab_preserves_magnets_and_rejects_login_pages() {
        let hash = "a".repeat(40);
        let xml = format!(
            r#"<rss xmlns:torznab="urn:test"><channel><item><title>Film &amp; Series</title><torznab:attr name="magneturl" value="magnet:?xt=urn:btih:{hash}&amp;tr=https%3A%2F%2Ftracker.test"/><torznab:attr name="seeders" value="12"/></item></channel></rss>"#
        );
        let result = parse_torznab(&xml).unwrap();
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].title, "Film & Series");
        assert_eq!(result[0].seeders, 12);
        assert!(result[0].magnet.contains("&tr="));
        assert!(parse_torznab("<html>Login</html>").is_err());
        assert_eq!(encode("Тачки &"), "%D0%A2%D0%B0%D1%87%D0%BA%D0%B8%20%26");
    }
    #[test]
    fn caps_keep_video_animation_and_unknown_but_exclude_games_audio() {
        let xml = r#"<caps><categories><category id="2000"><subcat id="2040"/></category><category id="5000"><subcat id="5070"/></category><category id="8010"/><category id="4000"/><category id="3000"/></categories></caps>"#;
        assert_eq!(
            video_categories(xml).unwrap(),
            ["2000", "2040", "5000", "5070", "8010"]
        );
        assert!(video_categories("<html>Login</html>").is_err());
    }

    #[test]
    fn relevance_rejects_substring_games_and_audio_and_deduplicates() {
        let rows = [
            "Cars (2006)",
            "My Summer Car",
            "Cars FitGirl Repack",
            "Cars soundtrack mp3",
            "Cars (2006)",
        ];
        let items = rows
            .iter()
            .map(|title| SearchResult {
                title: (*title).into(),
                hash: (*title).into(),
                magnet: String::new(),
                size: String::new(),
                seeders: 1,
                source: String::new(),
                tracker: String::new(),
            })
            .collect();
        let found = relevant_results(items, "Cars");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].title, "Cars (2006)");
    }
    #[test]
    fn torznab_preserves_escaped_title_and_download_query() {
        let xml = "<rss><channel><item><title>A &amp; B</title><link>https://index.invalid/download?a=1&amp;b=2</link></item></channel></rss>";
        let results = parse_torznab(xml).unwrap();
        assert_eq!(results[0].title, "A & B");
        assert_eq!(results[0].magnet, "https://index.invalid/download?a=1&b=2");
    }

    #[test]
    fn torznab_keeps_download_links_without_infohash() {
        let xml = r#"<rss><channel><item><title>Тачки (2006)</title><link>http://127.0.0.1:9117/dl/test</link><enclosure url="http://127.0.0.1:9117/dl/test" type="application/x-bittorrent"/></item></channel></rss>"#;
        let found = parse_torznab(xml).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].title, "Тачки (2006)");
        assert!(found[0].hash.starts_with("torznab:"));
        assert!(found[0].magnet.starts_with("http://"));
    }
    #[test]
    fn torznab_formats_byte_sizes_and_reads_enclosure_length() {
        let xml = r#"<rss><channel><item><title>Film</title><enclosure url="http://127.0.0.1/dl" length="2147483648"/></item><item><title>Other</title><size>104857600</size><link>http://127.0.0.1/other</link></item></channel></rss>"#;
        let found = parse_torznab(xml).unwrap();
        assert_eq!(found[0].size, "2.00 GiB");
        assert_eq!(found[1].size, "100.0 MiB");
    }
}
