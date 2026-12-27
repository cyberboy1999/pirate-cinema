use dioxus::desktop::{use_asset_handler, wry::http::Response};
use std::io::Read;
use std::path::Path;

const ROUTE: &str = "pc-posters";
const MAX_BYTES: u64 = 8 * 1024 * 1024;

fn mime(name: &str) -> Option<&'static str> {
    let (stem, extension) = name.rsplit_once('.')?;
    if stem.is_empty()
        || !stem
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    {
        return None;
    }
    match extension {
        "jpg" | "jpeg" => Some("image/jpeg"),
        "png" => Some("image/png"),
        "webp" => Some("image/webp"),
        _ => None,
    }
}

fn metadata(root: &Path, name: &str) -> Option<std::fs::Metadata> {
    mime(name)?;
    let meta = root.join(name).symlink_metadata().ok()?;
    (meta.is_file() && meta.len() <= MAX_BYTES).then_some(meta)
}

pub(super) fn url(root: &Path, name: &str) -> Option<String> {
    let meta = metadata(root, name)?;
    let revision = meta
        .modified()
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |time| time.as_nanos());
    Some(format!("/{ROUTE}/{name}?v={revision}"))
}

fn read(root: &Path, name: &str) -> Option<(&'static str, Vec<u8>)> {
    metadata(root, name)?;
    let mut bytes = Vec::new();
    std::fs::File::open(root.join(name))
        .ok()?
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    (bytes.len() as u64 <= MAX_BYTES).then_some((mime(name)?, bytes))
}

pub(super) fn register() {
    let root = super::history_path()
        .ok()
        .and_then(|path| path.parent().map(|root| root.join("cache/posters")));
    use_asset_handler(ROUTE, move |request, responder| {
        let root = root.clone();
        let name = request
            .uri()
            .path()
            .strip_prefix("/pc-posters/")
            .map(str::to_owned);
        tokio::task::spawn_blocking(move || {
            let image = root.zip(name).and_then(|(root, name)| read(&root, &name));
            let response = match image {
                Some((mime, bytes)) => Response::builder()
                    .header("Content-Type", mime)
                    .header("X-Content-Type-Options", "nosniff")
                    .header("Cache-Control", "no-store")
                    .body(bytes),
                None => Response::builder().status(404).body(Vec::new()),
            };
            if let Ok(response) = response {
                responder.respond(response);
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_bounded_local_poster_files_are_served() {
        let root = tempfile::tempdir().unwrap();
        let cache = root.path().join("posters");
        std::fs::create_dir(&cache).unwrap();
        let outside = root.path().join("private.jpg");
        std::fs::write(&outside, b"secret").unwrap();
        std::os::unix::fs::symlink(outside, cache.join("link.jpg")).unwrap();
        std::fs::write(cache.join("normal-1.jpg"), b"poster").unwrap();

        assert!(url(&cache, "normal-1.jpg")
            .unwrap()
            .starts_with("/pc-posters/normal-1.jpg?v="));
        assert_eq!(read(&cache, "normal-1.jpg").unwrap().1, b"poster");
        for name in [
            "../private.jpg",
            "link.jpg",
            "%2e%2e/private.jpg",
            "file.svg",
        ] {
            assert!(read(&cache, name).is_none());
        }
    }
}
