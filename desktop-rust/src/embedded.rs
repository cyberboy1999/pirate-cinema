//! Local torrent search index. The torrent engine itself lives in `fx_stream`.
use crate::{magnet_info_hash, normalize_info_hash, SearchResult};
use serde::de::{SeqAccess, Visitor};
use serde::{Deserialize, Deserializer};
use std::{io::Read, path::Path, time::Duration};

const INDEX_URL: &str = "https://releases.yourok.ru/torr/rutor.ls";
const MAX_INDEX: u64 = 80 * 1024 * 1024;

// A cold cache download is shared across in-process searches. The lock is
// never taken on the warm path and no partial download is ever published.
static INDEX_DOWNLOAD: std::sync::Mutex<()> = std::sync::Mutex::new(());
static NEXT_PART: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Fetches the public index, never uploads the query, library, or history.
pub fn search(profile: &Path, query: &str) -> Result<Vec<SearchResult>, String> {
    search_with_index(profile, query, |output| {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_connect(Some(Duration::from_secs(8)))
            .timeout_global(Some(Duration::from_secs(180)))
            .build()
            .into();
        let mut response = agent
            .get(INDEX_URL)
            .call()
            .map_err(|e| format!("Индекс поиска: {e}"))?;
        if !response.status().is_success() {
            return Err("Индекс поиска: сервер не вернул файл".into());
        }
        std::io::copy(
            &mut response.body_mut().as_reader().take(MAX_INDEX + 1),
            output,
        )
        .map_err(|e| e.to_string())
    })
}

fn search_with_index(
    profile: &Path,
    query: &str,
    fetch: impl FnOnce(&mut std::fs::File) -> Result<u64, String>,
) -> Result<Vec<SearchResult>, String> {
    let words = query_tokens(query)?;
    let root = profile.join("rqbit");
    std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
    let path = root.join("rutor.ls");
    if !path.exists() {
        let _guard = INDEX_DOWNLOAD
            .lock()
            .map_err(|_| "Индекс поиска: ошибка блокировки")?;
        if !path.exists() {
            // Different processes also use different temporary files.
            let temporary = root.join(format!(
                "rutor.ls.{}-{}.part",
                std::process::id(),
                NEXT_PART.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            ));
            let mut output = std::fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(&temporary)
                .map_err(|e| e.to_string())?;
            let result = (|| {
                let length = fetch(&mut output)?;
                if length > MAX_INDEX {
                    return Err("Индекс превышает допустимый размер".into());
                }
                output.sync_all().map_err(|e| e.to_string())?;
                drop(output);
                let result = search_index(
                    std::fs::File::open(&temporary).map_err(|e| e.to_string())?,
                    &words,
                )?;
                crate::atomic_file::replace(&temporary, &path)?;
                Ok(result)
            })();
            if result.is_err() {
                let _ = std::fs::remove_file(&temporary);
            }
            return result;
        }
    }
    cached_index_many(&path, &[words.as_slice()]).map(|mut groups| groups.pop().unwrap_or_default())
}

fn query_tokens(query: &str) -> Result<Vec<String>, String> {
    let words = tokens(query);
    if query.trim().chars().count() < 2
        || query.chars().count() > 200
        || words.is_empty()
        || words.iter().map(String::len).sum::<usize>() < 2
    {
        return Err("Введите название (2–200 символов)".into());
    }
    Ok(words)
}

/// Batch only a cached index; let the caller use the existing serial path on failure.
pub fn search_cached_aliases(profile: &Path, titles: &[String]) -> Option<Vec<SearchResult>> {
    let words: Vec<_> = titles
        .iter()
        .take(3)
        .filter_map(|query| query_tokens(query).ok())
        .collect();
    if words.len() < 2 {
        return None;
    }
    let path = profile.join("rqbit").join("rutor.ls");
    let sets: Vec<_> = words.iter().map(Vec::as_slice).collect();
    Some(
        cached_index_many(&path, &sets)
            .ok()?
            .into_iter()
            .flatten()
            .collect(),
    )
}

// Bounded, process-local cache of successful searches. Invalidate when the
// index changes and never persist query text or duplicate the whole index.
struct CachedSearch {
    path: std::path::PathBuf,
    modified: std::time::SystemTime,
    size: u64,
    words: Vec<Vec<String>>,
    matches: Vec<Vec<SearchResult>>,
}
static SEARCH_CACHE: std::sync::Mutex<std::collections::VecDeque<CachedSearch>> =
    std::sync::Mutex::new(std::collections::VecDeque::new());

fn cached_index_many(
    path: &Path,
    word_sets: &[&[String]],
) -> Result<Vec<Vec<SearchResult>>, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let signature = file
        .metadata()
        .ok()
        .and_then(|meta| Some((meta.modified().ok()?, meta.len())));
    if let Some((modified, size)) = signature {
        if let Ok(mut cache) = SEARCH_CACHE.lock() {
            if let Some(index) = cache.iter().position(|entry| {
                entry.path == path
                    && entry.modified == modified
                    && entry.size == size
                    && entry
                        .words
                        .iter()
                        .map(Vec::as_slice)
                        .eq(word_sets.iter().copied())
            }) {
                let entry = cache.remove(index).unwrap();
                let result = entry.matches.clone();
                cache.push_front(entry);
                return Ok(result);
            }
        }
    }
    let matches = search_index_many(file, word_sets)?;
    // Reject oversized records from the cache rather than retaining unbounded memory.
    let bytes = matches
        .iter()
        .flatten()
        .map(|item| {
            item.title.len()
                + item.magnet.len()
                + item.hash.len()
                + item.size.len()
                + item.source.len()
                + item.tracker.len()
        })
        .sum::<usize>();
    if bytes <= 128 * 1024 {
        if let (Some((modified, size)), Ok(mut cache)) = (signature, SEARCH_CACHE.lock()) {
            cache.retain(|entry| {
                entry.path != path || (entry.modified == modified && entry.size == size)
            });
            // Another worker may have completed the same scan in the meantime.
            if !cache.iter().any(|entry| {
                entry.path == path
                    && entry
                        .words
                        .iter()
                        .map(Vec::as_slice)
                        .eq(word_sets.iter().copied())
            }) {
                cache.push_front(CachedSearch {
                    path: path.to_owned(),
                    modified,
                    size,
                    words: word_sets.iter().map(|words| words.to_vec()).collect(),
                    matches: matches.clone(),
                });
                cache.truncate(16);
            }
        }
    }
    Ok(matches)
}

fn tokens(value: &str) -> Vec<String> {
    value
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

#[derive(Deserialize, Default)]
#[serde(default, rename_all = "PascalCase")]
struct IndexEntry {
    title: String,
    name: String,
    names: Option<Vec<String>>,
    size: String,
    hash: String,
    magnet: String,
    seed: i64,
    tracker: String,
}

fn search_index(reader: impl Read, words: &[String]) -> Result<Vec<SearchResult>, String> {
    search_index_many(reader, &[words]).map(|mut groups| groups.pop().unwrap_or_default())
}

fn search_index_many(
    reader: impl Read,
    word_sets: &[&[String]],
) -> Result<Vec<Vec<SearchResult>>, String> {
    struct Matches<'a>(&'a [&'a [String]]);
    impl<'de> Visitor<'de> for Matches<'_> {
        type Value = Vec<Vec<SearchResult>>;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("массив поискового индекса")
        }
        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
            let mut groups = vec![Vec::<SearchResult>::new(); self.0.len()];
            while let Some(item) = seq.next_element::<IndexEntry>()? {
                let title = if item.title.is_empty() {
                    item.name.clone()
                } else {
                    item.title
                };
                let searchable = tokens(&format!(
                    "{title} {} {}",
                    item.name,
                    item.names.unwrap_or_default().join(" ")
                ));
                let mut matches = self
                    .0
                    .iter()
                    .enumerate()
                    .filter(|(_, words)| words.iter().all(|word| searchable.contains(word)))
                    .map(|(index, _)| index)
                    .peekable();
                if matches.peek().is_none() {
                    continue;
                }
                let magnet = item
                    .magnet
                    .trim()
                    .trim_matches(['\'', '"'])
                    .replace("&amp;", "&");
                let magnet_hash = magnet
                    .starts_with("magnet:?")
                    .then(|| magnet_info_hash(&magnet))
                    .flatten();
                let Some(hash) = magnet_hash
                    .clone()
                    .or_else(|| normalize_info_hash(&item.hash))
                else {
                    continue;
                };
                let result = SearchResult {
                    title,
                    magnet: if magnet_hash.is_some() {
                        magnet
                    } else {
                        format!("magnet:?xt=urn:btih:{hash}")
                    },
                    hash,
                    size: item.size,
                    seeders: item.seed.max(0),
                    source: "Локальный индекс".into(),
                    tracker: item.tracker,
                };
                while let Some(index) = matches.next() {
                    let found = &mut groups[index];
                    if found.iter().any(|item| item.hash == result.hash) {
                        continue;
                    }
                    if matches.peek().is_none() {
                        found.push(result);
                        prune(found);
                        break;
                    }
                    found.push(result.clone());
                    prune(found);
                }
            }
            for found in &mut groups {
                sort_top60(found);
            }
            Ok(groups)
        }
    }
    // Stream decompression/deserialization: never load the entire catalogue into RAM.
    let decoder = flate2::bufread::DeflateDecoder::new(std::io::BufReader::new(reader))
        .take(512 * 1024 * 1024);
    let mut json = serde_json::Deserializer::from_reader(std::io::BufReader::new(decoder));
    let result = (&mut json)
        .deserialize_seq(Matches(word_sets))
        .map_err(|e| format!("Некорректный индекс: {e}"))?;
    json.end()
        .map_err(|e| format!("Некорректный конец индекса: {e}"))?;
    Ok(result)
}

fn prune(found: &mut Vec<SearchResult>) {
    if found.len() > 120 {
        sort_top60(found);
    }
}

fn sort_top60(found: &mut Vec<SearchResult>) {
    found.sort_by(|a, b| {
        b.seeders
            .cmp(&a.seeders)
            .then_with(|| a.title.cmp(&b.title))
    });
    found.truncate(60);
}

#[cfg(test)]
mod tests {
    #[test]
    fn cold_search_shares_download_and_failed_transfer_leaves_no_partial_file() {
        use std::{
            io::Write,
            sync::atomic::{AtomicUsize, Ordering},
        };
        let profile = tempfile::tempdir().unwrap();
        assert!(
            super::search_with_index(profile.path(), "Synthetic QA", |file| {
                file.write_all(b"partial").unwrap();
                Err("simulated tunnel drop".into())
            })
            .is_err()
        );
        let root = profile.path().join("rqbit");
        assert_eq!(std::fs::read_dir(&root).unwrap().count(), 0);
        let mut compressed = flate2::write::DeflateEncoder::new(Vec::new(), Default::default());
        compressed
            .write_all(
                serde_json::json!([{"Title":"Synthetic QA video","Hash":"a".repeat(40),"Seed":1}])
                    .to_string()
                    .as_bytes(),
            )
            .unwrap();
        let data = compressed.finish().unwrap();
        let count = AtomicUsize::new(0);
        std::thread::scope(|scope| {
            let profile = profile.path();
            let fetch = |file: &mut std::fs::File| {
                count.fetch_add(1, Ordering::SeqCst);
                std::thread::sleep(std::time::Duration::from_millis(50));
                file.write_all(&data).unwrap();
                Ok(data.len() as u64)
            };
            let one = scope.spawn(move || super::search_with_index(profile, "Synthetic QA", fetch));
            let two =
                scope.spawn(move || super::search_with_index(profile, "Synthetic video", fetch));
            assert_eq!(one.join().unwrap().unwrap().len(), 1);
            assert_eq!(two.join().unwrap().unwrap().len(), 1);
        });
        assert_eq!(count.load(Ordering::SeqCst), 1);
        assert_eq!(std::fs::read_dir(&root).unwrap().count(), 1);
    }

    use super::*;

    fn synthetic_alias_index(rows: usize) -> Vec<u8> {
        use std::io::Write;
        let mut encoder = flate2::write::DeflateEncoder::new(Vec::new(), Default::default());
        encoder.write_all(b"[").unwrap();
        for i in 0..rows {
            if i != 0 {
                encoder.write_all(b",").unwrap();
            }
            let name = match i % 3 {
                0 => "Alpha QA",
                1 => "Beta QA",
                _ => "Gamma QA",
            };
            serde_json::to_writer(
                &mut encoder,
                &serde_json::json!({"Title":format!("{name} Fixture {i}"),"Names":["Common QA"],"Hash":format!("{i:040x}"),"Seed":i%997,"Size":"1 MB"}),
            ).unwrap();
        }
        encoder.write_all(b"]").unwrap();
        encoder.finish().unwrap()
    }

    #[test]
    fn warm_cache_preserves_results_and_invalidates_changed_index() {
        let profile = tempfile::tempdir().unwrap();
        let root = profile.path().join("rqbit");
        std::fs::create_dir(&root).unwrap();
        let path = root.join("rutor.ls");
        std::fs::write(&path, synthetic_alias_index(1200)).unwrap();
        let words = tokens("Alpha QA");
        let expected = search_index(std::fs::File::open(&path).unwrap(), &words).unwrap();
        assert_eq!(search(profile.path(), "Alpha QA").unwrap(), expected);
        assert_eq!(search(profile.path(), "ALPHA QA").unwrap(), expected);
        std::fs::write(&path, synthetic_alias_index(3)).unwrap();
        assert_eq!(search(profile.path(), "Alpha QA").unwrap().len(), 1);
    }

    #[test]
    #[ignore = "synthetic warm-cache benchmark"]
    fn benchmark_repeat_search_fixture() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("index.ls");
        std::fs::write(&path, synthetic_alias_index(30_000)).unwrap();
        let words = tokens("Alpha QA");
        let mut baseline = Vec::new();
        let mut warm = Vec::new();
        let expected = cached_index_many(&path, &[words.as_slice()]).unwrap();
        for _ in 0..5 {
            let start = std::time::Instant::now();
            assert_eq!(
                vec![search_index(std::fs::File::open(&path).unwrap(), &words).unwrap()],
                expected
            );
            baseline.push(start.elapsed().as_micros());
            let start = std::time::Instant::now();
            assert_eq!(
                cached_index_many(&path, &[words.as_slice()]).unwrap(),
                expected
            );
            warm.push(start.elapsed().as_micros());
        }
        baseline.sort_unstable();
        warm.sort_unstable();
        println!(
            "repeat search 30000 rows: scan median={} us, warm median={} us, matched results={}",
            baseline[2],
            warm[2],
            expected[0].len()
        );
    }

    #[test]
    #[ignore = "manual deterministic benchmark; synthetic data, no network"]
    fn benchmark_alias_search_fixture() {
        let compressed = synthetic_alias_index(30_000);
        let queries = [tokens("Alpha QA"), tokens("Beta QA"), tokens("Common QA")];
        for count in [2, 3] {
            let queries = &queries[..count];
            let run = || {
                queries
                    .iter()
                    .map(|words| search_index(compressed.as_slice(), words).unwrap())
                    .collect::<Vec<_>>()
            };
            let expected = run();
            assert_eq!(
                expected.iter().map(Vec::len).collect::<Vec<_>>(),
                vec![60; count]
            );
            let sets: Vec<_> = queries.iter().map(Vec::as_slice).collect();
            let batch = || search_index_many(compressed.as_slice(), &sets).unwrap();
            assert_eq!(batch(), expected);
            let mut serial = Vec::new();
            let mut grouped = Vec::new();
            for i in 0..5 {
                let mut measure = |batched: bool| {
                    let start = std::time::Instant::now();
                    let found = if batched { batch() } else { run() };
                    let elapsed = start.elapsed().as_millis();
                    if batched {
                        grouped.push(elapsed);
                    } else {
                        serial.push(elapsed);
                    }
                    assert_eq!(found, expected);
                };
                measure(i % 2 == 0);
                measure(i % 2 != 0);
            }
            serial.sort_unstable();
            grouped.sort_unstable();
            println!("synthetic alias fixture: 30000 rows, {count} queries; serial median={} ms, trials={serial:?}; batch median={} ms, trials={grouped:?}", serial[2], grouped[2]);
        }
    }

    #[test]
    fn cached_aliases_preserve_group_order_and_duplicates() {
        use std::io::Write;
        let h = "a".repeat(40);
        let raw = serde_json::json!([
            {"Title":"Alpha QA", "Names":["Common QA"], "Hash":h, "Seed":2},
            {"Title":"Alpha QA duplicate", "Names":["Common QA"], "Hash":h, "Seed":99},
            {"Title":"Beta QA", "Names":["Common QA"], "Hash":"b".repeat(40), "Seed":2},
            {"Title":"Beta QA", "Names":["Common QA"], "Hash":"c".repeat(40), "Seed":2},
            {"Title":"Common QA invalid", "Hash":"invalid", "Seed":999}
        ]);
        let mut encoder = flate2::write::DeflateEncoder::new(Vec::new(), Default::default());
        encoder.write_all(raw.to_string().as_bytes()).unwrap();
        let compressed = encoder.finish().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("rqbit");
        let titles = [
            "Alpha QA".to_string(),
            "!".to_string(),
            "Common QA".to_string(),
        ];
        assert!(search_cached_aliases(dir.path(), &titles).is_none());
        std::fs::create_dir(&root).unwrap();
        std::fs::write(root.join("rutor.ls"), &compressed).unwrap();
        let expected: Vec<_> = [0, 2]
            .into_iter()
            .flat_map(|i| search(dir.path(), &titles[i]).unwrap())
            .collect();
        let found = search_cached_aliases(dir.path(), &titles).unwrap();
        assert_eq!(found, expected);
        assert_eq!(
            found
                .iter()
                .map(|item| item.hash.as_str())
                .collect::<Vec<_>>(),
            [h.as_str(), h.as_str(), &"b".repeat(40), &"c".repeat(40)]
        );
        assert_eq!(found[0].seeders, 2);
        assert_eq!(found[1].seeders, 2);
        assert!(search_cached_aliases(dir.path(), &["!".into(), "Alpha QA".into()]).is_none());
        std::fs::write(root.join("rutor.ls"), b"invalid").unwrap();
        assert!(search_cached_aliases(dir.path(), &titles).is_none());
    }

    #[test]
    fn batch_matches_serial_after_pruning() {
        let compressed = synthetic_alias_index(1200);
        let queries = [tokens("Alpha QA"), tokens("Beta QA"), tokens("Common QA")];
        let sets: Vec<_> = queries.iter().map(Vec::as_slice).collect();
        let expected: Vec<_> = sets
            .iter()
            .map(|words| search_index(compressed.as_slice(), words).unwrap())
            .collect();
        assert_eq!(
            search_index_many(compressed.as_slice(), &sets).unwrap(),
            expected
        );
        assert_eq!(
            expected.iter().map(Vec::len).collect::<Vec<_>>(),
            [60, 60, 60]
        );
    }

    #[test]
    fn search_is_local_matches_words_and_rejects_bad_magnets() {
        use std::io::Write;
        let raw = serde_json::json!([
            {"Title":"Тачки / Cars (2006)","Magnet":format!("magnet:?xt=urn:btih:{}&amp;tr=http%3A%2F%2F127.0.0.1%3A8080%2Fannounce", "a".repeat(40)),"Seed":12},
            {"Title":"Тачки 2 (2011)","Hash":"b".repeat(40),"Seed":5},
            {"Title":"Натачки","Hash":"c".repeat(40),"Seed":500},
            {"Title":"Тачки","Hash":"invalid"}
        ]);
        let mut encoder = flate2::write::DeflateEncoder::new(Vec::new(), Default::default());
        encoder.write_all(raw.to_string().as_bytes()).unwrap();
        let compressed = encoder.finish().unwrap();
        let result = search_index(compressed.as_slice(), &tokens("ТАЧКИ")).unwrap();
        assert_eq!(result.len(), 2);
        assert_eq!(result[0].seeders, 12);
        assert_eq!(
            result[0].magnet,
            format!(
                "magnet:?xt=urn:btih:{}&tr=http%3A%2F%2F127.0.0.1%3A8080%2Fannounce",
                "a".repeat(40)
            )
        );
        assert_eq!(
            result[1].magnet,
            format!("magnet:?xt=urn:btih:{}", "b".repeat(40))
        );
        assert!(search_index(b"invalid".as_slice(), &tokens("Тачки")).is_err());
    }
}
