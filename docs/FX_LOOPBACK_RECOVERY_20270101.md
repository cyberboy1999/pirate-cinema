# FX loopback recovery test candidate

Base: `3b66bcaaea326d15db3602195518ffbc624f2d25` (stable application 1.0.4). The reported Windows failure with Throne/system proxy + TUN was an FFmpeg I/O error opening the local `http://127.0.0.1:<port>/fx/<hash>/stream/<file>` input. Actual Throne logs and Windows machine were not available during development; this is a candidate for testing, not a confirmed VPN fix.

## Demonstrated failure and change

The existing build already removed inherited proxy environment from its FFmpeg children. The FX HTTP server can return 503 when all readers are busy, or terminate a Range response if a requested piece fails to arrive within its 30-second budget. A real owned MP4/HTTP Range fixture reproduces the same FFmpeg premature-end/I/O error after the initial response closes; requesting the same URL again succeeds. Previously startup discarded its playback lease after that error.

The shared Rust `media_input::append` policy now covers duration probe, selected-file preflight and HLS encoding/seek. Only the exact numeric loopback FX route gets the child-process proxy exclusion and FFmpeg's bounded reconnect for connection errors, a truncated known-length body, or HTTP 503. In the tested FFmpeg the retry waits were 0 then 1 second; the next 3-second wait is rejected by `-reconnect_delay_max 1`. Normal EOF, 403 and 404 are not retried. Existing application cancellation and 90/60-second outer deadlines remain. This is the same already-open FX source, not a new magnet or a changed peer route. All other input URLs retain inherited environment and receive no reconnect flags. System VPN/proxy settings and external torrent network policy are unchanged.

The local stream logs one diagnostic per failed read; the duration probe reports the local interruption/RAM status rather than just generic duration failure. No private file metadata is collected.

## Reproduction on a fresh checkout

```sh
python3 -m unittest discover -s tests -p test_ffmpeg_local_recovery.py -v
rustc --edition 2021 --test desktop-rust/src/media_input.rs -o media-input-tests
./media-input-tests
node --test desktop-rust/tests/*.cjs
```

The Python test compiles a minimal driver importing the exact app Rust helper, starts a loopback-only HTTP Range fixture, and generates its own synthetic MP4 with FFmpeg (no third-party media/torrents). Set `FFMPEG` to the actual packaged FFmpeg binary to verify that runtime, `RUSTC` to the Rust compiler if absent from PATH. It checks first 503, truncated 206 with exact byte-512 reconnect, disconnect before headers, clean input request counts, bounded permanent 503, no 403/404 retries, byte-identical HLS-like seek encode against clean input, and that an explicitly configured proxy trap is not contacted for the owned FX route but is still used for an external synthetic hostname. No external traffic is required.

Cloud FFmpeg 7.1.6 actual tests passed, including all three transient modes; permanent 503 failed after three requests in about one second, and 403/404 failed after one request. Exact standalone Rust policy tests 2/2, Python integration 2/2 (multiple subcases), desktop JS controller suites 7/7 and format checks passed. These are not Windows packaged FFmpeg 9.1, installed GUI or real Throne TUN proof. Run the existing installed-package playback/seek/resume gates and owner test with real Throne proxy + TUN before calling it fixed.

## Windows manual system-proxy support

With Throne TUN enabled, the tested Windows host had the real `sing-tun` adapter active, more-specific split routes for public metadata endpoints, normal loopback routes and working DNS. Exact extracted candidate 7241bd0 (verified CI package and provenance) passed actual Windows GUI owned private FX fixture playback, backward seek, pause/resume, saved history 5→6 seconds, and normal close. The exact bundled FFmpeg 9.1 also passed the full local HTTP-fault suite. No current system settings, firewall, TUN routes, stable installation or user profile was changed.

The original ureq 3.4.2 build omitted the optional `win-system-proxy` feature; on Windows with no proxy environment variables it ignored the enabled simple WinInet manual proxy. Enable this official dependency feature only for Windows; this honors simple `host:port` registry values such as Throne's local HTTP listener, while explicit environment proxy settings retain their existing priority. Existing own-loopback FFmpeg/FX, Torznab and hosted catalog routes continue to opt out of HTTP proxying. Owned tests explicitly use the direct loopback client. Linux is unchanged. No OS registry writes or route overrides are introduced.

Two separately compiled ureq 3.4.2 probes (before/after feature) on the real TUN-only test host, where the registry proxy was disabled, both selected no proxy and returned HTTP 200 from a public Cinemeta metadata endpoint. With a temporary process-local HTTP_PROXY pointing at the existing Throne listener, both selected the local proxy and returned HTTP 200; that variable was restored afterward. Explicit loopback bypass was retained in both builds. This is not a registry-enabled system-proxy test. The modified exact Windows core compiled offline with the existing lock plus only winreg 0.56.0.

This supports the observed manual system-proxy configuration (no PAC, local-only bypass rules); arbitrary WinInet PAC/protocol-specific proxy rules or non-local ProxyOverride patterns are outside this upstream ureq parser's scope. An HTTP system proxy is not a VPN for arbitrary raw peer TCP/UDP/DHT. FX HTTP tracker requests already use reqwest's own system-proxy support; peer sockets keep the operating-system route. TUN remains necessary when all peer traffic must follow a tunnel; no external traffic is forced outside a VPN.

When TUN was turned off and system proxy alone was selected, the remote-control transport disconnected and timed out. That is not an application test result. Actual proxy-enabled and combined results must be recorded before claiming those modes were tested.
