//! Metadata and file identities for the desktop FX receiver.
use crate::{desktop_engine, normalize_info_hash, VideoFile};
use fx_torrent::TorrentMetadata;
use rusqlite::{Connection, OptionalExtension};
use std::{io::Read, ops::Range};

const MAX_METADATA: usize = 8 * 1024 * 1024;

pub(crate) struct Metadata {
    pub(crate) hash: String,
    bytes: Vec<u8>,
    files: Vec<(VideoFile, Range<usize>)>,
    len: usize,
}

impl Metadata {
    pub(crate) fn parse(bytes: Vec<u8>) -> anyhow::Result<Self> {
        anyhow::ensure!(bytes.len() <= MAX_METADATA, "слишком большой torrent-файл");
        let metadata = TorrentMetadata::try_from(bytes.as_slice())?;
        let hash = metadata
            .info_hash
            .v1_as_str()
            .ok_or_else(|| anyhow::anyhow!("нужна v1-раздача"))?
            .to_ascii_lowercase();
        let info = metadata
            .info
            .ok_or_else(|| anyhow::anyhow!("нет метаданных раздачи"))?;
        anyhow::ensure!(
            info.meta_version.is_none() && !info.pieces.is_empty(),
            "нужна v1-раздача"
        );
        let mut files = Vec::new();
        let mut offset = 0_usize;
        for (index, file) in info.files().into_iter().enumerate() {
            let len = usize::try_from(file.length)?;
            let end = offset
                .checked_add(len)
                .ok_or_else(|| anyhow::anyhow!("раздача слишком большая"))?;
            let path = if file.path_segments().is_empty() {
                info.name()
            } else {
                file.path_segments().join(std::path::MAIN_SEPARATOR_STR)
            };
            let name = path.rsplit(['/', '\\']).next().unwrap_or(&path);
            if !file.is_padding_file()
                && len > 0
                && name.rsplit_once('.').is_some_and(|(_, ext)| {
                    matches!(
                        ext.to_ascii_lowercase().as_str(),
                        "mkv" | "mp4" | "avi" | "mov" | "m4v" | "webm" | "ts" | "m2ts"
                    )
                })
            {
                files.push((
                    VideoFile {
                        id: index as i64 + 1,
                        name: name.into(),
                        path,
                        length: file.length,
                    },
                    offset..end,
                ));
            }
            offset = end;
        }
        files.sort_by(|(a, _), (b, _)| crate::natural_path_cmp(&a.path, &b.path));
        Ok(Self {
            hash,
            bytes,
            files,
            len: offset,
        })
    }

    pub(crate) fn files(&self) -> Vec<VideoFile> {
        self.files.iter().map(|(file, _)| file.clone()).collect()
    }

    pub(crate) async fn playback(
        &self,
        file: &VideoFile,
    ) -> anyhow::Result<crate::fx_stream::Playback> {
        let (_, extent) = self
            .files
            .iter()
            .find(|(candidate, _)| candidate == file)
            .ok_or_else(|| anyhow::anyhow!("файл не найден в раздаче"))?;
        crate::fx_stream::open(
            &self.bytes,
            extent.clone(),
            self.len,
            &self.hash,
            usize::try_from(file.id - 1)?,
        )
        .await
    }
}

pub(crate) fn create_table(db: &Connection) -> rusqlite::Result<()> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS fx_torrent_metadata(hash TEXT PRIMARY KEY, bytes BLOB NOT NULL);
         CREATE TABLE IF NOT EXISTS fx_catalog_migrations(name TEXT PRIMARY KEY);",
    )
}

pub(crate) fn import_legacy_library(
    db: &mut Connection,
    profile: &std::path::Path,
) -> anyhow::Result<()> {
    create_table(db)?;
    let transaction = db.transaction()?;
    let done: bool = transaction.query_row(
        "SELECT EXISTS(SELECT 1 FROM fx_catalog_migrations WHERE name='rqbit-library')",
        [],
        |row| row.get(0),
    )?;
    if done {
        return Ok(());
    }
    let directory = profile.join("rqbit/session");
    match std::fs::File::open(directory.join("session.json")) {
        Ok(file) => {
            let mut raw = Vec::new();
            file.take(4 * 1024 * 1024 + 1).read_to_end(&mut raw)?;
            anyhow::ensure!(
                raw.len() <= 4 * 1024 * 1024,
                "слишком большой список раздач librqbit"
            );
            let state: serde_json::Value = serde_json::from_slice(&raw)?;
            let torrents = state["torrents"]
                .as_object()
                .ok_or_else(|| anyhow::anyhow!("некорректный список раздач librqbit"))?;
            for entry in torrents.values() {
                let Some(hash) = entry["info_hash"].as_str().and_then(normalize_info_hash) else {
                    continue;
                };
                let title = legacy_metadata(&directory, &hash)
                    .ok()
                    .flatten()
                    .and_then(|bytes| TorrentMetadata::try_from(bytes.as_slice()).ok())
                    .and_then(|metadata| metadata.info.map(|info| info.name()))
                    .filter(|name| !name.trim().is_empty())
                    .unwrap_or_else(|| hash.clone());
                transaction.execute(
                    "INSERT OR IGNORE INTO engine_library(hash,title) VALUES(?1,?2)",
                    (&hash, title),
                )?;
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    transaction.execute(
        "INSERT INTO fx_catalog_migrations(name) VALUES('rqbit-library')",
        [],
    )?;
    transaction.commit()?;
    Ok(())
}

fn legacy_metadata(directory: &std::path::Path, hash: &str) -> anyhow::Result<Option<Vec<u8>>> {
    let file = match std::fs::File::open(directory.join(format!("{hash}.torrent"))) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    let mut bytes = Vec::new();
    file.take(MAX_METADATA as u64 + 1).read_to_end(&mut bytes)?;
    anyhow::ensure!(bytes.len() <= MAX_METADATA, "слишком большой torrent-файл");
    Ok(Some(bytes))
}

pub(crate) fn store(db: &Connection, metadata: &Metadata) -> rusqlite::Result<()> {
    db.execute(
        "INSERT OR REPLACE INTO fx_torrent_metadata(hash,bytes) VALUES(?1,?2)",
        (&metadata.hash, &metadata.bytes),
    )?;
    Ok(())
}

pub(crate) fn load(db: &Connection, hash: &str) -> anyhow::Result<Option<Metadata>> {
    let hash = normalize_info_hash(hash).ok_or_else(|| anyhow::anyhow!("некорректная раздача"))?;
    let bytes = db
        .query_row(
            "SELECT bytes FROM fx_torrent_metadata WHERE hash=?1",
            [&hash],
            |row| row.get::<_, Vec<u8>>(0),
        )
        .optional()?;
    let metadata = if let Some(bytes) = bytes {
        Metadata::parse(bytes)?
    } else {
        // Existing librqbit profiles store the .torrent alongside session.json.
        // Read it without opening the legacy session or clearing its payload.
        let directory = desktop_engine::profile_dir()
            .map_err(anyhow::Error::msg)?
            .join("rqbit/session");
        let Some(bytes) = legacy_metadata(&directory, &hash)? else {
            return Ok(None);
        };
        Metadata::parse(bytes)?
    };
    anyhow::ensure!(
        metadata.hash == hash,
        "хэш метаданных не совпадает с библиотекой"
    );
    Ok(Some(metadata))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sorts_videos_without_changing_file_id_or_byte_offset() -> anyhow::Result<()> {
        let mut bytes = b"d4:infod5:filesld6:lengthi12e4:pathl7:s02.mp4eed6:lengthi5e4:pathl5:a.txteed6:lengthi9e4:pathl7:s01.mp4eee4:name4:show12:piece lengthi16384e6:pieces20:".to_vec();
        bytes.extend_from_slice(&[0; 20]);
        bytes.extend_from_slice(b"ee");
        let metadata = Metadata::parse(bytes)?;
        assert_eq!(metadata.len, 26);
        assert_eq!(metadata.files[0].0.id, 3);
        assert_eq!(metadata.files[0].1, 17..26);
        assert_eq!(metadata.files[1].0.id, 1);
        assert_eq!(metadata.files[1].1, 0..12);
        let db = Connection::open_in_memory()?;
        create_table(&db)?;
        store(&db, &metadata)?;
        assert_eq!(
            load(&db, &metadata.hash)?.unwrap().files(),
            metadata.files()
        );
        Ok(())
    }

    #[test]
    fn imports_legacy_cards_once_without_changing_session_files() -> anyhow::Result<()> {
        let profile = tempfile::tempdir()?;
        let dir = profile.path().join("rqbit/session");
        std::fs::create_dir_all(&dir)?;
        let path = dir.join("session.json");
        let hash = "9876543210abcdef0123456789abcdef01234567";
        let legacy = format!(r#"{{"torrents":{{"0":{{"info_hash":"{hash}"}}}}}}"#);
        std::fs::write(&path, &legacy)?;
        let mut db = Connection::open_in_memory()?;
        db.execute_batch("CREATE TABLE engine_library(hash TEXT PRIMARY KEY,title TEXT NOT NULL)")?;
        import_legacy_library(&mut db, profile.path())?;
        assert_eq!(
            db.execute("DELETE FROM engine_library WHERE hash=?1", [hash])?,
            1
        );
        import_legacy_library(&mut db, profile.path())?;
        assert_eq!(
            db.query_row("SELECT COUNT(*) FROM engine_library", [], |row| row
                .get::<_, i64>(0))?,
            0
        );
        assert_eq!(std::fs::read_to_string(path)?, legacy);
        Ok(())
    }
}
