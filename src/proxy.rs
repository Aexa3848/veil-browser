use crate::blocklist::is_blocked_host;
use crate::privacy::SharedPrivacySettings;
use std::io;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::time::timeout;
use url::Url;

const MAX_HEADER_BYTES: usize = 32 * 1024;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Debug, Default)]
pub struct ProxyStats {
    pub total_requests: AtomicU64,
    pub blocked_requests: AtomicU64,
    pub active_connections: AtomicU64,
}

impl ProxyStats {
    pub fn reset(&self) {
        self.total_requests.store(0, Ordering::Relaxed);
        self.blocked_requests.store(0, Ordering::Relaxed);
    }

    pub fn snapshot(&self) -> (u64, u64, u64) {
        (
            self.total_requests.load(Ordering::Relaxed),
            self.blocked_requests.load(Ordering::Relaxed),
            self.active_connections.load(Ordering::Relaxed),
        )
    }
}

#[derive(Debug, Clone)]
enum UpstreamConfig {
    Direct,
    Socks5 { host: String, port: u16 },
    Http { host: String, port: u16 },
}

impl UpstreamConfig {
    fn parse(raw: Option<&str>) -> Self {
        let Some(s) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
            return Self::Direct;
        };

        let with_scheme = if s.contains("://") {
            s.to_string()
        } else {
            format!("socks5://{s}")
        };

        if let Ok(parsed) = Url::parse(&with_scheme) {
            let Some(host) = parsed.host_str().map(str::to_string) else {
                return Self::Direct;
            };
            match parsed.scheme().to_ascii_lowercase().as_str() {
                "socks5" | "socks5h" | "socks" => {
                    let port = parsed.port().unwrap_or(9050);
                    Self::Socks5 { host, port }
                }
                "http" => {
                    let port = parsed.port().unwrap_or(8080);
                    Self::Http { host, port }
                }
                _ => Self::Direct,
            }
        } else {
            Self::Direct
        }
    }
}

pub struct LocalProxyHandle {
    pub addr: SocketAddr,
    pub stats: Arc<ProxyStats>,
}

/// Starts the local loopback HTTP/CONNECT filtering proxy on `127.0.0.1:0` in a dedicated background runtime thread.
pub fn spawn_background_proxy(settings: SharedPrivacySettings) -> io::Result<LocalProxyHandle> {
    let stats = Arc::new(ProxyStats::default());
    let stats_clone = Arc::clone(&stats);

    let (tx, rx) = std::sync::mpsc::sync_channel::<io::Result<SocketAddr>>(1);

    std::thread::Builder::new()
        .name("veil-local-proxy".into())
        .spawn(move || {
            let rt = match tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
            {
                Ok(rt) => rt,
                Err(e) => {
                    let _ = tx.send(Err(e));
                    return;
                }
            };

            rt.block_on(async move {
                let listener = match TcpListener::bind("127.0.0.1:0").await {
                    Ok(l) => l,
                    Err(e) => {
                        let _ = tx.send(Err(e));
                        return;
                    }
                };

                let local_addr = match listener.local_addr() {
                    Ok(a) => a,
                    Err(e) => {
                        let _ = tx.send(Err(e));
                        return;
                    }
                };

                let _ = tx.send(Ok(local_addr));
                run_proxy_loop(listener, settings, stats_clone).await;
            });
        })?;

    let addr = rx
        .recv()
        .map_err(|_| io::Error::other("Proxy thread terminated before binding"))??;

    Ok(LocalProxyHandle { addr, stats })
}

pub async fn run_proxy_loop(
    listener: TcpListener,
    settings: SharedPrivacySettings,
    stats: Arc<ProxyStats>,
) {
    loop {
        let Ok((stream, _peer)) = listener.accept().await else {
            continue;
        };
        let settings = Arc::clone(&settings);
        let stats = Arc::clone(&stats);

        tokio::spawn(async move {
            stats.active_connections.fetch_add(1, Ordering::Relaxed);
            let _ = handle_client(stream, settings, &stats).await;
            stats.active_connections.fetch_sub(1, Ordering::Relaxed);
        });
    }
}

async fn handle_client(
    mut client: TcpStream,
    settings: SharedPrivacySettings,
    stats: &ProxyStats,
) -> io::Result<()> {
    let mut buf = Vec::with_capacity(4096);
    let mut chunk = [0u8; 4096];

    let header_end = loop {
        if buf.len() >= MAX_HEADER_BYTES {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "Headers too large"));
        }
        let n = timeout(CONNECT_TIMEOUT, client.read(&mut chunk))
            .await
            .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "Header read timed out"))??;
        if n == 0 {
            return Ok(());
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(idx) = find_double_crlf(&buf) {
            break idx;
        }
    };

    let header_bytes = &buf[..header_end];
    let leftover = &buf[header_end + 4..];

    let header_str = String::from_utf8_lossy(header_bytes);
    let mut lines = header_str.split("\r\n");
    let Some(request_line) = lines.next() else {
        return Ok(());
    };

    let mut parts = request_line.split_whitespace();
    let (Some(method), Some(target), Some(version)) = (parts.next(), parts.next(), parts.next())
    else {
        return Ok(());
    };

    let (block_trackers, upstream) = {
        let guard = settings.read().unwrap();
        (
            guard.block_trackers,
            UpstreamConfig::parse(guard.upstream_proxy.as_deref()),
        )
    };

    stats.total_requests.fetch_add(1, Ordering::Relaxed);

    if method.eq_ignore_ascii_case("CONNECT") {
        let (host, port) = parse_host_port(target, 443);
        if block_trackers && is_blocked_host(&host) {
            stats.blocked_requests.fetch_add(1, Ordering::Relaxed);
            let _ = client
                .write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                .await;
            return Ok(());
        }

        let mut remote = match connect_target(&host, port, &upstream, true).await {
            Ok(s) => s,
            Err(_) => {
                let _ = client
                    .write_all(
                        b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    )
                    .await;
                return Ok(());
            }
        };

        client
            .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
            .await?;
        if !leftover.is_empty() {
            remote.write_all(leftover).await?;
        }
        let _ = tokio::io::copy_bidirectional(&mut client, &mut remote).await;
        Ok(())
    } else {
        // Plain HTTP proxy request
        let header_list: Vec<&str> = lines.collect();
        let (host, port, origin_path) = extract_http_destination(target, &header_list)?;

        if block_trackers && is_blocked_host(&host) {
            stats.blocked_requests.fetch_add(1, Ordering::Relaxed);
            let body = b"Blocked by Veil Browser";
            let resp = format!(
                "HTTP/1.1 403 Forbidden\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = client.write_all(resp.as_bytes()).await;
            let _ = client.write_all(body).await;
            return Ok(());
        }

        let use_absolute_uri = matches!(upstream, UpstreamConfig::Http { .. });
        let mut remote = match connect_target(&host, port, &upstream, false).await {
            Ok(s) => s,
            Err(_) => {
                let _ = client
                    .write_all(
                        b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    )
                    .await;
                return Ok(());
            }
        };

        let rewritten_target = if use_absolute_uri {
            target.to_string()
        } else {
            origin_path
        };

        let mut out = String::with_capacity(header_bytes.len() + 64);
        out.push_str(method);
        out.push(' ');
        out.push_str(&rewritten_target);
        out.push(' ');
        out.push_str(version);
        out.push_str("\r\n");

        let mut has_dnt = false;
        let mut has_gpc = false;

        for line in header_list {
            if line.is_empty() {
                continue;
            }
            if let Some((name, _val)) = line.split_once(':') {
                let lower = name.trim().to_ascii_lowercase();
                // Strip tracking, proxy-hop, and referrer headers
                if matches!(
                    lower.as_str(),
                    "proxy-connection"
                        | "proxy-authorization"
                        | "referer"
                        | "referrer"
                        | "x-client-data"
                        | "x-forwarded-for"
                        | "x-real-ip"
                ) {
                    continue;
                }
                if lower == "dnt" {
                    has_dnt = true;
                } else if lower == "sec-gpc" {
                    has_gpc = true;
                }
            }
            out.push_str(line);
            out.push_str("\r\n");
        }

        if !has_dnt {
            out.push_str("DNT: 1\r\n");
        }
        if !has_gpc {
            out.push_str("Sec-GPC: 1\r\n");
        }
        out.push_str("\r\n");

        remote.write_all(out.as_bytes()).await?;
        if !leftover.is_empty() {
            remote.write_all(leftover).await?;
        }

        let _ = tokio::io::copy_bidirectional(&mut client, &mut remote).await;
        Ok(())
    }
}

async fn connect_target(
    host: &str,
    port: u16,
    upstream: &UpstreamConfig,
    is_connect_tunnel: bool,
) -> io::Result<TcpStream> {
    match upstream {
        UpstreamConfig::Direct => timeout(CONNECT_TIMEOUT, TcpStream::connect((host, port)))
            .await
            .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "Direct connect timed out"))?,
        UpstreamConfig::Socks5 {
            host: s_host,
            port: s_port,
        } => socks5_connect(s_host, *s_port, host, port).await,
        UpstreamConfig::Http {
            host: h_host,
            port: h_port,
        } => {
            let mut stream =
                timeout(CONNECT_TIMEOUT, TcpStream::connect((h_host.as_str(), *h_port)))
                    .await
                    .map_err(|_| {
                        io::Error::new(io::ErrorKind::TimedOut, "Upstream HTTP connect timed out")
                    })??;
            if is_connect_tunnel {
                let req = format!(
                    "CONNECT {host}:{port} HTTP/1.1\r\nHost: {host}:{port}\r\nProxy-Connection: Keep-Alive\r\n\r\n"
                );
                stream.write_all(req.as_bytes()).await?;
                let mut resp = Vec::with_capacity(512);
                let mut tmp = [0u8; 512];
                loop {
                    let n = timeout(CONNECT_TIMEOUT, stream.read(&mut tmp))
                        .await
                        .map_err(|_| {
                            io::Error::new(io::ErrorKind::TimedOut, "Upstream CONNECT timed out")
                        })??;
                    if n == 0 {
                        return Err(io::Error::new(
                            io::ErrorKind::UnexpectedEof,
                            "Upstream closed during CONNECT",
                        ));
                    }
                    resp.extend_from_slice(&tmp[..n]);
                    if find_double_crlf(&resp).is_some() {
                        break;
                    }
                    if resp.len() > 8192 {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidData,
                            "Upstream CONNECT response too large",
                        ));
                    }
                }
                let status = String::from_utf8_lossy(&resp);
                if !status.starts_with("HTTP/1.1 200") && !status.starts_with("HTTP/1.0 200") {
                    return Err(io::Error::other("Upstream HTTP proxy rejected CONNECT"));
                }
            }
            Ok(stream)
        }
    }
}

/// Performs an RFC 1928 SOCKS5 handshake using ATYP=0x03 (domain name) so DNS resolution
/// happens remotely on the SOCKS5/Tor proxy without local DNS leaks.
async fn socks5_connect(
    proxy_host: &str,
    proxy_port: u16,
    target_host: &str,
    target_port: u16,
) -> io::Result<TcpStream> {
    if target_host.len() > 255 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Target hostname exceeds SOCKS5 255-byte limit",
        ));
    }

    let mut stream = timeout(CONNECT_TIMEOUT, TcpStream::connect((proxy_host, proxy_port)))
        .await
        .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "SOCKS5 connect timed out"))??;

    // 1. Greeting: VER=5, NMETHODS=1, METHOD=0 (No Auth)
    stream.write_all(&[0x05, 0x01, 0x00]).await?;
    let mut method_resp = [0u8; 2];
    stream.read_exact(&mut method_resp).await?;
    if method_resp != [0x05, 0x00] {
        return Err(io::Error::other("SOCKS5 proxy requires unsupported auth"));
    }

    // 2. Connect request with remote DNS resolution (ATYP = 0x03)
    let host_bytes = target_host.as_bytes();
    let mut req = Vec::with_capacity(7 + host_bytes.len());
    req.extend_from_slice(&[0x05, 0x01, 0x00, 0x03, host_bytes.len() as u8]);
    req.extend_from_slice(host_bytes);
    req.extend_from_slice(&target_port.to_be_bytes());
    stream.write_all(&req).await?;

    // 3. Read reply header: VER, REP, RSV, ATYP
    let mut reply_hdr = [0u8; 4];
    stream.read_exact(&mut reply_hdr).await?;
    if reply_hdr[0] != 0x05 || reply_hdr[1] != 0x00 {
        return Err(io::Error::other(format!(
            "SOCKS5 connect failed with code 0x{:02x}",
            reply_hdr[1]
        )));
    }

    // Drain BND.ADDR + BND.PORT according to ATYP
    match reply_hdr[3] {
        0x01 => {
            let mut rest = [0u8; 4 + 2];
            stream.read_exact(&mut rest).await?;
        }
        0x04 => {
            let mut rest = [0u8; 16 + 2];
            stream.read_exact(&mut rest).await?;
        }
        0x03 => {
            let mut len = [0u8; 1];
            stream.read_exact(&mut len).await?;
            let mut rest = vec![0u8; (len[0] as usize) + 2];
            stream.read_exact(&mut rest).await?;
        }
        _ => return Err(io::Error::new(io::ErrorKind::InvalidData, "Invalid SOCKS5 ATYP")),
    }

    Ok(stream)
}

fn find_double_crlf(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n")
}

fn parse_host_port(target: &str, default_port: u16) -> (String, u16) {
    if let Some(rest) = target.strip_prefix('[')
        && let Some((ipv6, after)) = rest.split_once(']')
    {
        let port = after
            .strip_prefix(':')
            .and_then(|p| p.parse::<u16>().ok())
            .unwrap_or(default_port);
        return (format!("[{ipv6}]"), port);
    }

    if let Some((h, p)) = target.rsplit_once(':')
        && let Ok(port) = p.parse::<u16>()
    {
        return (h.to_string(), port);
    }
    (target.to_string(), default_port)
}

fn extract_http_destination(
    target: &str,
    headers: &[&str],
) -> io::Result<(String, u16, String)> {
    if target.starts_with("http://") || target.starts_with("https://") {
        let parsed = Url::parse(target)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e.to_string()))?;
        let host = parsed
            .host_str()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "Missing host"))?
            .to_string();
        let port = parsed.port_or_known_default().unwrap_or(80);
        let mut path = parsed.path().to_string();
        if path.is_empty() {
            path.push('/');
        }
        if let Some(q) = parsed.query() {
            path.push('?');
            path.push_str(q);
        }
        Ok((host, port, path))
    } else {
        // Fallback to Host header
        for line in headers {
            if let Some((k, v)) = line.split_once(':')
                && k.trim().eq_ignore_ascii_case("host")
            {
                let (host, port) = parse_host_port(v.trim(), 80);
                let path = if target.is_empty() { "/" } else { target };
                return Ok((host, port, path.to_string()));
            }
        }
        Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Cannot determine target host",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::privacy::PrivacySettings;
    use std::sync::RwLock;

    #[tokio::test]
    async fn proxy_strips_referer_adds_privacy_headers_and_blocks_trackers() {
        // 1. Start a mock target HTTP server that echoes back received headers
        let echo_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let echo_addr = echo_listener.local_addr().unwrap();

        tokio::spawn(async move {
            if let Ok((mut sock, _)) = echo_listener.accept().await {
                let mut buf = vec![0u8; 4096];
                let n = sock.read(&mut buf).await.unwrap_or(0);
                let received = String::from_utf8_lossy(&buf[..n]).to_string();
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    received.len(),
                    received
                );
                let _ = sock.write_all(resp.as_bytes()).await;
            }
        });

        // 2. Start the Veil local proxy
        let settings = Arc::new(RwLock::new(PrivacySettings::default()));
        let stats = Arc::new(ProxyStats::default());
        let proxy_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let proxy_addr = proxy_listener.local_addr().unwrap();

        let stats_bg = Arc::clone(&stats);
        let settings_bg = Arc::clone(&settings);
        tokio::spawn(async move {
            run_proxy_loop(proxy_listener, settings_bg, stats_bg).await;
        });

        // 3. Test regular HTTP request through proxy: Referer should be stripped, DNT & Sec-GPC injected
        let mut client = TcpStream::connect(proxy_addr).await.unwrap();
        let req = format!(
            "GET http://127.0.0.1:{}/hello?x=1 HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nReferer: https://secret-origin.example/\r\nX-Client-Data: trackme\r\nConnection: close\r\n\r\n",
            echo_addr.port(),
            echo_addr.port()
        );
        client.write_all(req.as_bytes()).await.unwrap();
        let mut resp_buf = Vec::new();
        client.read_to_end(&mut resp_buf).await.unwrap();
        let resp_text = String::from_utf8_lossy(&resp_buf);

        assert!(resp_text.starts_with("HTTP/1.1 200 OK"));
        assert!(resp_text.contains("GET /hello?x=1 HTTP/1.1"));
        assert!(!resp_text.to_ascii_lowercase().contains("referer:"));
        assert!(!resp_text.to_ascii_lowercase().contains("x-client-data:"));
        assert!(resp_text.contains("DNT: 1"));
        assert!(resp_text.contains("Sec-GPC: 1"));

        // 4. Test tracker domain CONNECT request: should be blocked with 403
        let mut tracker_client = TcpStream::connect(proxy_addr).await.unwrap();
        tracker_client
            .write_all(b"CONNECT stats.g.doubleclick.net:443 HTTP/1.1\r\nHost: stats.g.doubleclick.net:443\r\n\r\n")
            .await
            .unwrap();
        let mut blocked_buf = Vec::new();
        tracker_client.read_to_end(&mut blocked_buf).await.unwrap();
        let blocked_text = String::from_utf8_lossy(&blocked_buf);
        assert!(blocked_text.starts_with("HTTP/1.1 403 Forbidden"));

        let (total, blocked, _) = stats.snapshot();
        assert_eq!(total, 2);
        assert_eq!(blocked, 1);
    }

    #[tokio::test]
    async fn socks5_upstream_sends_remote_dns_atyp_0x03() {
        // Mock SOCKS5 server verifying RFC 1928 remote-DNS handshake (ATYP = 0x03)
        let socks_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let socks_addr = socks_listener.local_addr().unwrap();

        let server_task = tokio::spawn(async move {
            let (mut sock, _) = socks_listener.accept().await.unwrap();
            let mut greeting = [0u8; 3];
            sock.read_exact(&mut greeting).await.unwrap();
            assert_eq!(greeting, [0x05, 0x01, 0x00]);
            sock.write_all(&[0x05, 0x00]).await.unwrap();

            let mut req_head = [0u8; 5];
            sock.read_exact(&mut req_head).await.unwrap();
            assert_eq!(req_head[0], 0x05);
            assert_eq!(req_head[1], 0x01); // CONNECT
            assert_eq!(req_head[3], 0x03); // ATYP = Domain name (no local DNS leak!)
            let domain_len = req_head[4] as usize;
            let mut domain_and_port = vec![0u8; domain_len + 2];
            sock.read_exact(&mut domain_and_port).await.unwrap();
            let domain = std::str::from_utf8(&domain_and_port[..domain_len]).unwrap();
            assert_eq!(domain, "check.torproject.org");
            let port = u16::from_be_bytes([
                domain_and_port[domain_len],
                domain_and_port[domain_len + 1],
            ]);
            assert_eq!(port, 443);

            // Reply success with IPv4 BND.ADDR 0.0.0.0:0
            sock.write_all(&[0x05, 0x00, 0x00, 0x01, 0, 0, 0, 0, 0, 0])
                .await
                .unwrap();

            // Echo 4 bytes through the tunnel
            let mut payload = [0u8; 4];
            sock.read_exact(&mut payload).await.unwrap();
            assert_eq!(&payload, b"PING");
            sock.write_all(b"PONG").await.unwrap();
        });

        let mut stream = socks5_connect(
            "127.0.0.1",
            socks_addr.port(),
            "check.torproject.org",
            443,
        )
        .await
        .unwrap();

        stream.write_all(b"PING").await.unwrap();
        let mut reply = [0u8; 4];
        stream.read_exact(&mut reply).await.unwrap();
        assert_eq!(&reply, b"PONG");
        server_task.await.unwrap();
    }
}
