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

## Local media and Torznab boundaries

- **Medium, source hardened.** The HLS server used a session path derived from content hash, file ID and a sequential counter. Its playback routes support cross-origin reads for the desktop player. The path now carries an opaque identifier generated from 16 OS-random bytes per session without changing the route, CORS or session lifecycle. Five HLS unit tests passed, including identifier format and independence. The identifier remains a bearer capability and should stay out of externally shared logs. Packaged playback after this change is pending.
- **Medium, source hardened.** Torznab's origin check previously applied to the initial download URL. The HTTP client now disables redirects and explicitly requires a successful direct response before parsing the bounded torrent body. A client-policy test passed. Redirect-only Torznab download endpoints now need a direct link. No provider or remote host was probed.
- **Review in progress.** Dioxus 0.7.10 routes standard HTTP(S) and mailto navigation externally in its default WebView handler. The app has no custom policy for the remaining schemes. Review Dioxus/Wry IPC origin and window routing together with app-specific eval and fetch bridges before assigning severity. No navigation or Windows installer change was made.

## WebView and input review

Dioxus 0.7.10's IPC callback deserializes the request body and queues a window-scoped message without checking the request URI. Its navigation handler already handles the initial internal document and dispatches HTTP(S) and mailto externally before consulting the app callback. The Linux app now denies unhandled navigation schemes via that callback. This is defense in depth, not an IPC origin check or a change to ordinary external links. Packaged startup verification is required. Review of WebKit frame delivery and the JavaScript data bridges is still open.

The portal backup import uses fixed filenames, rejects symlink leaf entries, stages separately, verifies SQLite schema access, and publishes by rename. The torrent import reads a bounded amount and its parser enforces the metadata limit. These checks do not constitute a complete concurrent-filesystem or SQLite corruption audit. Static review found no explicit logging of the HLS manifest capability in the media server. Downstream WebKit diagnostics and rendered external navigation are still unverified.

Selected upstream triage: the locked Tokio 1.53.1 is outside the 1.54.0-only [RUSTSEC-2026-0384](https://rustsec.org/advisories/RUSTSEC-2026-0384.html). [RUSTSEC-2026-0386](https://rustsec.org/advisories/RUSTSEC-2026-0386.html) describes an AsyncFd API soundness concern and lists replacement APIs beginning in 1.53.3. No calls to the named constructors were found in app source or checked-in patches. Transitive usage and the full lockfile still require scanning. This is targeted triage, not a clean dependency verdict.

The short packaged playback smoke found no HLS capability URL in the application and event logs. Failure-path, browser-console and third-party log behavior remain unverified. Linux poster serving checks basename, MIME and file size; the non-Linux compatibility branch reads a joined cached poster path before checking its length. Review validation on all imported database paths in the separate Windows handoff.

## Full Desktop Cargo.lock advisory lookup

The official OSV querybatch API returned results for all 660 registry package/version entries in the Desktop lockfile at d871629. Seventeen entries matched at least one advisory or informational notice. The two non-registry path packages were excluded from OSV and require source review. The raw lookup is preserved as `desktop-rust-osv-d871629.json` in the workspace parent. This scope does not include vendored JavaScript, the GNOME runtime or executables bundled outside Cargo.

- Upgraded serde_json from 1.0.151 to 1.0.157. The application and Dioxus both deserialize JSON. Reviewed [RUSTSEC-2026-0649](https://rustsec.org/advisories/RUSTSEC-2026-0649.html), [RUSTSEC-2026-0650](https://rustsec.org/advisories/RUSTSEC-2026-0650.html) and [RUSTSEC-2026-0659](https://rustsec.org/advisories/RUSTSEC-2026-0659.html). No trigger was run.
- Upgraded quick-xml from 0.37.5 to 0.41.0. The optional Torznab integration parses network XML and iterates tag attributes. Updated the parser for the current text API and kept escaping of ordinary entity-containing titles and URLs. The plain Reader does not use namespace resolution. [RUSTSEC-2026-0194](https://rustsec.org/advisories/RUSTSEC-2026-0194.html) and [RUSTSEC-2026-0195](https://rustsec.org/advisories/RUSTSEC-2026-0195.html).
- Upgraded rusqlite from 0.40.2 to 0.41.1 and bundled libsqlite3-sys from 0.38.2 to 0.39.1. Desktop opens local database snapshots, including user-selected backup sources. Updated backup calls for the new API. [RUSTSEC-2026-0459](https://rustsec.org/advisories/RUSTSEC-2026-0459.html).

OSV returned no matches for the four updated tuples. Fourteen other entries still match, requiring target and feature triage. In particular Tao 0.34.8 is present through Dioxus and has a Linux-specific X11 startup advisory when a display cannot be opened, with the fix in 0.37.2 outside the currently resolved line. [RUSTSEC-2026-0717](https://rustsec.org/advisories/RUSTSEC-2026-0717.html). LAN remote already uses QR and a bearer credential with no per-command prompt. A password over the same HTTP transport would not protect traffic in transit; keep current pairing while assessing backward-compatible changes. No change was made to mobile clients.

## Second dependency triage

Applied compatible fixes to cookie 0.18.3, curve25519-dalek 5.1.0, rustix 1.1.6, rustls 0.23.46, rustls-webpki 0.103.16, Tokio 1.53.3, url 2.5.9 and webpki-roots 1.0.10. The URL patch required form_urlencoded 1.2.3. All nine updated tuples returned zero OSV matches in the repeated lookup. The results are in `desktop-osv-iteration2.json`; this statement is limited to the queried versions and database.

| Remaining entry | Assessment |
| --- | --- |
| fxhash 0.2.1 | Maintenance notice only. The lockfile links it via selectors 0.24.0, absent from the queried Linux target tree. |
| paste 1.0.15 and proc-macro-error 1.0.4 | Maintenance notices for build-time macros in image codecs and GTK bindings. No runtime vulnerability is asserted from those notices. |
| rand 0.7.3 | Lockfile reverse edge via phf_generator 0.8.0, absent from the queried Linux target tree. The advisory requires particular custom logging behavior. Windows graph and usage remain to be verified. |
| glib 0.18.5 | Linux GTK3/WebKit bindings use this line. No named VariantStrIter usage was found in the reviewed app and core GTK/Wry stack sources. Upgrading to the fixed glib line requires GTK ecosystem compatibility review. |
| Tao 0.34.8 | Linux X11 startup advisory remains relevant when the display cannot be opened. No compatible fixed patch is identified for the Dioxus 0.7.10 dependency line. No arbitrary major upgrade or trigger test was performed. |

The npm OSV lookup returned no matches for the bundled version markers ArtPlayer 5.4.0 and hls.js 1.7.3. This does not certify local modifications or prove source provenance. The installed GNOME Platform 50 commit is `c82961acd1b26075a73bb98ccffcbee2f6d7ce52bbd0888bdf616b0b073e06a0`; it reports FFmpeg 7.1.3, GStreamer 1.26.11 and previously measured WebKitGTK 2.54.4. Local inspection confirms h264parse and tsdemux are installed from gst-plugins-bad 1.26.11. Their upstream advisories list fixes in 1.28.10. Runtime backport status has not been established, so this is a release gate for processing untrusted media. Version strings alone cannot prove missing patches. The recommended next step is to verify the SDK/runtime patch provenance or use a patched compatible runtime. No crafted media was processed. [H.264 advisory](https://gstreamer.freedesktop.org/security/sa-2026-0110.html), [MPEG-TS advisory](https://gstreamer.freedesktop.org/security/sa-2026-0102.html), [FFmpeg security tracker](https://www.ffmpeg.org/security.html).

The installed and currently published Flathub GNOME 50 runtime commits match. The local runtime manifest lists gst-plugins-bad at upstream 1.26.11 commit e6ee9e63e033b9c8e343ba0bdfa7590ef81449ee and only a libav codec-cache patch for that module. Neither reviewed advisory fix is listed. The selected module source records are saved in flatpak-dependency-facc1e1/runtime-media-provenance.json. A verified patched runtime is still required for release on untrusted media.

The official GNOME 50 runtime checked on Flathub still resolves to the same unqualified commit. The minimally invasive delivery path is an upstream signed stable runtime update that lists the needed GStreamer fixes or verifiable security backports, followed by isolated playback regression. No verified compatible replacement was established in this iteration. Keep the current bundle QA-only for owned media.

## LAN remote pairing and revocation

The QR link is the pairing credential. The browser presents the same random bearer token using the existing HTTP path format. Linux now offers an explicit stop-and-revoke action that removes the saved token under the service lock and stops the server. On next start, the existing token creation path generates a fresh link. Ordinary Stop still preserves existing pairing. No password, URL format change or per-command check was added. The existing per-user token file and queue limit of 64 remain. A short PIN layered over the same HTTP link would not provide confidentiality, so the dialog instead labels the trusted Wi-Fi requirement and the protocol's transport limitation.

On separate loopback runs of 15 ordinary authenticated commands, HTTP response RTT was 7.03/21.07/35.05 ms (min/median/max) before and 7.06/21.07/35.08 ms after. This is enqueue acknowledgment only. The existing UI drains commands on a 350 ms cadence and was not part of this measurement. Six remote-control tests passed, including credential removal, owner-only file permissions, bounded queue and existing function-level authorization. Mobile clients and physical LAN latency were outside the test.

## Release CI action provenance

Resolved the seven referenced public GitHub Action refs against their upstream repositories, then pinned both workflows to the resulting full commit SHAs. Kept the prior release labels in comments. The pinned Rust action manifest keeps stable as its default toolchain. Reduced release workflow defaults from contents:write to contents:read; the publishing job retains write, and the download-center update job already has its separate write permission. Reproducible workflow parsing confirmed pins and write scope, and 17 local download-center tests passed. No workflow ran on GitHub, no push occurred, and mutable runner images, toolchain channels and downloads remain separate provenance boundaries.

## Release gates and renderer compatibility

Confirmed actual socket availability in the current QA Flatpak. The default launch receives Wayland but no DISPLAY. A one-launch override with Wayland disabled and X11 requested receives DISPLAY but no Wayland. The current manifest deliberately grants fallback-x11 only when Wayland is unavailable. Automatically forcing XWayland from inside that sandbox could leave a normal Wayland launch without a usable display. Granting X11 to every Wayland launch would broaden permissions. Keep the explicit per-run XWayland compatibility mode, no permanent socket override. [Flatpak permission reference](https://docs.flatpak.org/en/latest/sandbox-permissions.html).

The compatible GStreamer delivery path remains a signed stable GNOME runtime update from its maintainers or a verifiable ABI-compatible backport in the runtime. Freedesktop SDK's published procedure constrains security updates to supported stable lines and requires ABI compatibility. No official patched GNOME 50 runtime was established. An app-local mix of rebuilt plugins and installed libraries lacks a supported provenance and compatibility check here. Native Wayland frame ordering and the runtime media advisories remain release gates. [Freedesktop SDK security maintenance](https://freedesktop-sdk.gitlab.io/documentation/wiki/Fixing-CVEs.html).

The consolidated QA package exercised the Linux remote revoke action via the real player interface on a loopback-only virtual display. Authenticated controls worked before revoke; the saved token was removed and the listening port rejected connections afterward. No test credentials are in the handoff.
