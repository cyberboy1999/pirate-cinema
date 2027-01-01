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

Full DHT/UDP tracker support requires unauthenticated SOCKS5 CONNECT and UDP
ASSOCIATE. External proxy policies determine the relay's outbound route.
Neither switching modes nor selecting a SOCKS endpoint makes an external VPN
privacy guarantee. Strict mode does not silently dial peers or resolve their
hostnames directly. If a SOCKS association or DHT bootstrap fails, the app reports the last DHT
attempt as unavailable and can continue through valid configured HTTP/HTTPS
or UDP trackers using **only the same selected proxy**. This is not a switch to
direct network routing. When no supported tracker is configured, metadata
resolution fails immediately with a diagnostic instead of waiting uselessly.
A failed UDP tracker still fails closed, while an independent proxied HTTPS
tracker can work. Tracker-only operation does not guarantee peer availability.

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

## DHT recovery regression

The previous candidate stopped the entire torrent on an unsuccessful strict
DHT bootstrap, even with configured trackers. This revision makes tracker
discovery independent of DHT availability, while retaining the same strict
proxy endpoint. Controlled metadata tests use an owned proxy, tracker and
peer with separate direct-connect traps. Two DHT failure cases are exercised:
SOCKS UDP ASSOCIATE refusal and a live UDP association with no bootstrap reply.
Trackerless/unsupported-tracker failure must remain actionable and direct
connections are prohibited.

On the actual Throne mixed listener in combined mode, four concurrent owned
numeric KRPC pings succeeded, while four owned localhost-domain KRPC pings
did not reach either IPv4 or IPv6 loopback fake node; the main TCP control
association remained open. This diagnoses the application dependency issue
and relay behavior in the fixture, not the availability of public DHT nodes
or any particular remote torrent.
