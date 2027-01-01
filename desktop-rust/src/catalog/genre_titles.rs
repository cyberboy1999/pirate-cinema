//! Russian display labels for selected genre cards, independent of Cinemeta's
//! list while preserving original titles and IDs. Same P345/ru label source
//! and response parser as Popular; one request for at most 50 missing IDs.
use super::{agent, encode, json, parse_wikidata_records, valid_imdb, WIKIDATA};
use std::collections::{BTreeMap, HashSet};
use std::io::Read;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

const FILE: &str = "russian-titles-v1.json";
const MAX_IDS: usize = 50;
const MAX_ENTRIES: usize = 2048;
const MAX_BYTES: u64 = 1024 * 1024;
const POSITIVE_TTL: u64 = 7 * 24 * 60 * 60;
const NEGATIVE_TTL: u64 = 12 * 60 * 60;

pub type GenreTitles = BTreeMap<String, String>;

#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct Entry {
    checked_at: u64,
    title: Option<String>,
}
type Cache = BTreeMap<String, Entry>;

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs())
}

fn clean_title(title: &str) -> Option<String> {
    let title = title.trim();
    (!title.is_empty() && title.len() <= 256 && !title.chars().any(char::is_control))
        .then(|| title.to_owned())
}

fn read_cache(cache: Option<&Path>) -> Cache {
    let Some(path) = cache.map(|dir| dir.join(FILE)) else {
        return Cache::new();
    };
    let mut bytes = Vec::new();
    if std::fs::File::open(path)
        .and_then(|file| file.take(MAX_BYTES + 1).read_to_end(&mut bytes))
        .is_err()
        || bytes.len() as u64 > MAX_BYTES
    {
        return Cache::new();
    }
    let Ok(mut entries) = serde_json::from_slice::<Cache>(&bytes) else {
        return Cache::new();
    };
    entries.retain(|id, entry| {
        if !valid_imdb(id) {
            return false;
        }
        if let Some(title) = &entry.title {
            let Some(title) = clean_title(title) else {
                return false;
            };
            entry.title = Some(title);
        }
        true
    });
    trim_cache(&mut entries);
    entries
}

fn trim_cache(entries: &mut Cache) {
    if entries.len() <= MAX_ENTRIES {
        return;
    }
    let mut ages = entries
        .iter()
        .map(|(id, entry)| (entry.checked_at, id.clone()))
        .collect::<Vec<_>>();
    ages.sort();
    for (_, id) in ages.into_iter().take(entries.len() - MAX_ENTRIES) {
        entries.remove(&id);
    }
}

fn save_cache(cache: Option<&Path>, entries: &mut Cache) {
    let Some(path) = cache.map(|dir| dir.join(FILE)) else {
        return;
    };
    trim_cache(entries);
    if let Ok(bytes) = serde_json::to_vec(entries) {
        if bytes.len() as u64 <= MAX_BYTES {
            let _ = crate::atomic_file::write(&path, &bytes);
        }
    }
}

fn titles(entries: &Cache) -> GenreTitles {
    entries
        .iter()
        .filter_map(|(id, entry)| {
            entry
                .title
                .as_ref()
                .map(|title| (id.clone(), title.clone()))
        })
        .collect()
}

/// Cached labels are useful immediately, including when a refresh is offline.
pub fn cached_genre_russian_titles(cache: Option<&Path>) -> GenreTitles {
    titles(&read_cache(cache))
}

/// Called by the separate, single background localization worker, only after
/// the actual selected metadata list is available. The catalog is never
/// blocked on labels; failures preserve any cached Russian display names.
pub fn genre_russian_titles(ids: &[String], cache: Option<&Path>) -> GenreTitles {
    load_titles(ids, cache, now(), request_titles)
}

fn load_titles(
    ids: &[String],
    cache: Option<&Path>,
    timestamp: u64,
    fetch: impl FnOnce(&[&str]) -> Result<GenreTitles, String>,
) -> GenreTitles {
    let mut entries = read_cache(cache);
    let mut seen = HashSet::new();
    let wanted = ids
        .iter()
        .map(String::as_str)
        .filter(|id| valid_imdb(id) && seen.insert(*id))
        .take(MAX_IDS)
        .collect::<Vec<_>>();
    let missing = wanted
        .into_iter()
        .filter(|id| {
            !entries.get(*id).is_some_and(|entry| {
                let ttl = if entry.title.is_some() {
                    POSITIVE_TTL
                } else {
                    NEGATIVE_TTL
                };
                timestamp
                    .checked_sub(entry.checked_at)
                    .is_some_and(|age| age < ttl)
            })
        })
        .collect::<Vec<_>>();
    if !missing.is_empty() {
        if let Ok(labels) = fetch(&missing) {
            for id in missing {
                // Unexpected response IDs never enter the cache. Keep a last
                // known good label when a partial successful reply omits it.
                let title = labels
                    .get(id)
                    .and_then(|label| clean_title(label))
                    .or_else(|| entries.get(id).and_then(|entry| entry.title.clone()));
                entries.insert(
                    id.to_owned(),
                    Entry {
                        checked_at: timestamp,
                        title,
                    },
                );
            }
            save_cache(cache, &mut entries);
        }
    }
    titles(&entries)
}

fn request_titles(ids: &[&str]) -> Result<GenreTitles, String> {
    let values = ids
        .iter()
        .map(|id| format!("\"{id}\""))
        .collect::<Vec<_>>()
        .join(" ");
    let query = format!("SELECT ?id ?label WHERE {{ VALUES ?id {{ {values} }} ?item <http://www.wikidata.org/prop/direct/P345> ?id; <http://www.w3.org/2000/01/rdf-schema#label> ?label. FILTER(LANG(?label)=\"ru\") }}");
    let payload = if let Some(port) = super::genres::hosted_fixture_port()? {
        let client: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(std::time::Duration::from_secs(5)))
            .proxy(None)
            .max_redirects(0)
            .build()
            .into();
        json(
            &client,
            &format!(
                "http://127.0.0.1:{port}/genre-russian-titles?query={}",
                encode(&query)
            ),
        )?
    } else {
        json(
            &agent(),
            &format!("{WIKIDATA}?format=json&query={}", encode(&query)),
        )?
    };
    if !payload
        .pointer("/results/bindings")
        .is_some_and(serde_json::Value::is_array)
    {
        return Err("Invalid Wikidata label response".into());
    }
    Ok(parse_wikidata_records(&payload)
        .into_iter()
        .filter_map(|(id, record)| {
            (ids.contains(&id.as_str()))
                .then(|| clean_title(&record.0).map(|name| (id, name)))
                .flatten()
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_batch_positive_negative_and_requested_ids_only() {
        let root = tempfile::tempdir().unwrap();
        let cache = Some(root.path());
        let ids = (0..60)
            .map(|id| format!("tt{id}"))
            .chain(["tt1".into(), "invalid".into()])
            .collect::<Vec<_>>();
        let first = load_titles(&ids, cache, 100, |requested| {
            assert_eq!(requested.len(), 50);
            assert_eq!(requested[0], "tt0");
            assert_eq!(requested[49], "tt49");
            Ok(BTreeMap::from([
                ("tt1".into(), "РУССКИЙ".into()),
                ("tt2".into(), "bad\nname".into()),
                ("tt999".into(), "not requested".into()),
            ]))
        });
        assert_eq!(first, BTreeMap::from([("tt1".into(), "РУССКИЙ".into())]));
        assert_eq!(cached_genre_russian_titles(cache), first);
        assert_eq!(
            load_titles(&["tt1".into(), "tt2".into()], cache, 101, |_| panic!(
                "fresh positive and negative must skip lookup"
            )),
            first
        );
        let next = load_titles(&["tt1".into(), "tt51".into()], cache, 102, |requested| {
            assert_eq!(requested, ["tt51"]);
            Ok(BTreeMap::from([("tt51".into(), "Другой жанр".into())]))
        });
        assert_eq!(next.len(), 2);
    }

    #[test]
    fn expired_negative_retry_and_stale_positive_survive_provider_failure() {
        let root = tempfile::tempdir().unwrap();
        let cache = Some(root.path());
        let ids = ["tt1".into(), "tt2".into()];
        let first = load_titles(&ids, cache, 100, |_| {
            Ok(BTreeMap::from([("tt1".into(), "Имя".into())]))
        });
        let next = load_titles(&ids, cache, 100 + NEGATIVE_TTL, |requested| {
            assert_eq!(requested, ["tt2"]);
            Err("offline".into())
        });
        assert_eq!(next, first);
        let recovered = load_titles(&ids, cache, 100 + POSITIVE_TTL, |requested| {
            assert_eq!(requested, ["tt1", "tt2"]);
            Ok(BTreeMap::from([("tt2".into(), "Новое имя".into())]))
        });
        assert_eq!(recovered.get("tt1").unwrap(), "Имя");
        assert_eq!(recovered.get("tt2").unwrap(), "Новое имя");
    }

    #[test]
    fn corrupt_cache_and_untrusted_labels_are_rejected() {
        let root = tempfile::tempdir().unwrap();
        let cache = Some(root.path());
        std::fs::write(root.path().join(FILE), b"broken").unwrap();
        assert!(cached_genre_russian_titles(cache).is_empty());
        std::fs::write(
            root.path().join(FILE),
            serde_json::json!({
                "invalid":{"checked_at":1,"title":"bad"},
                "tt1":{"checked_at":1,"title":" "},
                "tt2":{"checked_at":1,"title":"valid"}
            })
            .to_string(),
        )
        .unwrap();
        assert_eq!(
            cached_genre_russian_titles(cache),
            BTreeMap::from([("tt2".into(), "valid".into())])
        );
    }
}
