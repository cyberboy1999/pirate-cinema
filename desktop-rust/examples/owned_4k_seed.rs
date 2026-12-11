//! Local-only fixture seeder and tracker for live ArtPlayer validation.
use librqbit::{
    AddTorrent, AddTorrentOptions, CreateTorrentOptions, ListenerOptions, Session, SessionOptions,
};
use std::{
    io::{Read, Write},
    net::TcpListener,
    path::PathBuf,
    time::Duration,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let file = PathBuf::from(std::env::args().nth(1).ok_or("Pass owned fixture file")?);
    tokio::runtime::Runtime::new()?.block_on(async {
        let session = Session::new_with_opts(
            file.parent().unwrap().to_owned(),
            SessionOptions {
                listen: Some(ListenerOptions {
                    listen_addr: "127.0.0.1:0".parse()?,
                    ipv4_only: true,
                    ..Default::default()
                }),
                dht: None,
                persistence: None,
                ..Default::default()
            },
        )
        .await?;
        let port = session.listen_addr().ok_or("No peer listener")?.port();
        let tracker = TcpListener::bind("127.0.0.1:0")?;
        let announce = format!("http://127.0.0.1:{}/announce", tracker.local_addr()?.port());
        std::thread::spawn(move || {
            for mut stream in tracker.incoming().flatten() {
                let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
                let mut request = [0; 4096];
                let _ = stream.read(&mut request);
                let mut body = b"d8:intervali5e5:peers6:".to_vec();
                body.extend([127, 0, 0, 1, (port >> 8) as u8, port as u8]);
                body.push(b'e');
                let header = format!(
                    "HTTP/1.1 200 OK
Content-Length: {}
Connection: close

",
                    body.len()
                );
                let _ = stream.write_all(header.as_bytes());
                let _ = stream.write_all(&body);
            }
        });
        let spawner = librqbit::spawn_utils::BlockingSpawner::new(1);
        let created = librqbit::create_torrent(
            &file,
            CreateTorrentOptions {
                trackers: vec![announce.clone()],
                ..Default::default()
            },
            &spawner,
        )
        .await?;
        let bytes = created.as_bytes()?;
        let hash = librqbit::torrent_from_bytes(&bytes)?.info_hash.as_string();
        let handle = session
            .add_torrent(
                AddTorrent::TorrentFileBytes(bytes),
                Some(AddTorrentOptions {
                    overwrite: true,
                    disable_trackers: true,
                    ..Default::default()
                }),
            )
            .await?
            .into_handle()
            .ok_or("No seed handle")?;
        tokio::time::timeout(Duration::from_secs(30), handle.wait_until_completed()).await??;
        println!("READY magnet:?xt=urn:btih:{hash}&dn=Local.Test.2160p&tr={announce}");
        tokio::time::sleep(Duration::from_secs(1200)).await;
        session.stop().await;
        Ok::<(), Box<dyn std::error::Error>>(())
    })
}
