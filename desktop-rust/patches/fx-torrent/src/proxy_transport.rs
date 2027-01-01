//! Strict SOCKS5 transport for an explicitly selected local proxy. Never dials
//! the destination directly, resolves a destination hostname, or falls back.
use std::{
    io,
    net::{Ipv4Addr, Ipv6Addr, SocketAddr},
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpStream, UdpSocket},
    task::JoinHandle,
};
use tokio_util::sync::CancellationToken;

const MAX_DATAGRAM: usize = 65_507;
// Four SOCKS5 header bytes, max 255-byte name + length, and two-byte port.
pub const MAX_UDP_PAYLOAD: usize = MAX_DATAGRAM - 262;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Socks5Endpoint(SocketAddr);
impl Socks5Endpoint {
    /// A process-owned routing setting: only a local proxy can be selected.
    pub fn new(addr: SocketAddr) -> io::Result<Self> {
        if !addr.ip().is_loopback() || addr.port() == 0 {
            return Err(invalid(
                "SOCKS5 endpoint must be numeric loopback with a nonzero port",
            ));
        }
        Ok(Self(addr))
    }
    pub fn addr(self) -> SocketAddr {
        self.0
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Socks5Destination {
    Socket(SocketAddr),
    Domain(String, u16),
}

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}
fn malformed(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}
fn closed() -> io::Error {
    io::Error::new(
        io::ErrorKind::ConnectionAborted,
        "SOCKS5 UDP association closed",
    )
}
fn timed_out() -> io::Error {
    io::Error::new(io::ErrorKind::TimedOut, "SOCKS5 handshake timed out")
}

fn valid_domain(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 255
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
}

fn encode_address(dst: &Socks5Destination, out: &mut Vec<u8>) -> io::Result<()> {
    let port = match dst {
        Socks5Destination::Socket(SocketAddr::V4(addr)) => {
            out.push(1);
            out.extend_from_slice(&addr.ip().octets());
            addr.port()
        }
        Socks5Destination::Socket(SocketAddr::V6(addr)) => {
            if addr.scope_id() != 0 {
                return Err(invalid("SOCKS5 does not support scoped IPv6 destinations"));
            }
            out.push(4);
            out.extend_from_slice(&addr.ip().octets());
            addr.port()
        }
        Socks5Destination::Domain(name, port) => {
            if !valid_domain(name) {
                return Err(invalid("invalid SOCKS5 hostname"));
            }
            out.extend_from_slice(&[3, name.len() as u8]);
            out.extend_from_slice(name.as_bytes());
            *port
        }
    };
    if port == 0 {
        return Err(invalid("SOCKS5 destination port must be nonzero"));
    }
    out.extend_from_slice(&port.to_be_bytes());
    Ok(())
}

/// Parse one SOCKS address from a bounded slice, rejecting partial messages.
fn decode_address(bytes: &[u8]) -> io::Result<(Socks5Destination, usize)> {
    let atyp = *bytes
        .first()
        .ok_or_else(|| malformed("missing SOCKS5 address type"))?;
    let addr_len = match atyp {
        1 => 4,
        4 => 16,
        3 => {
            1 + usize::from(
                *bytes
                    .get(1)
                    .ok_or_else(|| malformed("missing SOCKS5 hostname length"))?,
            )
        }
        _ => return Err(malformed("unknown SOCKS5 address type")),
    };
    let end = 1 + addr_len;
    let address = bytes
        .get(1..end)
        .ok_or_else(|| malformed("truncated SOCKS5 address"))?;
    let port = u16::from_be_bytes(
        bytes
            .get(end..end + 2)
            .ok_or_else(|| malformed("truncated SOCKS5 port"))?
            .try_into()
            .unwrap(),
    );
    let dst = match atyp {
        1 => Socks5Destination::Socket(
            (Ipv4Addr::from(<[u8; 4]>::try_from(address).unwrap()), port).into(),
        ),
        4 => Socks5Destination::Socket(
            (Ipv6Addr::from(<[u8; 16]>::try_from(address).unwrap()), port).into(),
        ),
        3 => {
            let name = std::str::from_utf8(&address[1..])
                .map_err(|_| malformed("invalid SOCKS5 hostname"))?;
            if !valid_domain(name) {
                return Err(malformed("invalid SOCKS5 hostname"));
            }
            Socks5Destination::Domain(name.to_owned(), port)
        }
        _ => unreachable!(),
    };
    Ok((dst, end + 2))
}

async fn negotiate(
    endpoint: Socks5Endpoint,
    command: u8,
    dst: Socks5Destination,
) -> io::Result<(TcpStream, Socks5Destination)> {
    // Validate before opening a socket. Only the local SOCKS endpoint is dialed.
    let mut request = vec![5, command, 0];
    encode_address(&dst, &mut request)?;
    let mut stream = TcpStream::connect(endpoint.addr()).await?;
    stream.set_nodelay(true)?;
    stream.write_all(&[5, 1, 0]).await?;
    let mut greeting = [0; 2];
    stream.read_exact(&mut greeting).await?;
    if greeting != [5, 0] {
        return Err(malformed("SOCKS5 proxy did not accept no authentication"));
    }
    stream.write_all(&request).await?;
    let mut header = [0; 4];
    stream.read_exact(&mut header).await?;
    if header[0] != 5 || header[2] != 0 {
        return Err(malformed("invalid SOCKS5 reply"));
    }
    if header[1] != 0 {
        return Err(io::Error::new(
            io::ErrorKind::ConnectionRefused,
            format!("SOCKS5 request refused (code {})", header[1]),
        ));
    }
    let mut address = vec![header[3]];
    let len = match header[3] {
        1 => 4,
        4 => 16,
        3 => {
            let n = stream.read_u8().await?;
            address.push(n);
            usize::from(n)
        }
        _ => return Err(malformed("unknown SOCKS5 reply address type")),
    };
    let start = address.len();
    address.resize(start + len + 2, 0);
    stream.read_exact(&mut address[start..]).await?;
    let (bound, _) = decode_address(&address)?;
    Ok((stream, bound))
}

/// Connect through SOCKS5, with a single deadline covering TCP dial + handshake.
/// Domain destinations are passed to the proxy without local DNS resolution.
pub async fn connect_tcp(
    endpoint: Socks5Endpoint,
    destination: Socks5Destination,
    timeout: Duration,
) -> io::Result<TcpStream> {
    let (stream, _) = tokio::time::timeout(timeout, negotiate(endpoint, 1, destination))
        .await
        .map_err(|_| timed_out())??;
    Ok(stream)
}

/// A connected UDP relay with the required TCP control connection held until
/// drop. Its socket only addresses the verified local relay; a relay cannot
/// redirect the application to an external UDP endpoint.
pub struct Socks5Udp {
    socket: UdpSocket,
    cancellation: CancellationToken,
    control: JoinHandle<()>,
}

impl std::fmt::Debug for Socks5Udp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Socks5Udp")
            .field("closed", &self.is_closed())
            .finish_non_exhaustive()
    }
}

fn relay_address(endpoint: Socks5Endpoint, bound: Socks5Destination) -> io::Result<SocketAddr> {
    let proxy_ip = endpoint.addr().ip();
    let relay = match bound {
        Socks5Destination::Socket(addr) => {
            if addr.ip().is_unspecified() {
                SocketAddr::new(proxy_ip, addr.port())
            } else {
                addr
            }
        }
        Socks5Destination::Domain(name, port) if name.eq_ignore_ascii_case("localhost") => {
            SocketAddr::new(proxy_ip, port)
        }
        _ => {
            return Err(malformed(
                "SOCKS5 UDP relay must be a local numeric address",
            ))
        }
    };
    if !relay.ip().is_loopback()
        || relay.port() == 0
        || relay.is_ipv4() != endpoint.addr().is_ipv4()
    {
        return Err(malformed("invalid SOCKS5 UDP relay address"));
    }
    Ok(relay)
}

impl Socks5Udp {
    pub async fn associate(endpoint: Socks5Endpoint, timeout: Duration) -> io::Result<Self> {
        tokio::time::timeout(timeout, async {
            // Bind before ASSOCIATE so the proxy can validate the actual client.
            let local = SocketAddr::new(endpoint.addr().ip(), 0);
            let socket = UdpSocket::bind(local).await?;
            let (mut stream, bound) =
                negotiate(endpoint, 3, Socks5Destination::Socket(socket.local_addr()?)).await?;
            let relay = relay_address(endpoint, bound)?;
            socket.connect(relay).await?;
            let cancellation = CancellationToken::new();
            let token = cancellation.clone();
            let control = tokio::spawn(async move {
                // No further bytes are valid after UDP ASSOCIATE. EOF, data, or
                // error all terminate the association and every pending receive.
                let mut unexpected = [0];
                tokio::select! { biased;
                    _ = token.cancelled() => {},
                    _ = stream.read(&mut unexpected) => {},
                }
                token.cancel();
            });
            Ok(Self {
                socket,
                cancellation,
                control,
            })
        })
        .await
        .map_err(|_| timed_out())?
    }

    pub fn local_addr(&self) -> io::Result<SocketAddr> {
        self.socket.local_addr()
    }
    pub fn is_closed(&self) -> bool {
        self.cancellation.is_cancelled()
    }

    pub async fn send_to(&self, bytes: &[u8], destination: Socks5Destination) -> io::Result<usize> {
        if self.is_closed() {
            return Err(closed());
        }
        if bytes.len() > MAX_UDP_PAYLOAD {
            return Err(invalid("SOCKS5 UDP payload too large"));
        }
        let mut packet = vec![0, 0, 0];
        encode_address(&destination, &mut packet)?;
        packet.extend_from_slice(bytes);
        let n = tokio::select! { biased;
            _ = self.cancellation.cancelled() => return Err(closed()),
            n = self.socket.send(&packet) => n?,
        };
        if n != packet.len() {
            return Err(io::Error::new(
                io::ErrorKind::WriteZero,
                "short SOCKS5 UDP send",
            ));
        }
        Ok(bytes.len())
    }

    pub async fn recv_from(&self, buffer: &mut [u8]) -> io::Result<(usize, Socks5Destination)> {
        if self.is_closed() {
            return Err(closed());
        }
        // Connected UDP sockets admit only the relay address. Read one full
        // bounded datagram, never silently deliver a truncated payload.
        let mut packet = vec![0; MAX_DATAGRAM + 1];
        let n = tokio::select! { biased;
            _ = self.cancellation.cancelled() => return Err(closed()),
            n = self.socket.recv(&mut packet) => n?,
        };
        if n > MAX_DATAGRAM || packet.get(..3) != Some(&[0, 0, 0]) || n < 4 {
            return Err(malformed("invalid or fragmented SOCKS5 UDP datagram"));
        }
        let (source, used) = decode_address(&packet[3..n])?;
        let source_port = match &source {
            Socks5Destination::Socket(s) => s.port(),
            Socks5Destination::Domain(_, p) => *p,
        };
        if source_port == 0 {
            return Err(malformed("invalid SOCKS5 UDP source port"));
        }
        let payload = &packet[3 + used..n];
        if payload.len() > MAX_UDP_PAYLOAD || payload.len() > buffer.len() {
            return Err(malformed("SOCKS5 UDP payload exceeds receive buffer"));
        }
        buffer[..payload.len()].copy_from_slice(payload);
        Ok((payload.len(), source))
    }
}

impl Drop for Socks5Udp {
    fn drop(&mut self) {
        self.cancellation.cancel();
        self.control.abort();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::TcpListener;
    const WAIT: Duration = Duration::from_secs(3);

    async fn handshake_fixture(stream: &mut TcpStream, command: u8) -> Socks5Destination {
        let mut greeting = [0; 3];
        stream.read_exact(&mut greeting).await.unwrap();
        assert_eq!(greeting, [5, 1, 0]);
        stream.write_all(&[5, 0]).await.unwrap();
        let mut header = [0; 4];
        stream.read_exact(&mut header).await.unwrap();
        assert_eq!(header[..3], [5, command, 0]);
        let mut address = vec![header[3]];
        let len = match header[3] {
            1 => 4,
            4 => 16,
            3 => {
                let n = stream.read_u8().await.unwrap();
                address.push(n);
                usize::from(n)
            }
            _ => panic!("bad fixture address"),
        };
        let start = address.len();
        address.resize(start + len + 2, 0);
        stream.read_exact(&mut address[start..]).await.unwrap();
        decode_address(&address).unwrap().0
    }

    async fn reply(stream: &mut TcpStream, command_reply: u8, relay: SocketAddr) {
        let mut message = vec![5, command_reply, 0];
        encode_address(&Socks5Destination::Socket(relay), &mut message).unwrap();
        stream.write_all(&message).await.unwrap();
    }

    #[test]
    fn validates_local_route_and_wire_addresses() {
        for addr in [
            "127.0.0.1:0",
            "0.0.0.0:1",
            "192.0.2.1:123",
            "[2001:db8::1]:123",
        ] {
            assert!(Socks5Endpoint::new(addr.parse().unwrap()).is_err());
        }
        assert!(Socks5Endpoint::new("[::1]:123".parse().unwrap()).is_ok());
        let endpoint = Socks5Endpoint::new("127.0.0.1:123".parse().unwrap()).unwrap();
        assert_eq!(
            relay_address(
                endpoint,
                Socks5Destination::Socket("0.0.0.0:445".parse().unwrap())
            )
            .unwrap(),
            "127.0.0.1:445".parse().unwrap()
        );
        assert!(relay_address(
            endpoint,
            Socks5Destination::Socket("192.0.2.2:456".parse().unwrap())
        )
        .is_err());
        assert!(relay_address(
            endpoint,
            Socks5Destination::Domain("not-loopback.invalid".into(), 5)
        )
        .is_err());
        for target in [
            Socks5Destination::Socket("192.0.2.2:8".parse().unwrap()),
            Socks5Destination::Socket("[2001:db8::2]:8".parse().unwrap()),
            Socks5Destination::Domain("owned-fixture.invalid".into(), 80),
        ] {
            let mut out = vec![];
            encode_address(&target, &mut out).unwrap();
            assert_eq!(decode_address(&out).unwrap(), (target, out.len()));
            for i in 0..out.len() {
                assert!(decode_address(&out[..i]).is_err());
            }
        }
        for target in [
            Socks5Destination::Domain("".into(), 1),
            Socks5Destination::Domain("bad/name".into(), 1),
            Socks5Destination::Domain("a".repeat(256), 1),
            Socks5Destination::Domain("valid.invalid".into(), 0),
        ] {
            assert!(encode_address(&target, &mut vec![]).is_err());
        }
    }

    #[tokio::test]
    async fn tcp_connect_domains_and_numeric_addresses_are_relayed_without_direct_resolution() {
        for target in [
            Socks5Destination::Domain("never-resolve.invalid".into(), 80),
            Socks5Destination::Socket("192.0.2.10:123".parse().unwrap()),
            Socks5Destination::Socket("[2001:db8::10]:123".parse().unwrap()),
        ] {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let endpoint = Socks5Endpoint::new(listener.local_addr().unwrap()).unwrap();
            let expected = target.clone();
            let server = tokio::spawn(async move {
                let (mut stream, _) = listener.accept().await.unwrap();
                assert_eq!(handshake_fixture(&mut stream, 1).await, expected);
                reply(&mut stream, 0, "127.0.0.1:123".parse().unwrap()).await;
                let mut bytes = [0; 5];
                stream.read_exact(&mut bytes).await.unwrap();
                assert_eq!(&bytes, b"owned");
                stream.write_all(&bytes).await.unwrap();
            });
            let mut stream = connect_tcp(endpoint, target, WAIT).await.unwrap();
            stream.write_all(b"owned").await.unwrap();
            let mut bytes = [0; 5];
            tokio::time::timeout(WAIT, stream.read_exact(&mut bytes))
                .await
                .unwrap()
                .unwrap();
            assert_eq!(&bytes, b"owned");
            tokio::time::timeout(WAIT, server).await.unwrap().unwrap();
        }
    }

    #[tokio::test]
    async fn tcp_refusal_does_not_fall_back_to_direct_target() {
        let direct_trap = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let target = Socks5Destination::Socket(direct_trap.local_addr().unwrap());
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint = Socks5Endpoint::new(listener.local_addr().unwrap()).unwrap();
        let expected = target.clone();
        let server = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            assert_eq!(handshake_fixture(&mut stream, 1).await, expected);
            reply(&mut stream, 5, "127.0.0.1:1".parse().unwrap()).await;
        });
        assert_eq!(
            connect_tcp(endpoint, target, WAIT)
                .await
                .unwrap_err()
                .kind(),
            io::ErrorKind::ConnectionRefused
        );
        tokio::time::timeout(WAIT, server).await.unwrap().unwrap();
        assert!(
            tokio::time::timeout(Duration::from_millis(100), direct_trap.accept())
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn tcp_rejects_auth_truncation_and_handshake_timeout() {
        for fault in 0..3 {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let endpoint = Socks5Endpoint::new(listener.local_addr().unwrap()).unwrap();
            let server = tokio::spawn(async move {
                let (mut stream, _) = listener.accept().await.unwrap();
                if fault == 0 {
                    let mut bytes = [0; 3];
                    stream.read_exact(&mut bytes).await.unwrap();
                    stream.write_all(&[5, 2]).await.unwrap();
                } else if fault == 1 {
                    let _ = handshake_fixture(&mut stream, 1).await;
                    stream.write_all(&[5, 0, 0, 4, 0]).await.unwrap();
                } else {
                    tokio::time::sleep(Duration::from_secs(5)).await;
                }
            });
            let error = connect_tcp(
                endpoint,
                Socks5Destination::Domain("owned.invalid".into(), 80),
                Duration::from_millis(500),
            )
            .await
            .unwrap_err();
            assert_eq!(
                error.kind(),
                [
                    io::ErrorKind::InvalidData,
                    io::ErrorKind::UnexpectedEof,
                    io::ErrorKind::TimedOut
                ][fault]
            );
            server.abort();
        }
    }

    #[tokio::test]
    async fn udp_relay_echo_rejects_bad_packets_and_control_close_cancels_wait() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint = Socks5Endpoint::new(listener.local_addr().unwrap()).unwrap();
        let target = Socks5Destination::Domain("owned-fixture.invalid".into(), 53);
        let expected = target.clone();
        let (close_tx, close_rx) = tokio::sync::oneshot::channel();
        let server = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let announced = handshake_fixture(&mut stream, 3).await;
            let relay = UdpSocket::bind("127.0.0.1:0").await.unwrap();
            let port = relay.local_addr().unwrap().port();
            reply(
                &mut stream,
                0,
                SocketAddr::new(Ipv4Addr::UNSPECIFIED.into(), port),
            )
            .await;
            let mut request = [0; 512];
            let (n, from) = relay.recv_from(&mut request).await.unwrap();
            assert_eq!(announced, Socks5Destination::Socket(from));
            assert_eq!(&request[..3], &[0, 0, 0]);
            let (dst, used) = decode_address(&request[3..n]).unwrap();
            assert_eq!(dst, expected);
            assert_eq!(&request[3 + used..n], b"owned UDP");
            // A foreign source packet is filtered by the connected socket.
            let foreign = UdpSocket::bind("127.0.0.1:0").await.unwrap();
            foreign.send_to(&request[..n], from).await.unwrap();
            let mut bad = request[..n].to_vec();
            bad[2] = 1;
            relay.send_to(&bad, from).await.unwrap();
            relay.send_to(&[0, 0, 0, 4, 0], from).await.unwrap();
            relay.send_to(&request[..n], from).await.unwrap();
            relay.send_to(&request[..n], from).await.unwrap();
            let _ = close_rx.await;
            drop(stream);
        });
        let udp = Socks5Udp::associate(endpoint, WAIT).await.unwrap();
        assert!(!udp.is_closed());
        assert_eq!(udp.send_to(b"owned UDP", target.clone()).await.unwrap(), 9);
        let mut buffer = [0; 32];
        assert_eq!(
            tokio::time::timeout(WAIT, udp.recv_from(&mut buffer))
                .await
                .unwrap()
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidData
        );
        assert_eq!(
            tokio::time::timeout(WAIT, udp.recv_from(&mut buffer))
                .await
                .unwrap()
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidData
        );
        assert_eq!(
            tokio::time::timeout(WAIT, udp.recv_from(&mut buffer[..1]))
                .await
                .unwrap()
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidData
        );
        let (n, source) = tokio::time::timeout(WAIT, udp.recv_from(&mut buffer))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(source, target);
        assert_eq!(&buffer[..n], b"owned UDP");
        assert!(udp
            .send_to(&vec![0; MAX_UDP_PAYLOAD + 1], target.clone())
            .await
            .is_err());
        close_tx.send(()).unwrap();
        assert_eq!(
            tokio::time::timeout(WAIT, udp.recv_from(&mut buffer))
                .await
                .unwrap()
                .unwrap_err()
                .kind(),
            io::ErrorKind::ConnectionAborted
        );
        assert!(udp.is_closed());
        assert_eq!(
            udp.send_to(b"closed", target).await.unwrap_err().kind(),
            io::ErrorKind::ConnectionAborted
        );
        tokio::time::timeout(WAIT, server).await.unwrap().unwrap();
    }

    #[tokio::test]
    async fn udp_rejects_external_relay() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint = Socks5Endpoint::new(listener.local_addr().unwrap()).unwrap();
        let server = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            let _ = handshake_fixture(&mut stream, 3).await;
            reply(&mut stream, 0, "192.0.2.20:123".parse().unwrap()).await;
        });
        assert_eq!(
            Socks5Udp::associate(endpoint, WAIT)
                .await
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidData
        );
        tokio::time::timeout(WAIT, server).await.unwrap().unwrap();
    }
}
