use crate::history::HistoryStore;
use rusqlite::{Connection, OpenFlags};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

const IMPORTED: &str = "imported-appimage";

fn data_root() -> Option<PathBuf> {
    if !Path::new("/.flatpak-info").is_file() {
        return None;
    }
    std::env::var_os("XDG_DATA_HOME").map(|home| PathBuf::from(home).join("Pirate Cinema"))
}

pub(crate) fn active_flatpak_profile() -> Option<PathBuf> {
    static PROFILE: OnceLock<Option<PathBuf>> = OnceLock::new();
    PROFILE
        .get_or_init(|| {
            data_root().map(|root| {
                let imported = root.join(IMPORTED);
                if imported.is_dir() {
                    imported
                } else {
                    root
                }
            })
        })
        .clone()
}

pub fn can_import_appimage() -> bool {
    data_root().is_some_and(|root| !root.join(IMPORTED).exists())
}

/// Stage a user-selected backup. The active profile changes on the next launch.
pub fn stage_appimage_import(source: &Path) -> Result<(), String> {
    let root = data_root().ok_or("AppImage import requires the Flatpak profile")?;
    stage_backup(source, &root)
}

fn stage_backup(source: &Path, root: &Path) -> Result<(), String> {
    let target = root.join(IMPORTED);
    if target.exists() {
        return Err("An AppImage profile has already been imported".into());
    }
    let manifest = read_object(source, "backup.json")?;
    if manifest["application"] != "Pirate Cinema Rust" || manifest["format"] != 1 {
        return Err("Select a Pirate Cinema backup in format 1".into());
    }
    let settings = read_object(source, "settings.json")?;
    fs::create_dir_all(root).map_err(|error| error.to_string())?;
    let staging = tempfile::Builder::new()
        .prefix(".appimage-import-")
        .tempdir_in(root)
        .map_err(|error| error.to_string())?;
    let staged = staging.path();
    let history = staged.join("history.sqlite");
    snapshot(
        &regular_file(source, "history.sqlite")?,
        &history,
        &[
            "SELECT torrent_hash, file_index, playback_timecode FROM media_file_history LIMIT 0",
            "SELECT torrent_hash, title, poster_file FROM media_metadata LIMIT 0",
        ],
    )?;
    HistoryStore::open(&history)
        .and_then(|db| db.recent(1))
        .map_err(|error| error.to_string())?;
    if source.join("rutube-history.sqlite").exists() {
        snapshot(
            &regular_file(source, "rutube-history.sqlite")?,
            &staged.join("rutube-history.sqlite"),
            &["SELECT id, video, position FROM watched LIMIT 0"],
        )?;
    }
    crate::atomic_file::write(
        &staged.join("settings.json"),
        settings.to_string().as_bytes(),
    )?;
    crate::atomic_file::write(&staged.join("migration-0.5.8-complete.json"), b"{}")?;
    // Posters can be fetched again. Import the settings and the complete SQLite snapshots
    // without granting read access to any path outside the selected backup.
    fs::rename(staged, target).map_err(|error| error.to_string())
}

fn regular_file(root: &Path, name: &str) -> Result<PathBuf, String> {
    let file = root.join(name);
    if file.symlink_metadata().is_ok_and(|meta| meta.is_file()) {
        Ok(file)
    } else {
        Err(format!("Missing regular file in backup: {name}"))
    }
}

fn read_object(root: &Path, name: &str) -> Result<Value, String> {
    use std::io::Read;
    const MAX_JSON_BYTES: usize = 1024 * 1024;

    let path = regular_file(root, name)?;
    let file = fs::File::open(path).map_err(|error| error.to_string())?;
    let mut bytes = Vec::new();
    file.take((MAX_JSON_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    if bytes.len() > MAX_JSON_BYTES {
        return Err(format!("Backup file is too large: {name}"));
    }
    let value: Value = serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
    if !value.is_object() {
        return Err(format!("Invalid backup JSON object: {name}"));
    }
    Ok(value)
}

fn snapshot(source: &Path, target: &Path, queries: &[&str]) -> Result<(), String> {
    let backup = || -> rusqlite::Result<()> {
        let db = Connection::open_with_flags(source, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        db.pragma_update(None, "trusted_schema", false)?;
        let check: String = db.query_row("PRAGMA integrity_check", [], |row| row.get(0))?;
        let unusual_schema: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type IN ('trigger', 'view')
                OR instr(upper(sql), 'CREATE VIRTUAL TABLE') = 1)",
            [],
            |row| row.get(0),
        )?;
        if check != "ok" || unusual_schema {
            return Err(rusqlite::Error::InvalidQuery);
        }
        for query in queries {
            db.prepare(query)?;
        }
        db.backup(rusqlite::MAIN_DB, target, rusqlite::backup::NO_PROGRESS)
    };
    backup().map_err(|error| format!("Cannot import SQLite backup: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::{create_local_backup, CollectionList};

    #[test]
    fn backup_json_size_is_bounded_at_the_read() {
        let root = tempfile::tempdir().unwrap();
        let file = root.path().join("settings.json");
        let mut bytes = vec![b' '; 1024 * 1024];
        bytes[..2].copy_from_slice(b"{}");
        fs::write(&file, &bytes).unwrap();
        assert_eq!(
            read_object(root.path(), "settings.json").unwrap(),
            serde_json::json!({})
        );
        bytes.push(b' ');
        fs::write(&file, bytes).unwrap();
        assert_eq!(
            read_object(root.path(), "settings.json").unwrap_err(),
            "Backup file is too large: settings.json"
        );
    }

    #[test]
    fn imports_complete_catalog_once_and_keeps_existing_profile() {
        let source = tempfile::tempdir().unwrap();
        let destination = tempfile::tempdir().unwrap();
        let db_path = source.path().join("history.sqlite");
        let hash = "3ac4b0d1db9cd95eacd59d37cb996bb338d4cfdf";
        let history = HistoryStore::open(&db_path).unwrap();
        history.mark_played(hash, 1, "fixture.mp4", None).unwrap();
        history.save_progress(hash, 1, 21, 60).unwrap();
        history
            .set_collection(hash, CollectionList::Favorites, true)
            .unwrap();
        drop(history);
        Connection::open(&db_path)
            .unwrap()
            .execute_batch(
                "CREATE TABLE engine_library(hash TEXT PRIMARY KEY,title TEXT NOT NULL);
                 INSERT INTO engine_library VALUES('fixture','Fixture');",
            )
            .unwrap();
        let settings = source.path().join("settings.json");
        fs::write(&settings, r#"{"language":"en"}"#).unwrap();
        let backup = create_local_backup(&db_path, Some(&settings), None, source.path()).unwrap();
        fs::write(destination.path().join("settings.json"), "{}").unwrap();
        stage_backup(&backup, destination.path()).unwrap();
        assert!(stage_backup(&backup, destination.path()).is_err());
        assert_eq!(
            fs::read_to_string(destination.path().join("settings.json")).unwrap(),
            "{}"
        );
        let imported = destination.path().join(IMPORTED);
        let db = Connection::open(imported.join("history.sqlite")).unwrap();
        let title: String = db
            .query_row("SELECT title FROM engine_library", [], |row| row.get(0))
            .unwrap();
        assert_eq!(title, "Fixture");
        let history = HistoryStore::open(&imported.join("history.sqlite")).unwrap();
        assert_eq!(history.recently_played(1).unwrap()[0].playback_timecode, 21);
        assert!(history
            .collection_contains(hash, CollectionList::Favorites)
            .unwrap());
        assert_eq!(
            read_object(&imported, "settings.json").unwrap()["language"],
            "en"
        );

        fs::write(backup.join("settings.json"), "invalid").unwrap();
        let empty = tempfile::tempdir().unwrap();
        assert!(stage_backup(&backup, empty.path()).is_err());
        assert!(!empty.path().join(IMPORTED).exists());
    }
}
