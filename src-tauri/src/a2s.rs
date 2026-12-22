use std::net::{ToSocketAddrs, UdpSocket};
use std::time::{Duration, Instant};

use crate::model::LiveServer;

const A2S_HEADER: [u8; 4] = [0xFF, 0xFF, 0xFF, 0xFF];
const A2S_INFO_REQUEST: &[u8] = b"\xFF\xFF\xFF\xFFTSource Engine Query\0";
const TYPE_CHALLENGE: u8 = 0x41; // 'A'
const TYPE_INFO: u8 = 0x49; // 'I'
const MAX_PACKET: usize = 2048;

fn info_request(challenge: Option<[u8; 4]>) -> Vec<u8> {
    let mut request = A2S_INFO_REQUEST.to_vec();
    if let Some(token) = challenge {
        request.extend_from_slice(&token);
    }
    request
}

struct Cursor<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.pos)
    }

    fn u8(&mut self) -> Result<u8, String> {
        let value = *self.data.get(self.pos).ok_or_else(|| "packet ended early".to_string())?;
        self.pos += 1;
        Ok(value)
    }

    fn u16(&mut self) -> Result<u16, String> {
        let bytes = [self.u8()?, self.u8()?];
        Ok(u16::from_le_bytes(bytes))
    }

    fn u64(&mut self) -> Result<u64, String> {
        let mut bytes = [0u8; 8];
        for b in &mut bytes {
            *b = self.u8()?;
        }
        Ok(u64::from_le_bytes(bytes))
    }

    fn cstr(&mut self, max_chars: usize) -> Result<String, String> {
        let rest = &self.data[self.pos..];
        let end = rest.iter().position(|b| *b == 0).ok_or_else(|| "unterminated string in packet".to_string())?;
        if end > 1024 {
            return Err("string in packet is too long".into());
        }
        let raw = &rest[..end];
        self.pos += end + 1;
        let text = String::from_utf8_lossy(raw);
        let mut out: String = text.trim().chars().take(max_chars).collect();
        if text.trim().chars().count() > max_chars {
            out.push('…');
        }
        Ok(out)
    }
}

/// Parses an A2S_INFO reply (`0xFF 0xFF 0xFF 0xFF 0x49 ...`).
/// Returns the parsed fields with `ping_ms` set to 0; the caller fills in latency.
pub fn parse_a2s_info(packet: &[u8]) -> Result<LiveServer, String> {
    if packet.len() < 6 {
        return Err("A2S reply is too short".into());
    }
    if packet[0..4] != A2S_HEADER {
        return Err("Reply is not a Source engine packet".into());
    }
    if packet[4] == TYPE_CHALLENGE {
        return Err("Server asked for a challenge instead of sending info".into());
    }
    if packet[4] != TYPE_INFO {
        return Err(format!("Unexpected A2S reply type 0x{:02x}", packet[4]));
    }
    let mut c = Cursor::new(&packet[5..]);
    let _protocol = c.u8()?;
    let name = c.cstr(200)?;
    let map = c.cstr(64)?;
    let _folder = c.cstr(64)?;
    let _game = c.cstr(256)?;
    let _app_id = c.u16()?;
    let players = c.u8()?;
    let max_players = c.u8()?;
    let bots = c.u8()?;
    let _server_type = c.u8()?;
    let _environment = c.u8()?;
    let _visibility = c.u8()?;
    let _vac = c.u8()?;

    let mut game_port = None;
    let mut keywords = None;
    if c.remaining() > 0 {
        let edf = c.u8()?;
        if edf & 0x80 != 0 {
            game_port = Some(c.u16()?);
        }
        if edf & 0x10 != 0 {
            let _steam_id = c.u64()?;
        }
        if edf & 0x40 != 0 {
            let _spectator_port = c.u16()?;
            let _spectator_name = c.cstr(200)?;
        }
        if edf & 0x20 != 0 {
            let kw = c.cstr(512)?;
            if !kw.is_empty() {
                keywords = Some(kw);
            }
        }
        if edf & 0x01 != 0 {
            let _game_id = c.u64()?;
        }
    }

    Ok(LiveServer {
        name,
        map,
        players,
        max_players,
        bots,
        ping_ms: 0,
        game_port,
        keywords,
    })
}

/// `Ok(Some(token))` for a challenge reply, `Ok(None)` for an info reply.
fn parse_challenge(packet: &[u8]) -> Result<Option<[u8; 4]>, String> {
    if packet.len() < 5 || packet[0..4] != A2S_HEADER {
        return Err("Reply is not a Source engine packet".into());
    }
    match packet[4] {
        TYPE_CHALLENGE => {
            if packet.len() < 9 {
                return Err("Challenge reply is too short".into());
            }
            Ok(Some([packet[5], packet[6], packet[7], packet[8]]))
        }
        TYPE_INFO => Ok(None),
        other => Err(format!("Unexpected A2S reply type 0x{other:02x}")),
    }
}

fn recv_reply(socket: &UdpSocket, buf: &mut [u8], timeout: Duration) -> Result<usize, String> {
    socket
        .set_read_timeout(Some(timeout))
        .map_err(|e| format!("Could not set query timeout: {e}"))?;
    match socket.recv(buf) {
        Ok(n) => Ok(n),
        Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {
            Err(format!("Server did not answer within {} ms", timeout.as_millis()))
        }
        Err(e) if e.kind() == std::io::ErrorKind::ConnectionRefused => {
            Err("Server refused the query (port unreachable)".into())
        }
        Err(e) => Err(format!("Could not read server reply: {e}")),
    }
}

/// Queries a DayZ server directly over UDP (A2S_INFO), handling the challenge
/// handshake servers have required since 2020. `timeout` bounds the whole query.
pub fn query_a2s(host: &str, port: u16, timeout: Duration) -> Result<LiveServer, String> {
    if timeout.is_zero() {
        return Err("Query timeout must be greater than zero".into());
    }
    let addr = (host, port)
        .to_socket_addrs()
        .map_err(|e| format!("Could not resolve {host}: {e}"))?
        .next()
        .ok_or_else(|| format!("Could not resolve {host}"))?;
    let bind_addr = if addr.is_ipv6() { "[::]:0" } else { "0.0.0.0:0" };
    let socket = UdpSocket::bind(bind_addr).map_err(|e| format!("Could not open UDP socket: {e}"))?;
    socket
        .connect(addr)
        .map_err(|e| format!("Could not reach {host}:{port}: {e}"))?;
    socket
        .set_write_timeout(Some(timeout))
        .map_err(|e| format!("Could not set query timeout: {e}"))?;

    let started = Instant::now();
    socket
        .send(&info_request(None))
        .map_err(|e| format!("Could not send server query: {e}"))?;

    let deadline = started + timeout;
    let remaining = || {
        deadline
            .saturating_duration_since(Instant::now())
            .max(Duration::from_millis(10))
    };

    let mut buf = [0u8; MAX_PACKET];
    let n = recv_reply(&socket, &mut buf, remaining())?;
    let mut elapsed = started.elapsed();
    if let Some(token) = parse_challenge(&buf[..n])? {
        socket
            .send(&info_request(Some(token)))
            .map_err(|e| format!("Could not send server query: {e}"))?;
        let n = recv_reply(&socket, &mut buf, remaining())?;
        elapsed = started.elapsed();
        if parse_challenge(&buf[..n])?.is_some() {
            return Err("Server kept requesting a new challenge".into());
        }
        let mut live = parse_a2s_info(&buf[..n])?;
        live.ping_ms = elapsed.as_millis().max(1) as u64;
        return Ok(live);
    }
    let mut live = parse_a2s_info(&buf[..n])?;
    live.ping_ms = elapsed.as_millis().max(1) as u64;
    Ok(live)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::UdpSocket as StdUdpSocket;
    use std::thread;

    fn push_cstr(out: &mut Vec<u8>, value: &str) {
        out.extend_from_slice(value.as_bytes());
        out.push(0);
    }

    fn info_packet(edf: bool) -> Vec<u8> {
        let mut p = vec![0xFF, 0xFF, 0xFF, 0xFF, TYPE_INFO, 0x11];
        push_cstr(&mut p, "EU Modded Server");
        push_cstr(&mut p, "chernarusplus");
        push_cstr(&mut p, "dayz");
        push_cstr(&mut p, "Description text with spaces");
        p.extend_from_slice(&0u16.to_le_bytes()); // app id arrives as 0 for DayZ
        p.push(37); // players
        p.push(60); // max
        p.push(0); // bots
        p.push(b'd'); // dedicated
        p.push(b'l'); // linux
        p.push(0); // visibility
        p.push(1); // vac
        if edf {
            p.push(0x80 | 0x20);
            p.extend_from_slice(&2402u16.to_le_bytes());
            push_cstr(&mut p, "battleye,no3rd,privHive,14:15");
        }
        p
    }

    #[test]
    fn parses_info_with_and_without_edf() {
        let live = parse_a2s_info(&info_packet(true)).unwrap();
        assert_eq!(live.name, "EU Modded Server");
        assert_eq!(live.map, "chernarusplus");
        assert_eq!(live.players, 37);
        assert_eq!(live.max_players, 60);
        assert_eq!(live.bots, 0);
        assert_eq!(live.game_port, Some(2402));
        assert_eq!(live.keywords.as_deref(), Some("battleye,no3rd,privHive,14:15"));

        let live = parse_a2s_info(&info_packet(false)).unwrap();
        assert_eq!(live.game_port, None);
        assert_eq!(live.keywords, None);
    }

    #[test]
    fn rejects_bad_or_truncated_packets() {
        assert!(parse_a2s_info(&[0xFF, 0xFF]).is_err());
        let packet = info_packet(true);
        assert!(parse_a2s_info(&packet[..10]).is_err());
        assert!(parse_a2s_info(&packet[..packet.len() - 5]).is_err());
        let mut wrong_header = packet.clone();
        wrong_header[0] = 0;
        assert!(parse_a2s_info(&wrong_header).is_err());
        assert!(parse_a2s_info(&[0xFF, 0xFF, 0xFF, 0xFF, TYPE_CHALLENGE, 1, 2, 3, 4]).is_err());
        let no_nul: Vec<u8> = vec![0xFF, 0xFF, 0xFF, 0xFF, TYPE_INFO, 0x11, b'a', b'b'];
        assert!(parse_a2s_info(&no_nul).is_err());
    }

    #[test]
    fn challenge_parsing() {
        assert_eq!(parse_challenge(&[0xFF, 0xFF, 0xFF, 0xFF, TYPE_CHALLENGE, 9, 8, 7, 6]).unwrap(), Some([9, 8, 7, 6]));
        assert_eq!(parse_challenge(&[0xFF, 0xFF, 0xFF, 0xFF, TYPE_INFO]).unwrap(), None);
        assert!(parse_challenge(&[0xFF, 0xFF, 0xFF, 0xFF, TYPE_CHALLENGE, 1]).is_err());
        assert!(parse_challenge(&[0, 0, 0, 0, TYPE_CHALLENGE, 1, 2, 3, 4]).is_err());
    }

    #[test]
    fn queries_mock_server_with_challenge_handshake() {
        let server = StdUdpSocket::bind("127.0.0.1:0").unwrap();
        let port = server.local_addr().unwrap().port();
        let handle = thread::spawn(move || {
            let mut buf = [0u8; 512];
            let (n, from) = server.recv_from(&mut buf).unwrap();
            assert_eq!(&buf[..n], info_request(None).as_slice());
            server.send_to(&[0xFF, 0xFF, 0xFF, 0xFF, TYPE_CHALLENGE, 1, 2, 3, 4], from).unwrap();
            let (n, from) = server.recv_from(&mut buf).unwrap();
            let mut expected = info_request(None);
            expected.extend_from_slice(&[1, 2, 3, 4]);
            assert_eq!(&buf[..n], expected.as_slice());
            server.send_to(&info_packet(true), from).unwrap();
        });
        let live = query_a2s("127.0.0.1", port, Duration::from_secs(2)).unwrap();
        handle.join().unwrap();
        assert_eq!(live.name, "EU Modded Server");
        assert_eq!(live.players, 37);
        assert_eq!(live.game_port, Some(2402));
        assert!(live.ping_ms >= 1);
    }

    #[test]
    fn answers_without_challenge_are_accepted() {
        let server = StdUdpSocket::bind("127.0.0.1:0").unwrap();
        let port = server.local_addr().unwrap().port();
        let handle = thread::spawn(move || {
            let mut buf = [0u8; 512];
            let (_, from) = server.recv_from(&mut buf).unwrap();
            server.send_to(&info_packet(false), from).unwrap();
        });
        let live = query_a2s("127.0.0.1", port, Duration::from_secs(2)).unwrap();
        handle.join().unwrap();
        assert_eq!(live.max_players, 60);
    }

    #[test]
    fn silent_server_times_out() {
        let server = StdUdpSocket::bind("127.0.0.1:0").unwrap();
        let port = server.local_addr().unwrap().port();
        let started = Instant::now();
        let err = query_a2s("127.0.0.1", port, Duration::from_millis(150)).unwrap_err();
        assert!(err.contains("did not answer"), "{err}");
        assert!(started.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn unreachable_port_reports_error() {
        let listener = StdUdpSocket::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        let err = query_a2s("127.0.0.1", port, Duration::from_millis(300)).unwrap_err();
        assert!(err.contains("refused") || err.contains("did not answer"), "{err}");
    }

    // Third-party uptime is not under our control; run with
    // `ZELENO_TEST_A2S_ADDR=<ip>:<port> cargo test -- --ignored`.
    #[test]
    #[ignore = "queries a live DayZ server listed in ZELENO_TEST_A2S_ADDR (ip:port)"]
    fn live_server_answers_an_a2s_query() {
        let Some(addr) = std::env::var("ZELENO_TEST_A2S_ADDR").ok() else {
            eprintln!("skipped: set ZELENO_TEST_A2S_ADDR=<ip>:<port> to query a live server");
            return;
        };
        let (host, port) = addr.rsplit_once(':').expect("ZELENO_TEST_A2S_ADDR must be host:port");
        let port: u16 = port.parse().expect("ZELENO_TEST_A2S_ADDR port must be a number");
        let host = host.trim_matches(['[', ']']);
        let live = query_a2s(host, port, Duration::from_secs(3)).unwrap();
        assert!(!live.name.is_empty());
        assert!(live.max_players > 0);
        assert!(live.ping_ms >= 1);
    }
}
