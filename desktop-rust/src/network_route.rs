//! Machine-local route selection. Loaded once before the UI or torrent engine
//! starts. Saving a new selection deliberately does not reroute active sockets.
use fx_torrent::proxy_transport::Socks5Endpoint;
use std::{
    io::Read,
    net::SocketAddr,
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        OnceLock,
    },
};

const ROUTE_FILE: &str = "network-route.json";
const MAX_ROUTE_BYTES: u64 = 4096;
static ACTIVE: OnceLock<Result<Option<Socks5Endpoint>, String>> = OnceLock::new();
// Last strict DHT attempt. Independent tracker requests may still work.
static DHT_UNAVAILABLE: AtomicBool = AtomicBool::new(false);

pub(crate) fn set_dht_unavailable(unavailable: bool) {
    DHT_UNAVAILABLE.store(unavailable, Ordering::Release);
}

pub fn dht_unavailable() -> bool {
    DHT_UNAVAILABLE.load(Ordering::Acquire)
}

fn parse_endpoint(raw: &str) -> Result<Socks5Endpoint, String> {
    let addr: SocketAddr = raw.parse().map_err(|_| {
        "Укажите числовой локальный адрес SOCKS5 (127.0.0.1:порт или [::1]:порт)".to_owned()
    })?;
    Socks5Endpoint::new(addr)
        .map_err(|_| "SOCKS5 должен быть локальным и иметь ненулевой порт".into())
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredRoute {
    // Value, rather than Option, requires the endpoint field to exist. Null is
    // the only on-disk selector for system routing; malformed files fail closed.
    endpoint: serde_json::Value,
}

pub fn read_selection(profile_dir: &Path) -> Result<Option<Socks5Endpoint>, String> {
    let path = profile_dir.join(ROUTE_FILE);
    let file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => {
            return Err(format!(
                "Не удалось прочитать настройки сетевого режима: {}",
                error.kind()
            ))
        }
    };
    let mut bytes = Vec::new();
    file.take(MAX_ROUTE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| {
            format!(
                "Не удалось прочитать настройки сетевого режима: {}",
                error.kind()
            )
        })?;
    if bytes.len() as u64 > MAX_ROUTE_BYTES {
        return Err("Файл сетевого режима превышает 4 КиБ".into());
    }
    let route: StoredRoute = serde_json::from_slice(&bytes).map_err(|_| {
        "Некорректный файл сетевого режима; требуется исправить настройку".to_owned()
    })?;
    match route.endpoint {
        serde_json::Value::Null => Ok(None),
        serde_json::Value::String(raw) => parse_endpoint(&raw).map(Some),
        _ => Err("Некорректный endpoint сетевого режима".into()),
    }
}

/// Must be called at desktop startup, before any background requests. Invalid
/// route files are retained as an error (never silently converted to System).
pub fn initialize(profile_dir: &Path) -> Result<(), String> {
    ACTIVE
        .get_or_init(|| read_selection(profile_dir))
        .clone()
        .map(|_| ())
}

pub fn active_endpoint() -> Result<Option<Socks5Endpoint>, String> {
    // Core/library callers and isolated tests without a desktop profile retain
    // their previous system defaults. Desktop startup always calls initialize.
    ACTIVE.get().cloned().unwrap_or(Ok(None))
}

pub fn is_strict() -> bool {
    !matches!(active_endpoint(), Ok(None))
}

/// Empty input selects System explicitly; any non-empty input must be a valid
/// numeric loopback endpoint. Atomic persistence has no effect until restart.
pub fn save_selection(profile_dir: &Path, raw: &str) -> Result<Option<Socks5Endpoint>, String> {
    let raw = raw.trim();
    let selected = if raw.is_empty() {
        None
    } else {
        Some(parse_endpoint(raw)?)
    };
    let stored =
        serde_json::json!({"endpoint": selected.map(|endpoint| endpoint.addr().to_string())});
    let bytes = serde_json::to_vec_pretty(&stored).map_err(|error| error.to_string())?;
    crate::atomic_file::write(&profile_dir.join(ROUTE_FILE), &bytes)?;
    Ok(selected)
}

/// Only self-contained raster data URIs and the app's validated poster asset
/// namespace are permitted in a strict-mode WebView. No external URL, SVG,
/// file URI, path traversal, query URL, or protocol-relative source is allowed.
pub fn allows_webview_image(src: &str) -> bool {
    let data = [
        "data:image/jpeg;base64,",
        "data:image/png;base64,",
        "data:image/webp;base64,",
    ];
    if let Some(payload) = data.iter().find_map(|prefix| src.strip_prefix(*prefix)) {
        return !payload.is_empty()
            && payload
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'/' | b'='));
    }
    let Some(rest) = src.strip_prefix("/pc-posters/") else {
        return false;
    };
    let name = match rest.split_once('?') {
        Some((name, query)) => {
            let Some(revision) = query.strip_prefix("v=") else {
                return false;
            };
            if revision.is_empty() || !revision.bytes().all(|byte| byte.is_ascii_digit()) {
                return false;
            }
            name
        }
        None => rest,
    };
    let Some((stem, ext)) = name.rsplit_once('.') else {
        return false;
    };
    !stem.is_empty()
        && stem
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
        && matches!(ext, "jpg" | "jpeg" | "png" | "webp")
}

pub(crate) fn config_for_endpoint(
    endpoint: Option<Socks5Endpoint>,
) -> ureq::config::ConfigBuilder<ureq::typestate::AgentScope> {
    let config = ureq::Agent::config_builder();
    match endpoint {
        None => config,
        Some(endpoint) => {
            // Explicit socks5h means destination DNS is resolved by the proxy.
            // Proxy::new has no NO_PROXY list and does not inherit env settings.
            let proxy = ureq::Proxy::new(&format!("socks5h://{}", endpoint.addr()))
                .expect("a validated numeric loopback SOCKS5 endpoint is always a valid proxy URI");
            debug_assert!(!proxy.resolve_target());
            config.proxy(Some(proxy))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_are_atomic_local_and_invalid_input_preserves_previous() {
        let root = tempfile::tempdir().unwrap();
        let p = root.path();
        assert_eq!(read_selection(p).unwrap(), None);
        let endpoint = save_selection(p, "127.0.0.1:2080").unwrap().unwrap();
        assert_eq!(read_selection(p).unwrap(), Some(endpoint));
        for invalid in [
            "localhost:2080",
            "127.0.0.1:0",
            "0.0.0.0:2080",
            "192.0.2.1:2080",
            "socks5://127.0.0.1:2080",
            "[2001:db8::1]:2080",
        ] {
            assert!(save_selection(p, invalid).is_err());
            assert_eq!(read_selection(p).unwrap(), Some(endpoint));
        }
        let v6 = save_selection(p, "[::1]:2080").unwrap().unwrap();
        assert_eq!(read_selection(p).unwrap(), Some(v6));
        assert_eq!(save_selection(p, "").unwrap(), None);
        assert_eq!(read_selection(p).unwrap(), None);
        assert_eq!(std::fs::read_dir(p).unwrap().count(), 1);
    }

    #[test]
    fn corrupt_settings_fail_closed_instead_of_becoming_system() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join(ROUTE_FILE);
        for data in [
            "",
            "{}",
            "{\"endpoint\":true}",
            "{\"endpoint\":\"\"}",
            "{\"endpoint\":\"192.0.2.1:2080\"}",
            "{\"endpoint\":null,\"extra\":true}",
            "{\"endpoint\":null,\"endpoint\":null}",
        ] {
            std::fs::write(&path, data).unwrap();
            assert!(read_selection(root.path()).is_err(), "{data}");
        }
        std::fs::write(&path, vec![b' '; MAX_ROUTE_BYTES as usize + 1]).unwrap();
        assert!(read_selection(root.path()).is_err());
    }

    #[test]
    fn strict_webview_image_policy() {
        for src in [
            "data:image/jpeg;base64,AA==",
            "data:image/png;base64,AA==",
            "/pc-posters/movie-tt123.jpg?v=123",
            "/pc-posters/tt123.png",
        ] {
            assert!(allows_webview_image(src), "{src}");
        }
        for src in [
            "",
            "https://example.invalid/a.png",
            "//example.invalid/a.png",
            "data:image/svg+xml;base64,AA==",
            "file:///private.png",
            "/pc-posters/../private.png",
            "/pc-posters/%2e%2e.png",
            "/pc-posters/file.svg",
            "/pc-posters/a.png?v=1&url=http://example.invalid",
            "/pc-posters/a.png#x",
        ] {
            assert!(!allows_webview_image(src), "{src}");
        }
    }

    #[test]
    fn actual_http_agent_uses_socks5h_and_never_resolves_destination_locally() {
        use std::{
            io::{Read, Write},
            net::TcpListener,
            time::Duration,
        };
        let relay = TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = Socks5Endpoint::new(relay.local_addr().unwrap()).unwrap();
        let config = config_for_endpoint(Some(endpoint))
            .timeout_global(Some(Duration::from_secs(3)))
            .build();
        let proxy = config.proxy().unwrap();
        assert_eq!(proxy.protocol(), ureq::ProxyProtocol::Socks5h);
        assert!(!proxy.resolve_target());
        assert!(!proxy.is_no_proxy(&"http://never-resolve.invalid/owned".parse().unwrap()));
        assert!(!proxy.is_no_proxy(&"http://127.0.0.1:123/owned".parse().unwrap()));
        let server = std::thread::spawn(move || {
            let (mut stream, _) = relay.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            let mut hello = [0; 3];
            stream.read_exact(&mut hello).unwrap();
            assert_eq!(hello, [5, 1, 0]);
            stream.write_all(&[5, 0]).unwrap();
            let mut header = [0; 5];
            stream.read_exact(&mut header).unwrap();
            assert_eq!(&header[..4], &[5, 1, 0, 3]);
            let mut host = vec![0; header[4] as usize];
            stream.read_exact(&mut host).unwrap();
            assert_eq!(&host, b"never-resolve.invalid");
            let mut port = [0; 2];
            stream.read_exact(&mut port).unwrap();
            assert_eq!(u16::from_be_bytes(port), 80);
            stream.write_all(&[5, 0, 0, 1, 127, 0, 0, 1, 0, 1]).unwrap();
            let mut request = Vec::new();
            let mut b = [0];
            while !request.ends_with(b"\r\n\r\n") {
                stream.read_exact(&mut b).unwrap();
                request.push(b[0]);
                assert!(request.len() < 8192);
            }
            assert!(request.starts_with(b"GET /owned HTTP/1.1"));
            stream
                .write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nowned",
                )
                .unwrap();
        });
        let agent: ureq::Agent = config.into();
        assert_eq!(
            agent
                .get("http://never-resolve.invalid/owned")
                .call()
                .unwrap()
                .body_mut()
                .read_to_string()
                .unwrap(),
            "owned"
        );
        server.join().unwrap();
    }

    #[test]
    fn actual_http_agent_refusal_never_falls_back_to_direct_target() {
        use std::{
            io::{Read, Write},
            net::TcpListener,
            time::Duration,
        };
        let direct = TcpListener::bind("127.0.0.1:0").unwrap();
        let target = direct.local_addr().unwrap();
        let relay = TcpListener::bind("127.0.0.1:0").unwrap();
        let endpoint = Socks5Endpoint::new(relay.local_addr().unwrap()).unwrap();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = relay.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            let mut hello = [0; 3];
            stream.read_exact(&mut hello).unwrap();
            assert_eq!(hello, [5, 1, 0]);
            stream.write_all(&[5, 0]).unwrap();
            let mut header = [0; 4];
            stream.read_exact(&mut header).unwrap();
            assert_eq!(header[..3], [5, 1, 0]);
            let len = match header[3] {
                1 => 4,
                4 => 16,
                3 => {
                    let mut len = [0];
                    stream.read_exact(&mut len).unwrap();
                    usize::from(len[0])
                }
                _ => panic!("unknown address type"),
            };
            let mut body = vec![0; len + 2];
            stream.read_exact(&mut body).unwrap();
            assert_eq!(
                u16::from_be_bytes(body[len..].try_into().unwrap()),
                target.port()
            );
            stream.write_all(&[5, 5, 0, 1, 127, 0, 0, 1, 0, 1]).unwrap();
        });
        let agent: ureq::Agent = config_for_endpoint(Some(endpoint))
            .timeout_global(Some(Duration::from_secs(3)))
            .build()
            .into();
        assert!(agent.get(format!("http://{target}/owned")).call().is_err());
        server.join().unwrap();
        direct.set_nonblocking(true).unwrap();
        assert_eq!(
            direct.accept().unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock
        );
    }
}
