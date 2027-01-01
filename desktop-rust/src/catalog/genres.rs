//! Public Cinemeta genre shelves, requested only after explicit user selection.
use super::{agent, encode, json, parse_catalog_item, valid_imdb, Movie, CINEMETA};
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
    load_genre_catalog(kind, genre, cache, force, now, |url| json(&agent(), url))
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
    match fetch(&url).and_then(|value| parse_genre_catalog(kind, &value)) {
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
