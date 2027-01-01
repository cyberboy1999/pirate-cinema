//! Public Cinemeta genre shelves, loaded on Home and refreshed on selection.
use super::{agent, encode, json_response, parse_catalog_item, valid_imdb, Movie, CINEMETA};
use serde_json::Value;
use std::collections::HashSet;
use std::io::Read;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_ITEMS: usize = 50;
const MAX_CACHE_BYTES: u64 = 512 * 1024;
const CACHE_TTL_SECONDS: u64 = 60 * 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CatalogKind {
    Movie,
    Series,
}

impl CatalogKind {
    fn slug(self) -> &'static str {
        match self {
            Self::Movie => "movie",
            Self::Series => "series",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GenreOption {
    pub name: &'static str,
    pub russian: &'static str,
}

// Verified against the official Cinemeta manifest v3.0.14 on 2027-01-01.
// A fixed allowlist avoids a manifest request on every Home mount and is also
// the only source of cache filenames. Series has three extra official genres.
const COMMON: &[(&str, &str)] = &[
    ("Action", "Боевики"),
    ("Comedy", "Комедии"),
    ("Drama", "Драмы"),
    ("Sci-Fi", "Фантастика"),
    ("Thriller", "Триллеры"),
    ("Crime", "Криминал"),
    ("Adventure", "Приключения"),
    ("Fantasy", "Фэнтези"),
    ("Horror", "Ужасы"),
    ("Mystery", "Детективы"),
    ("Romance", "Мелодрамы"),
    ("Animation", "Анимация"),
    ("Family", "Семейные"),
    ("Documentary", "Документальные"),
    ("Biography", "Биографии"),
    ("History", "Исторические"),
    ("War", "Военные"),
    ("Sport", "Спорт"),
    ("Western", "Вестерны"),
];
const SERIES_ONLY: &[(&str, &str)] = &[
    ("Reality-TV", "Реалити-шоу"),
    ("Talk-Show", "Ток-шоу"),
    ("Game-Show", "Игровые шоу"),
];

pub fn genre_options(kind: CatalogKind) -> Vec<GenreOption> {
    COMMON
        .iter()
        .chain(if kind == CatalogKind::Series {
            SERIES_ONLY.iter()
        } else {
            [].iter()
        })
        .map(|&(name, russian)| GenreOption { name, russian })
        .collect()
}

fn genre_url(kind: CatalogKind, genre: &str) -> Result<String, String> {
    if !genre_options(kind)
        .iter()
        .any(|option| option.name == genre)
    {
        return Err("Неизвестный жанр Cinemeta для этого типа".into());
    }
    Ok(format!(
        "{CINEMETA}/catalog/{}/top/genre={}.json",
        kind.slug(),
        encode(genre)
    ))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GenreSource {
    Live,
    Cached,
    Stale,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GenreCatalog {
    pub items: Vec<Movie>,
    pub source: GenreSource,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct CacheEntry {
    fetched_at: u64,
    items: Vec<Movie>,
}

fn unique_items(items: impl Iterator<Item = Movie>) -> Vec<Movie> {
    let mut ids = HashSet::new();
    items
        .filter(|item| {
            valid_imdb(&item.id) && !item.title.trim().is_empty() && ids.insert(item.id.clone())
        })
        .map(|mut item| {
            // Catalog artwork is passive HTTPS metadata only; never load local
            // paths or a custom scheme supplied by a malformed catalog/cache.
            item.poster_url = item.poster_url.filter(|url| url.starts_with("https://"));
            item
        })
        .take(MAX_ITEMS)
        .collect()
}

fn parse_genre_catalog(kind: CatalogKind, payload: &Value) -> Result<Vec<Movie>, String> {
    let entries = payload
        .get("metas")
        .and_then(Value::as_array)
        .ok_or("Некорректный каталог Cinemeta")?;
    let items = unique_items(
        entries
            .iter()
            .filter(|item| {
                item.get("type")
                    .is_none_or(|value| value.as_str() == Some(kind.slug()))
            })
            .filter_map(parse_catalog_item),
    );
    if items.is_empty() {
        return Err("Cinemeta вернула пустую подборку".into());
    }
    Ok(items)
}

fn read_cache(path: &Path) -> Option<CacheEntry> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(MAX_CACHE_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > MAX_CACHE_BYTES {
        return None;
    }
    let mut cached: CacheEntry = serde_json::from_slice(&bytes).ok()?;
    cached.items = unique_items(cached.items.into_iter());
    (!cached.items.is_empty()).then_some(cached)
}

/// The selected genre has a bounded, atomic, per-kind cache. A forced refresh
/// bypasses the TTL but preserves usable stale data when the provider fails.
/// No extra enrichment requests or media/stream lookups are performed.
pub fn genre_catalog(
    kind: CatalogKind,
    genre: &str,
    cache: Option<&Path>,
    force: bool,
) -> Result<GenreCatalog, String> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs());
    load_genre_catalog(kind, genre, cache, force, now, fetch_home_catalog)
}

/// Popular movies and series on Home use the same metadata-only bounded
/// cache/timeout as genre shelves. The older rich popular() API is unchanged.
pub fn popular_shelf_catalog(
    kind: CatalogKind,
    cache: Option<&Path>,
    force: bool,
) -> Result<GenreCatalog, String> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs());
    load_popular_shelf(kind, cache, force, now, fetch_home_catalog)
}

fn popular_path(kind: CatalogKind, cache: Option<&Path>) -> Option<std::path::PathBuf> {
    cache.map(|dir| dir.join(format!("popular-{}.json", kind.slug())))
}

fn load_popular_shelf(
    kind: CatalogKind,
    cache: Option<&Path>,
    force: bool,
    now: u64,
    fetch: impl FnOnce(&str) -> Result<Value, String>,
) -> Result<GenreCatalog, String> {
    let url = format!("{CINEMETA}/catalog/{}/top.json", kind.slug());
    load_home_catalog(kind, &url, popular_path(kind, cache), force, now, fetch)
}

fn fetch_home_catalog(url: &str) -> Result<Value, String> {
    // Only the explicit hosted package GUI test can substitute a loopback
    // metadata fixture. No arbitrary host, path, redirect or proxy is permitted.
    if let Some(port) = hosted_fixture_port()? {
        let client: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(std::time::Duration::from_secs(5)))
            .proxy(None)
            .max_redirects(0)
            .build()
            .into();
        let route = url.strip_prefix(CINEMETA).ok_or("Invalid catalog route")?;
        safe_genre_json(&client, &format!("http://127.0.0.1:{port}{route}"))
    } else {
        safe_genre_json(&agent(), url)
    }
}

fn safe_genre_json(client: &ureq::Agent, url: &str) -> Result<Value, String> {
    // Diagnostic output deliberately contains no proxy credentials, client
    // addresses, URLs, response body, or raw transport error.
    let response = client
        .get(url)
        .header("accept", "application/json")
        .header("user-agent", "PirateCinema-Rust/0.1.6 (local desktop app)")
        .call()
        .map_err(|error| match error {
            ureq::Error::StatusCode(code) => format!("Cinemeta HTTP {code}"),
            ureq::Error::Timeout(stage) => format!("Cinemeta timeout ({stage:?})"),
            ureq::Error::HostNotFound => "Cinemeta DNS error".into(),
            ureq::Error::Rustls(_) | ureq::Error::Tls(_) => "Cinemeta TLS error".into(),
            ureq::Error::RedirectFailed | ureq::Error::TooManyRedirects => {
                "Cinemeta redirect error".into()
            }
            ureq::Error::InvalidProxyUrl | ureq::Error::ConnectProxyFailed(_) => {
                "Cinemeta proxy error".into()
            }
            ureq::Error::Io(error) => format!("Cinemeta I/O error ({:?})", error.kind()),
            ureq::Error::ConnectionFailed => "Cinemeta connection failed".into(),
            ureq::Error::Protocol(_) => "Cinemeta HTTP protocol error".into(),
            _ => "Cinemeta transport error".into(),
        })?;
    json_response(response).map_err(|_| "Cinemeta invalid JSON or response body".into())
}

pub(super) fn hosted_fixture_port() -> Result<Option<u16>, String> {
    if std::env::var("GITHUB_ACTIONS").as_deref() != Ok("true")
        || std::env::var("RUNNER_ENVIRONMENT").as_deref() != Ok("github-hosted")
        || std::env::var("PIRATE_CINEMA_SMOKE_GENRES").as_deref() != Ok("1")
        || std::env::var_os("PIRATE_CINEMA_DATA_DIR").is_none()
    {
        return Ok(None);
    }
    std::env::var("PIRATE_CINEMA_SMOKE_GENRES_PORT")
        .ok()
        .and_then(|value| value.parse::<u16>().ok())
        .filter(|port| *port > 0)
        .map(Some)
        .ok_or_else(|| "Missing hosted genre fixture port".into())
}

/// Cached metadata may be painted independently while an expired entry is
/// revalidated in a background worker; a fresh entry avoids network entirely.
pub fn cached_genre_catalog(
    kind: CatalogKind,
    genre: &str,
    cache: Option<&Path>,
) -> Option<GenreCatalog> {
    genre_url(kind, genre).ok()?;
    let path = cache?.join(format!("{}-{}.json", kind.slug(), genre));
    cached_home_catalog(&path)
}

pub fn cached_popular_shelf_catalog(
    kind: CatalogKind,
    cache: Option<&Path>,
) -> Option<GenreCatalog> {
    cached_home_catalog(&popular_path(kind, cache)?)
}

fn cached_home_catalog(path: &Path) -> Option<GenreCatalog> {
    let entry = read_cache(path)?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
    let source = if now
        .checked_sub(entry.fetched_at)
        .is_some_and(|age| age < CACHE_TTL_SECONDS)
    {
        GenreSource::Cached
    } else {
        GenreSource::Stale
    };
    Some(GenreCatalog {
        items: entry.items,
        source,
    })
}

fn load_genre_catalog(
    kind: CatalogKind,
    genre: &str,
    cache: Option<&Path>,
    force: bool,
    now: u64,
    fetch: impl FnOnce(&str) -> Result<Value, String>,
) -> Result<GenreCatalog, String> {
    let url = genre_url(kind, genre)?;
    let path = cache.map(|dir| dir.join(format!("{}-{}.json", kind.slug(), genre)));
    load_home_catalog(kind, &url, path, force, now, fetch)
}

fn load_home_catalog(
    kind: CatalogKind,
    url: &str,
    path: Option<std::path::PathBuf>,
    force: bool,
    now: u64,
    fetch: impl FnOnce(&str) -> Result<Value, String>,
) -> Result<GenreCatalog, String> {
    let cached = path.as_deref().and_then(read_cache);
    if !force {
        if let Some(entry) = cached.as_ref().filter(|entry| {
            now.checked_sub(entry.fetched_at)
                .is_some_and(|age| age < CACHE_TTL_SECONDS)
        }) {
            return Ok(GenreCatalog {
                items: entry.items.clone(),
                source: GenreSource::Cached,
            });
        }
    }
    match fetch(url).and_then(|value| parse_genre_catalog(kind, &value)) {
        Ok(items) => {
            if let Some(path) = path {
                let entry = CacheEntry {
                    fetched_at: now,
                    items: items.clone(),
                };
                if let Ok(bytes) = serde_json::to_vec(&entry) {
                    if bytes.len() as u64 <= MAX_CACHE_BYTES {
                        // A read-only disk must not hide a successful live catalog.
                        let _ = crate::atomic_file::write(&path, &bytes);
                    }
                }
            }
            Ok(GenreCatalog {
                items,
                source: GenreSource::Live,
            })
        }
        Err(error) => cached
            .map(|entry| GenreCatalog {
                items: entry.items,
                source: GenreSource::Stale,
            })
            .ok_or(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn fixture(kind: &str, first: &str) -> Value {
        json!({"metas":[
            {"type":kind,"id":first,"name":"Original","genres":["Sci-Fi"],"poster":"https://example.test/a.jpg"},
            {"type":kind,"id":first,"name":"Duplicate"},
            {"type":"channel","id":"tt999","name":"Wrong kind"},
            {"type":kind,"id":"invalid","name":"Unsafe identity"},
            {"type":kind,"id":"tt123","name":"Another","poster":"file:///private.txt"}
        ]})
    }

    #[test]
    fn preview_reads_stale_and_fresh_without_network_or_kind_mix() {
        let temp = tempfile::tempdir().unwrap();
        let cache = Some(temp.path());
        let stale = load_genre_catalog(CatalogKind::Movie, "Action", cache, false, 1, |_| {
            Ok(fixture("movie", "tt007"))
        })
        .unwrap();
        let preview = cached_genre_catalog(CatalogKind::Movie, "Action", cache).unwrap();
        assert_eq!(preview.source, GenreSource::Stale);
        assert_eq!(preview.items, stale.items);
        assert!(cached_genre_catalog(CatalogKind::Series, "Action", cache).is_none());
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        load_genre_catalog(CatalogKind::Series, "Drama", cache, false, now, |_| {
            Ok(fixture("series", "tt008"))
        })
        .unwrap();
        assert_eq!(
            cached_genre_catalog(CatalogKind::Series, "Drama", cache)
                .unwrap()
                .source,
            GenreSource::Cached
        );
        assert_eq!(
            load_genre_catalog(CatalogKind::Series, "Drama", cache, false, now, |_| panic!(
                "fresh cache should not fetch"
            ))
            .unwrap()
            .source,
            GenreSource::Cached
        );
    }

    #[test]
    fn popular_shelves_preserve_metadata_and_isolate_cache_from_genres() {
        let temp = tempfile::tempdir().unwrap();
        let cache = Some(temp.path());
        let movie = load_popular_shelf(CatalogKind::Movie, cache, false, 1, |url| {
            assert_eq!(url, "https://v3-cinemeta.strem.io/catalog/movie/top.json");
            Ok(json!({"metas":[{"id":"tt123", "name":"Original film", "type":"movie",
                "releaseInfo":"2025", "description":"Useful description", "poster":"https://example.test/a.jpg",
                "imdbRating":"8.5"}]}))
        }).unwrap();
        assert_eq!(movie.items[0].original_title, "Original film");
        assert_eq!(
            movie.items[0].overview.as_deref(),
            Some("Useful description")
        );
        assert_eq!(movie.items[0].rating, Some(8.5));
        assert_eq!(movie.items[0].year, Some(2025));
        assert_eq!(
            cached_popular_shelf_catalog(CatalogKind::Movie, cache)
                .unwrap()
                .items,
            movie.items
        );
        assert!(cached_popular_shelf_catalog(CatalogKind::Series, cache).is_none());
        assert!(cached_genre_catalog(CatalogKind::Movie, "Action", cache).is_none());
        let series = load_popular_shelf(CatalogKind::Series, cache, false, 2, |url| {
            assert_eq!(url, "https://v3-cinemeta.strem.io/catalog/series/top.json");
            Ok(fixture("series", "tt456"))
        })
        .unwrap();
        assert_ne!(series.items, movie.items);
        assert_eq!(
            load_popular_shelf(CatalogKind::Movie, cache, false, 2, |_| panic!(
                "fresh popular must not refetch"
            ))
            .unwrap()
            .source,
            GenreSource::Cached
        );
        let offline =
            load_popular_shelf(
                CatalogKind::Movie,
                cache,
                true,
                3,
                |_| Err("offline".into()),
            )
            .unwrap();
        assert_eq!(offline.source, GenreSource::Stale);
        assert_eq!(offline.items, movie.items);
    }

    #[test]
    fn manifest_options_and_encoding_are_kind_scoped() {
        assert_eq!(genre_options(CatalogKind::Movie).len(), 19);
        assert_eq!(genre_options(CatalogKind::Series).len(), 22);
        assert_eq!(
            genre_url(CatalogKind::Movie, "Sci-Fi").unwrap(),
            "https://v3-cinemeta.strem.io/catalog/movie/top/genre=Sci-Fi.json"
        );
        assert_eq!(
            genre_url(CatalogKind::Series, "Reality-TV").unwrap(),
            "https://v3-cinemeta.strem.io/catalog/series/top/genre=Reality-TV.json"
        );
        assert!(genre_url(CatalogKind::Movie, "Reality-TV").is_err());
        assert!(genre_url(CatalogKind::Series, "../unsafe&skip=100").is_err());
    }

    #[test]
    fn genre_parser_preserves_order_filters_and_bounds() {
        let items = parse_genre_catalog(CatalogKind::Movie, &fixture("movie", "tt007")).unwrap();
        assert_eq!(
            items
                .iter()
                .map(|item| item.id.as_str())
                .collect::<Vec<_>>(),
            ["tt007", "tt123"]
        );
        assert_eq!(items[0].title, "Original");
        assert!(items[1].poster_url.is_none());
        let many: Vec<_> = (0..100)
            .map(|id| json!({"id":format!("tt{id}"),"name":"Film","type":"movie"}))
            .collect();
        let items = parse_genre_catalog(CatalogKind::Movie, &json!({"metas":many})).unwrap();
        assert_eq!(items.len(), MAX_ITEMS);
        assert!(parse_genre_catalog(CatalogKind::Series, &json!({"metas":[]})).is_err());
        assert!(parse_genre_catalog(CatalogKind::Movie, &json!({"error":"network"})).is_err());
    }

    #[test]
    fn fresh_cache_isolated_by_kind_and_genre_with_stale_fallback() {
        let temp = tempfile::tempdir().unwrap();
        let cache = Some(temp.path());
        let first = load_genre_catalog(CatalogKind::Movie, "Sci-Fi", cache, false, 100, |url| {
            assert!(url.contains("/movie/top/genre=Sci-Fi"));
            Ok(fixture("movie", "tt007"))
        })
        .unwrap();
        assert_eq!(first.source, GenreSource::Live);
        let cached = load_genre_catalog(CatalogKind::Movie, "Sci-Fi", cache, false, 101, |_| {
            panic!("fresh cache must not fetch")
        })
        .unwrap();
        assert_eq!(cached.source, GenreSource::Cached);
        assert_eq!(cached.items, first.items);
        for (kind, genre) in [
            (CatalogKind::Movie, "Drama"),
            (CatalogKind::Series, "Sci-Fi"),
        ] {
            assert!(
                load_genre_catalog(kind, genre, cache, false, 101, |_| Err("offline".into()))
                    .is_err()
            );
        }
        let stale = load_genre_catalog(
            CatalogKind::Movie,
            "Sci-Fi",
            cache,
            false,
            100 + CACHE_TTL_SECONDS,
            |_| Err("timeout".into()),
        )
        .unwrap();
        assert_eq!(stale.source, GenreSource::Stale);
        assert_eq!(stale.items, first.items);
        let refreshed = load_genre_catalog(CatalogKind::Movie, "Sci-Fi", cache, true, 102, |_| {
            Ok(fixture("movie", "tt008"))
        })
        .unwrap();
        assert_eq!(refreshed.items[0].id, "tt008");
        assert_eq!(
            load_genre_catalog(CatalogKind::Movie, "Sci-Fi", cache, false, 103, |_| panic!(
                "must reuse refreshed cache"
            ))
            .unwrap()
            .items,
            refreshed.items
        );
    }

    #[test]
    fn invalid_cache_and_missing_provider_do_not_make_fake_shelf() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("movie-Drama.json");
        std::fs::write(&file, b"{").unwrap();
        assert!(load_genre_catalog(
            CatalogKind::Movie,
            "Drama",
            Some(temp.path()),
            false,
            1,
            |_| Err("offline".into())
        )
        .is_err());
        std::fs::write(&file, vec![b' '; MAX_CACHE_BYTES as usize + 1]).unwrap();
        assert!(read_cache(&file).is_none());
        assert!(load_genre_catalog(
            CatalogKind::Movie,
            "../unsafe",
            Some(temp.path()),
            false,
            1,
            |_| panic!("unknown genre must not fetch")
        )
        .is_err());
    }
}
