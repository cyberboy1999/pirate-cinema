//! Local torrent search index. The torrent engine itself lives in `fx_stream`.
use crate::{magnet_info_hash, normalize_info_hash, SearchResult};
use serde::de::{SeqAccess, Visitor};
use serde::{Deserialize, Deserializer};
use std::{io::Read, path::Path, time::Duration};

const INDEX_URL: &str = "https://releases.yourok.ru/torr/rutor.ls";
const MAX_INDEX: u64 = 80 * 1024 * 1024;

/// Fetches the public index, never uploads the query, library, or history.
pub fn search(profile: &Path, query: &str) -> Result<Vec<SearchResult>, String> {
    let words = tokens(query);
    if query.trim().chars().count() < 2
        || query.chars().count() > 200
        || words.is_empty()
        || words.iter().map(String::len).sum::<usize>() < 2
    {
        return Err("Введите название (2–200 символов)".into());
    }
    let root = profile.join("rqbit");
    std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
    let path = root.join("rutor.ls");
    if !path.exists() {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(180)))
            .build()
            .into();
        let mut response = agent
            .get(INDEX_URL)
            .call()
            .map_err(|e| format!("Индекс поиска: {e}"))?;
        let temporary = root.join("rutor.ls.part");
        let mut output = std::fs::File::create(&temporary).map_err(|e| e.to_string())?;
        let length = std::io::copy(
            &mut response.body_mut().as_reader().take(MAX_INDEX + 1),
            &mut output,
        )
        .map_err(|e| e.to_string())?;
        drop(output);
        if length > MAX_INDEX {
            return Err("Индекс превышает допустимый размер".into());
        }
        let result = search_index(
            std::fs::File::open(&temporary).map_err(|e| e.to_string())?,
            &words,
        )?;
        std::fs::rename(temporary, path).map_err(|e| e.to_string())?;
        return Ok(result);
    }
    search_index(
        std::fs::File::open(path).map_err(|e| e.to_string())?,
        &words,
    )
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
    struct Matches<'a>(&'a [String]);
    impl<'de> Visitor<'de> for Matches<'_> {
        type Value = Vec<SearchResult>;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("массив поискового индекса")
        }
        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
            let mut found = Vec::new();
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
                if !self.0.iter().all(|word| searchable.contains(word)) {
                    continue;
                }
                let Some(hash) =
                    magnet_info_hash(&item.magnet).or_else(|| normalize_info_hash(&item.hash))
                else {
                    continue;
                };
                if found.iter().any(|item: &SearchResult| item.hash == hash) {
                    continue;
                }
                found.push(SearchResult {
                    title,
                    magnet: format!("magnet:?xt=urn:btih:{hash}"),
                    hash,
                    size: item.size,
                    seeders: item.seed.max(0),
                    source: "Локальный индекс".into(),
                    tracker: item.tracker,
                });
                if found.len() > 120 {
                    found.sort_by(|a, b| {
                        b.seeders
                            .cmp(&a.seeders)
                            .then_with(|| a.title.cmp(&b.title))
                    });
                    found.truncate(60);
                }
            }
            found.sort_by(|a, b| {
                b.seeders
                    .cmp(&a.seeders)
                    .then_with(|| a.title.cmp(&b.title))
            });
            found.truncate(60);
            Ok(found)
        }
    }
    // Stream decompression/deserialization: never load the entire catalogue into RAM.
    let decoder = flate2::read::DeflateDecoder::new(reader).take(512 * 1024 * 1024);
    let mut json = serde_json::Deserializer::from_reader(std::io::BufReader::new(decoder));
    let result = (&mut json)
        .deserialize_seq(Matches(words))
        .map_err(|e| format!("Некорректный индекс: {e}"))?;
    json.end()
        .map_err(|e| format!("Некорректный конец индекса: {e}"))?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_is_local_matches_words_and_rejects_bad_magnets() {
        use std::io::Write;
        let raw = serde_json::json!([
            {"Title":"Тачки / Cars (2006)","Hash":"a".repeat(40),"Seed":12},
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
        assert!(search_index(b"invalid".as_slice(), &tokens("Тачки")).is_err());
    }
    #[test]
    fn shutdown_cleanup_removes_payload_but_preserves_session_and_history() {
        let root = std::env::temp_dir().join(format!("pc-shutdown-cache-{}", std::process::id()));
        std::fs::create_dir_all(root.join("rqbit/downloads/hash")).unwrap();
        std::fs::create_dir_all(root.join("rqbit/session")).unwrap();
        std::fs::write(root.join("rqbit/downloads/hash/video.mkv"), vec![1; 1024]).unwrap();
        std::fs::write(root.join("rqbit/session/session.json"), b"session").unwrap();
        std::fs::write(root.join("history.sqlite"), b"history").unwrap();
        cleanup_payload_cache(&root).unwrap();
        assert_eq!(
            std::fs::read_dir(root.join("rqbit/downloads"))
                .unwrap()
                .count(),
            0
        );
        assert_eq!(
            std::fs::read(root.join("history.sqlite")).unwrap(),
            b"history"
        );
        assert_eq!(
            std::fs::read(root.join("rqbit/session/session.json")).unwrap(),
            b"session"
        );
        std::fs::remove_dir_all(root).unwrap();
    }
}
