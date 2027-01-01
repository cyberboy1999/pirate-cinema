# Experimental strict local SOCKS5 (Desktop candidate only)

This isolated candidate adds a separate, opt-in mode. The normal OS routing
(including TUN) remains the default. It neither edits system proxy settings nor
configures the local relay. It is not a released feature.

## Selection

Settings → General → Network route (experimental). Enter the numeric local
SOCKS5 endpoint, e.g. `127.0.0.1:2080`, or leave it empty for OS routing.
Save and fully exit/restart the application (exit from the tray too).
The route is immutable during a running process and is stored atomically in
`network-route.json` in the active app profile (not portable history backup).
A malformed existing selection fails closed; correct the file to the intended
endpoint before launching. The valid system selection is
`{"endpoint": null}`; this explicitly opts out of strict routing.

A compatible local proxy must support unauthenticated SOCKS5 CONNECT and UDP
ASSOCIATE. External proxy policies determine the relay's outbound route.
Neither switching modes nor selecting a SOCKS endpoint makes an external VPN
privacy guarantee. Strict mode does not silently dial peers or resolve their
hostnames directly. If a SOCKS association or DHT bootstrap fails, the app may
report a connection/metadata error instead of routing directly.

## Deliberate restrictions

- FX peer TCP is outbound-only; no incoming public peer acceptor or holepunch.
- Tracker HTTP follows the explicit SOCKS5h route, with direct target DNS denied;
  UDP tracker packets are encapsulated and checked for source/transaction.
- DHT uses SOCKS5 UDP and remote bootstrap DNS with numeric validated replies,
  read-only client mode. A closed TCP control channel stops UDP traffic.
- Disabled torrent webseeds are neither connected nor resolved.
- Native HTTP metadata uses the explicit SOCKS5h route, including redirects.
  Owned local FFmpeg/FX media and explicit local Torznab requests remain local.
- Remote WebView images are replaced by local poster/fallback art; unverified
  online video routes and the LAN remote are disabled in strict mode and the
  restriction is visible in settings. Normal mode retains existing behavior.

The source is being validated only against synthetic media and local owned
fixtures. Actual Windows GUI and real Throne combined-mode tests must be run
before considering the feature production-ready. No user system settings,
real torrent resources, stable release, or Download Center were modified.
