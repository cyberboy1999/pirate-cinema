//! FFmpeg transport policy for the application's own FX HTTP Range server.
use std::process::Command;

// FX uses a literal IPv4 loopback listener and v1 torrent identifiers. Do not
// extend these transport overrides to arbitrary URLs or external addresses.
pub(crate) fn fx_hash(source: &str) -> Option<&str> {
    let (port, route) = source
        .strip_prefix("http://127.0.0.1:")?
        .split_once("/fx/")?;
    if !port.bytes().all(|byte| byte.is_ascii_digit()) || port.parse::<u16>().ok()? == 0 {
        return None;
    }
    let (hash, file) = route.split_once("/stream/")?;
    (hash.len() == 40
        && hash.bytes().all(|byte| byte.is_ascii_hexdigit())
        && !file.is_empty()
        && file.bytes().all(|byte| byte.is_ascii_digit())
        && file.parse::<usize>().is_ok())
    .then_some(hash)
}

pub(crate) fn append(command: &mut Command, source: &str) {
    if fx_hash(source).is_some() {
        for name in [
            "http_proxy",
            "HTTP_PROXY",
            "https_proxy",
            "HTTPS_PROXY",
            "all_proxy",
            "ALL_PROXY",
        ] {
            command.env_remove(name);
        }
        command.env("no_proxy", "127.0.0.1,localhost,::1");
        command.env("NO_PROXY", "127.0.0.1,localhost,::1");
        // A temporary 503 (reader slot busy), lost HTTP connection or truncated
        // Range body must not discard the entire playback session. FFmpeg retries
        // from the missing byte, without restarting normal EOF or 403/404. Its
        // 0,1,3-second backoff is capped at one second; the existing outer probe,
        // preflight and encode deadlines still bound total waiting/cancellation.
        command.args([
            "-reconnect",
            "1",
            "-reconnect_on_network_error",
            "1",
            "-reconnect_on_http_error",
            "503",
            "-reconnect_delay_max",
            "1",
        ]);
    }
    command.args(["-i", source]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transport_is_strictly_owned_loopback() {
        let hash = "a".repeat(40);
        let source = format!("http://127.0.0.1:12345/fx/{hash}/stream/0");
        assert_eq!(fx_hash(&source), Some(hash.as_str()));
        let mut command = Command::new("ffmpeg");
        command.env("http_proxy", "http://127.0.0.1:9");
        append(&mut command, &source);
        let envs = command.get_envs().collect::<Vec<_>>();
        // Windows environment keys are case-insensitive; Command stores one
        // entry for each pair of aliases. Unix must retain both exact names.
        let key_matches = |key: &std::ffi::OsStr, name: &str| {
            if cfg!(windows) {
                key.to_str()
                    .is_some_and(|key| key.eq_ignore_ascii_case(name))
            } else {
                key == name
            }
        };
        for name in [
            "http_proxy",
            "HTTP_PROXY",
            "https_proxy",
            "HTTPS_PROXY",
            "all_proxy",
            "ALL_PROXY",
        ] {
            assert!(
                envs.iter()
                    .any(|(key, value)| key_matches(key, name) && value.is_none()),
                "{name} must be removed"
            );
        }
        for name in ["no_proxy", "NO_PROXY"] {
            assert!(
                envs.iter().any(|(key, value)| {
                    key_matches(key, name)
                        && *value == Some(std::ffi::OsStr::new("127.0.0.1,localhost,::1"))
                }),
                "{name} must exempt loopback"
            );
        }
        let args = command.get_args().collect::<Vec<_>>();
        assert!(args.windows(2).any(|p| p == ["-reconnect", "1"]));
        assert!(args
            .windows(2)
            .any(|p| p == ["-reconnect_on_network_error", "1"]));
        assert!(args
            .windows(2)
            .any(|p| p == ["-reconnect_on_http_error", "503"]));
        assert!(args.windows(2).any(|p| p == ["-reconnect_delay_max", "1"]));
        assert!(!args.iter().any(|arg| *arg == "-reconnect_at_eof"));
        assert_eq!(args[args.len() - 2..], ["-i", source.as_str()]);
    }

    #[test]
    fn all_other_inputs_keep_inherited_transport() {
        let hash = "a".repeat(40);
        for source in [
            format!("https://example.invalid:12345/fx/{hash}/stream/0"),
            format!("http://127.0.0.1.example.invalid:12345/fx/{hash}/stream/0"),
            format!("http://127.0.0.1:12345@evil.invalid/fx/{hash}/stream/0"),
            format!("http://127.0.0.1:0/fx/{hash}/stream/0"),
            format!("http://127.0.0.1:12345/fx/{hash}/stream/0?query=x"),
            format!("http://127.0.0.1:12345/fx/{hash}/stream/0/next"),
            "http://127.0.0.1:12345/unrelated".to_owned(),
            "sample.mp4".to_owned(),
            "color=size=640x360:rate=1".to_owned(),
        ] {
            assert!(fx_hash(&source).is_none(), "{source}");
            let mut command = Command::new("ffmpeg");
            command.env("http_proxy", "http://proxy.invalid:8888");
            append(&mut command, &source);
            let envs = command.get_envs().collect::<Vec<_>>();
            assert_eq!(envs.len(), 1);
            assert_eq!(envs[0].1.unwrap(), "http://proxy.invalid:8888");
            assert_eq!(
                command.get_args().collect::<Vec<_>>(),
                ["-i", source.as_str()]
            );
        }
    }
}
