//! Owned loopback SOCKS fixtures: no external DNS, tracker, or media requests.
use super::{AnnounceEvent, Announcement, Tracker, TrackerClient, TrackerEntry};
use crate::peer::PeerId;
use crate::proxy_transport::{Socks5Destination, Socks5Endpoint};
use crate::InfoHash;
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr};
use std::str::FromStr;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio::sync::oneshot;
use tokio::time::timeout;
use url::Url;

const LIMIT: Duration = Duration::from_secs(8);
const TRACKER_PORT: u16 = 12345;
const TRACKER_IP: Ipv4Addr = Ipv4Addr::new(192, 0, 2, 20);

fn announcement() -> Announcement {
    Announcement {
        info_hash: InfoHash::from_str("0123456789abcdef0123456789abcdef01234567").unwrap(),
        peer_id: PeerId::new(),
        peer_port: 6881,
        event: AnnounceEvent::Started,
        bytes_completed: 0,
        bytes_remaining: 1024,
    }
}

async fn read_socks_request(stream: &mut TcpStream, command: u8) -> Socks5Destination {
    assert_eq!(stream.read_u8().await.unwrap(), 5);
    let mut methods = vec![0; stream.read_u8().await.unwrap() as usize];
    stream.read_exact(&mut methods).await.unwrap();
    assert!(methods.contains(&0));
    stream.write_all(&[5, 0]).await.unwrap();
    let mut header = [0; 4];
    stream.read_exact(&mut header).await.unwrap();
    assert_eq!(header[..3], [5, command, 0]);
    match header[3] {
        1 => {
            let mut address = [0; 4];
            stream.read_exact(&mut address).await.unwrap();
            Socks5Destination::Socket(
                (Ipv4Addr::from(address), stream.read_u16().await.unwrap()).into(),
            )
        }
        3 => {
            let mut domain = vec![0; stream.read_u8().await.unwrap() as usize];
            stream.read_exact(&mut domain).await.unwrap();
            Socks5Destination::Domain(
                String::from_utf8(domain).unwrap(),
                stream.read_u16().await.unwrap(),
            )
        }
        4 => {
            let mut address = [0; 16];
            stream.read_exact(&mut address).await.unwrap();
            Socks5Destination::Socket(
                (Ipv6Addr::from(address), stream.read_u16().await.unwrap()).into(),
            )
        }
        other => panic!("unexpected SOCKS address type {other}"),
    }
}

async fn accept_socks(stream: &mut TcpStream, port: u16) {
    let mut reply = vec![5, 0, 0, 1, 127, 0, 0, 1];
    reply.extend(port.to_be_bytes());
    stream.write_all(&reply).await.unwrap();
}

async fn read_http_headers(stream: &mut TcpStream) -> String {
    let mut request = Vec::new();
    while !request.ends_with(b"\r\n\r\n") {
        assert!(request.len() < 16 * 1024);
        request.push(stream.read_u8().await.unwrap());
    }
    String::from_utf8(request).unwrap()
}

#[tokio::test]
async fn strict_http_tracker_remote_dns_and_redirect() {
    let proxy = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = Socks5Endpoint::new(proxy.local_addr().unwrap()).unwrap();
    let fixture = tokio::spawn(async move {
        let (mut stream, _) = proxy.accept().await.unwrap();
        assert_eq!(
            read_socks_request(&mut stream, 1).await,
            Socks5Destination::Domain("announce.invalid".into(), 80)
        );
        accept_socks(&mut stream, 80).await;
        assert!(read_http_headers(&mut stream)
            .await
            .starts_with("GET /announce?"));
        stream.write_all(b"HTTP/1.1 302 Found\r\nLocation: http://redirect.invalid/next\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await.unwrap();
        drop(stream);

        let (mut stream, _) = proxy.accept().await.unwrap();
        assert_eq!(
            read_socks_request(&mut stream, 1).await,
            Socks5Destination::Domain("redirect.invalid".into(), 80)
        );
        accept_socks(&mut stream, 80).await;
        assert!(read_http_headers(&mut stream)
            .await
            .starts_with("GET /next "));
        let body = b"d8:intervali120e5:peers0:e";
        stream
            .write_all(
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                )
                .as_bytes(),
            )
            .await
            .unwrap();
        stream.write_all(body).await.unwrap();
    });

    // Enter through TrackerClient, the session's actual constructor and
    // asynchronous builder, so missing propagation of the route fails here.
    let manager = TrackerClient::new_with_proxy(Duration::from_secs(3), Some(endpoint));
    let handle = manager
        .add_tracker_entry(TrackerEntry {
            tier: 0,
            url: Url::parse("http://announce.invalid/announce").unwrap(),
        })
        .await
        .unwrap();
    let tracker = timeout(LIMIT, async {
        loop {
            if let Some(tracker) = manager.get(&handle).await {
                break tracker;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    let result = timeout(LIMIT, tracker.announce(announcement()))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(result.interval_seconds, 120);
    assert!(result.peers.is_empty());
    timeout(LIMIT, fixture).await.unwrap().unwrap();
    manager.close();
}

async fn udp_request(relay: &UdpSocket, buffer: &mut [u8], pinned: bool) -> (SocketAddr, usize) {
    let (size, client) = relay.recv_from(buffer).await.unwrap();
    let offset = if pinned {
        assert_eq!(&buffer[..4], &[0, 0, 0, 1]);
        assert_eq!(&buffer[4..8], &TRACKER_IP.octets());
        assert_eq!(
            u16::from_be_bytes(buffer[8..10].try_into().unwrap()),
            TRACKER_PORT
        );
        10
    } else {
        assert_eq!(&buffer[..4], &[0, 0, 0, 3]);
        let host_len = buffer[4] as usize;
        assert_eq!(&buffer[5..5 + host_len], b"udp-tracker.invalid");
        assert_eq!(
            u16::from_be_bytes(buffer[5 + host_len..7 + host_len].try_into().unwrap()),
            TRACKER_PORT
        );
        7 + host_len
    };
    assert!(size >= offset + 16);
    (client, offset)
}

async fn udp_response(
    relay: &UdpSocket,
    client: SocketAddr,
    ip: Ipv4Addr,
    port: u16,
    action: u32,
    transaction: u32,
    payload: &[u8],
) {
    let mut packet = vec![0, 0, 0, 1];
    packet.extend(ip.octets());
    packet.extend(port.to_be_bytes());
    packet.extend(action.to_be_bytes());
    packet.extend(transaction.to_be_bytes());
    packet.extend(payload);
    relay.send_to(&packet, client).await.unwrap();
}

#[tokio::test]
async fn strict_udp_tracker_domain_pin_and_reconnect() {
    let proxy = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = Socks5Endpoint::new(proxy.local_addr().unwrap()).unwrap();
    let (disconnect, disconnect_requested) = oneshot::channel::<()>();
    let (disconnected, disconnect_done) = oneshot::channel::<()>();
    let fixture = tokio::spawn(async move {
        let mut disconnect_requested = Some(disconnect_requested);
        let mut disconnected = Some(disconnected);
        for round in 0..2u64 {
            let relay = UdpSocket::bind("127.0.0.1:0").await.unwrap();
            let (mut control, _) = proxy.accept().await.unwrap();
            let client_addr = read_socks_request(&mut control, 3).await;
            assert!(matches!(client_addr, Socks5Destination::Socket(a) if a.ip().is_loopback()));
            accept_socks(&mut control, relay.local_addr().unwrap().port()).await;
            let mut packet = vec![0; 4096];
            let (client, offset) = udp_request(&relay, &mut packet, false).await;
            assert_eq!(
                u64::from_be_bytes(packet[offset..offset + 8].try_into().unwrap()),
                0x41727101980
            );
            assert_eq!(&packet[offset + 8..offset + 12], &[0; 4]);
            let tx = u32::from_be_bytes(packet[offset + 12..offset + 16].try_into().unwrap());
            let conn_id = 1234 + round;
            // A wrong source port and late transaction must not seed the session.
            udp_response(
                &relay,
                client,
                TRACKER_IP,
                TRACKER_PORT + 1,
                0,
                tx,
                &9999u64.to_be_bytes(),
            )
            .await;
            udp_response(
                &relay,
                client,
                TRACKER_IP,
                TRACKER_PORT,
                0,
                tx.wrapping_add(1),
                &9999u64.to_be_bytes(),
            )
            .await;
            udp_response(
                &relay,
                client,
                TRACKER_IP,
                TRACKER_PORT,
                0,
                tx,
                &conn_id.to_be_bytes(),
            )
            .await;

            let (client, offset) = udp_request(&relay, &mut packet, true).await;
            assert_eq!(
                u64::from_be_bytes(packet[offset..offset + 8].try_into().unwrap()),
                conn_id
            );
            let action = u32::from_be_bytes(packet[offset + 8..offset + 12].try_into().unwrap());
            let tx = u32::from_be_bytes(packet[offset + 12..offset + 16].try_into().unwrap());
            if round == 0 {
                assert_eq!(action, 1);
                let mut payload = vec![];
                payload.extend(120u32.to_be_bytes());
                payload.extend(2u32.to_be_bytes());
                payload.extend(3u32.to_be_bytes());
                payload.extend([192, 0, 2, 55]);
                payload.extend(6881u16.to_be_bytes());
                // Source IP must equal the Connect response source, even
                // where a remote DNS name rather than an IP was requested.
                let mut wrong = payload.clone();
                wrong[15] = 56;
                udp_response(
                    &relay,
                    client,
                    Ipv4Addr::new(192, 0, 2, 21),
                    TRACKER_PORT,
                    1,
                    tx,
                    &wrong,
                )
                .await;
                udp_response(&relay, client, TRACKER_IP, TRACKER_PORT, 1, tx, &payload).await;
                disconnect_requested.take().unwrap().await.unwrap();
                drop(control);
                disconnected.take().unwrap().send(()).unwrap();
            } else {
                assert_eq!(action, 2);
                let mut payload = Vec::new();
                payload.extend(3u32.to_be_bytes());
                payload.extend(4u32.to_be_bytes());
                payload.extend(2u32.to_be_bytes());
                udp_response(&relay, client, TRACKER_IP, TRACKER_PORT, 2, tx, &payload).await;
                // Keep the UDP association alive until the response is read.
                let _ = timeout(Duration::from_secs(1), control.read_u8()).await;
            }
        }
    });
    let tracker = timeout(
        LIMIT,
        Tracker::builder()
            .url(Url::parse(&format!("udp://udp-tracker.invalid:{TRACKER_PORT}")).unwrap())
            .proxy(Some(endpoint))
            .build(),
    )
    .await
    .unwrap()
    .unwrap();
    let response = timeout(LIMIT, tracker.announce(announcement()))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(response.seeders, 3);
    assert_eq!(
        response.peers,
        vec!["192.0.2.55:6881".parse::<SocketAddr>().unwrap()]
    );
    disconnect.send(()).unwrap();
    timeout(LIMIT, disconnect_done).await.unwrap().unwrap();
    tokio::time::sleep(Duration::from_millis(50)).await;
    let hashes = [announcement().info_hash];
    let response = match timeout(LIMIT, tracker.scrape(&hashes)).await.unwrap() {
        Ok(result) => result,
        // A control EOF can race the first post-disconnect exchange. The
        // next call must renegotiate rather than reuse an invalid BEP15 ID.
        Err(_) => timeout(LIMIT, tracker.scrape(&hashes))
            .await
            .unwrap()
            .unwrap(),
    };
    assert_eq!(response.files[&hashes[0]].complete, 3);
    assert_eq!(response.files[&hashes[0]].downloaded, 4);
    tracker.close().await;
    timeout(LIMIT, fixture).await.unwrap().unwrap();
}

#[tokio::test]
async fn strict_tracker_dead_proxy_never_reaches_direct_http_or_udp() {
    let unavailable = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = Socks5Endpoint::new(unavailable.local_addr().unwrap()).unwrap();
    // A listener that accepts no negotiations proves failure without racing
    // another process reusing a freed local port.
    let direct_http = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let direct_udp = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let http = Tracker::new_with_proxy(
        Url::parse(&format!(
            "http://{}/announce",
            direct_http.local_addr().unwrap()
        ))
        .unwrap(),
        0,
        120,
        Some(endpoint),
    )
    .await
    .unwrap();
    assert!(timeout(LIMIT, http.announce(announcement()))
        .await
        .unwrap()
        .is_err());
    let udp = timeout(
        LIMIT,
        Tracker::new_with_proxy(
            Url::parse(&format!("udp://{}", direct_udp.local_addr().unwrap())).unwrap(),
            0,
            120,
            Some(endpoint),
        ),
    )
    .await
    .unwrap();
    assert!(udp.is_err());
    let mut buffer = [0; 1024];
    assert!(timeout(Duration::from_millis(100), direct_http.accept())
        .await
        .is_err());
    assert!(timeout(
        Duration::from_millis(100),
        direct_udp.recv_from(&mut buffer)
    )
    .await
    .is_err());
}
