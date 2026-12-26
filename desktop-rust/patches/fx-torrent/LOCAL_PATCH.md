Based on fx-torrent 0.10.3, Apache-2.0.
Upstream revision: 299078027d32c9fe4dac51f3635064b4048c9037.
The desktop manifest selects this directory with a Cargo path patch.

1. The upstream peer request scheduler sends at most 20 blocks per 1-second
   tick (320 KiB/s per peer). That throttles a six-peer loopback stream below
   the 4K fixture bitrate. Raise the per-tick send cap to 128 blocks while
   keeping the existing bounded request queue (`target_queue_len`, at most
   `MAX_TARGET_QUEUE_LEN` = 500 blocks) and the in-flight piece limit unchanged.
2. The torrent and peer main loops used `tokio::time::interval` with the
   default `Burst` missed-tick behavior. A slow torrent tick (for example
   piece-picker peer queries timing out at 250 ms each while data commands
   fill the channel) could immediately re-fire missed ticks back-to-back and
   starve `TorrentCommand` handling, delaying `has_bytes`/piece data by tens
   of seconds. Use `MissedTickBehavior::Delay` for the torrent operations tick
   and the peer tick so command handling always gets a turn between ticks.
3. Count completed pieces only among the pieces still wanted. Apply the
   in-flight cap to admission of new pieces while continuing outstanding
   pieces. Queue pick hints and TCP block requests without waiting on the
   other actor's mailbox. Clear outstanding requests when a peer closes,
   including requests still in its mailbox.
4. Decode inbound frames in wire order and bound the read queue to eight
   frames per peer. Cap frames at 64 KiB, which fits the bitfield for an
   eight-MiB v1 torrent, and handle zero-length keepalives normally. The
   torrent actor queue holds up to 256 commands. These finite queues fit
   within the desktop 32 MiB headroom at the 1536 MiB setting.
5. Collect one queue and availability snapshot per peer in parallel. The
   torrent actor waits at most 250 ms for the set of peer snapshots, instead
   of waiting for each of four commands for each peer. The periodic picker
   fills queues without a separate picker request after each received block.
6. Start sending requests when they are queued. Use a minimum target of
   16 blocks so initial transfer does not depend on two blocks at each
   one-second tick. Visit each queued block at most once per send pass, so
   a choked peer cannot spin on the same queued requests.
