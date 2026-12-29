# Desktop security review

Scope is the local Desktop source and the 8bd2486 QA Flatpak. Initial static review. No external service was probed.

| Priority | Evidence | Assessment |
| --- | --- | --- |
| Medium | `desktop-rust/src/remote_control.rs:104–122,216–233` | The opt-in LAN remote listens on all IPv4 interfaces and sends a persisted bearer credential over HTTP. Exposure depends on network reachability and a running remote session. Review pairing lifetime and transport separately from compatibility. |
| Medium | `desktop-rust/src/remote_control.rs:139–147,320–324,370–379,432–446` | The single connection handler has a bounded request read. Response writes lack an explicit timeout. Authenticated commands accumulate in a queue without a local capacity limit. Add bounded writes and queue backpressure with functional tests. |
| Supply chain | `.github/workflows/release.yml:15–32,134–138` and `.github/workflows/update-download-center.yml:21–54` | Release and deployment workflows reference mutable action tags or branches. Review job permissions and immutable pins before changing workflow behavior. |

The initial map separates LAN remote control from loopback media servers. HLS binds an ephemeral loopback socket in `web_stream.rs:543`; FX media does likewise in `fx_stream.rs:1048`. Loopback binding alone does not establish access control. Flatpak requests network, IPC, Wayland, fallback X11, PulseAudio and DRI, with no broad filesystem grant in the manifest.

The QA runtime measured WebKitGTK 2.54.4. The upstream [WSA-2026-0008](https://webkitgtk.org/security/WSA-2026-0008.html) lists fixes in 2.54.4 or earlier. The [upstream stable page](https://webkitgtk.org/) lists 2.54.6. A complete lockfile and runtime advisory scan remains pending. Cargo.lock includes Dioxus 0.7.10, Wry 0.53.5, WebKitGTK Rust bindings 2.0.1, Tokio 1.53.1 and ureq 3.4.2. The bindings version is separate from the installed engine version.

Next review boundaries are WebView navigation and IPC, JS escaping, torrent and provider URL policy and redirects, local media capabilities, SQLite and file imports/exports, credentials and logs, resource limits, runtime and vendored dependencies, updater/NSIS and Flatpak/CI provenance. No remediation or security clearance is claimed at this checkpoint.

## Handoff checkpoint

The LAN remote now bounds pending commands at 64, reports temporary unavailability when full, and bounds response writes at two seconds per write operation. Five local remote-control tests passed in a loopback-only namespace, including the queue capacity/drain regression and normal authorization. The shipped QA bundle still contains the prior implementation. The persistent HTTP bearer credential and single connection handler remain design risks on untrusted networks when the opt-in LAN remote is active.

Release decision remains NOT READY. The native Wayland frame regression is confirmed, and the opt-in XWayland path passed the shortened owner exercise. Slow startup remains unmeasured from the Watch click. No new critical issue is confirmed in the reviewed subset. The remaining WebView/IPC, URL/import policy and dependency/runtime advisory review is a release gate. In Windows, verify WebView2 navigation/IPC boundaries, Authenticode and the NSIS install/update path, fresh/update/uninstall behavior and local-profile preservation. The shared remote-control change also requires Windows verification.
