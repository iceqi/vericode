use crate::parser::parse_and_normalize_email;
use futures_util::TryStreamExt;
use rustls_pki_types::ServerName;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::{Duration, Instant};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadBuf};
use tokio::net::TcpStream;
use tokio_rustls::client::TlsStream;
use tokio_rustls::rustls::{ClientConfig, RootCertStore};
use tokio_rustls::TlsConnector;
use vericode_core::{
    EmailConnectionTestResult, EmailCursor, EmailProxyMode, EmailSecurityMode, NormalizedEmail,
    Redacted, VericodeError, VericodeResult,
};

pub const DEFAULT_FOLDER: &str = "INBOX";
pub const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
pub const IDLE_RENEWAL_TIMEOUT: Duration = Duration::from_secs(14 * 60);
pub const POLL_FALLBACK_INTERVAL: Duration = Duration::from_secs(15);
pub const MAX_BACKOFF_SECS: u64 = 60;
const MAX_FETCH_BATCH: usize = 25;

/// Connection parameters for an IMAP account. Password is never logged.
#[derive(Clone)]
pub struct ImapConnectionParams {
    pub host: String,
    pub port: u16,
    pub security_mode: EmailSecurityMode,
    pub proxy_mode: EmailProxyMode,
    pub proxy_host: Option<String>,
    pub proxy_port: Option<u16>,
    pub username: String,
    pub password: Redacted<String>,
}

impl std::fmt::Debug for ImapConnectionParams {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ImapConnectionParams")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("security_mode", &self.security_mode)
            .field("proxy_mode", &self.proxy_mode)
            .field("proxy_host", &self.proxy_host)
            .field("proxy_port", &self.proxy_port)
            .field("username", &self.username)
            .field("password", &"[REDACTED]")
            .finish()
    }
}

/// Unified async stream supporting both plain TCP and Rustls TLS.
#[derive(Debug)]
pub enum ImapStream {
    Plain(TcpStream),
    Tls(Box<TlsStream<TcpStream>>),
}

impl AsyncRead for ImapStream {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            Self::Plain(stream) => Pin::new(stream).poll_read(cx, buf),
            Self::Tls(stream) => Pin::new(stream.as_mut()).poll_read(cx, buf),
        }
    }
}

impl AsyncWrite for ImapStream {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        match self.get_mut() {
            Self::Plain(stream) => Pin::new(stream).poll_write(cx, buf),
            Self::Tls(stream) => Pin::new(stream.as_mut()).poll_write(cx, buf),
        }
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            Self::Plain(stream) => Pin::new(stream).poll_flush(cx),
            Self::Tls(stream) => Pin::new(stream.as_mut()).poll_flush(cx),
        }
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        match self.get_mut() {
            Self::Plain(stream) => Pin::new(stream).poll_shutdown(cx),
            Self::Tls(stream) => Pin::new(stream.as_mut()).poll_shutdown(cx),
        }
    }
}

pub type ImapSession = async_imap::Session<ImapStream>;

fn build_tls_connector() -> TlsConnector {
    #[allow(deprecated)]
    let provider = Arc::new(tokio_rustls::rustls::crypto::ring::default_provider());
    let mut roots = RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let config = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .expect("valid TLS protocol versions")
        .with_root_certificates(roots)
        .with_no_client_auth();
    TlsConnector::from(Arc::new(config))
}

fn server_name_for_host(host: &str) -> VericodeResult<ServerName<'static>> {
    ServerName::try_from(host.to_string())
        .map_err(|_| VericodeError::InvalidInput(format!("Invalid TLS server hostname: {host}")))
}

/// Connects a TCP stream to the IMAP target directly or through an optional HTTP CONNECT / SOCKS5 proxy.
async fn connect_tcp_with_optional_proxy(params: &ImapConnectionParams) -> VericodeResult<TcpStream> {
    let target_host = params.host.trim();
    let target_port = params.port;

    match params.proxy_mode {
        EmailProxyMode::None => {
            let addr = format!("{target_host}:{target_port}");
            tokio::time::timeout(CONNECT_TIMEOUT, TcpStream::connect(&addr))
                .await
                .map_err(|_| {
                    VericodeError::Email(format!("Timed out connecting to IMAP server {addr}"))
                })?
                .map_err(|err| VericodeError::Email(format!("Failed to connect to {addr}: {err}")))
        }
        EmailProxyMode::Http => {
            let proxy_addr = resolve_proxy_addr(params)?;
            let mut stream = tokio::time::timeout(CONNECT_TIMEOUT, TcpStream::connect(&proxy_addr))
                .await
                .map_err(|_| {
                    VericodeError::Email(format!("Timed out connecting to HTTP proxy {proxy_addr}"))
                })?
                .map_err(|err| {
                    VericodeError::Email(format!(
                        "Failed to connect to HTTP proxy {proxy_addr}: {err}"
                    ))
                })?;

            tokio::time::timeout(
                CONNECT_TIMEOUT,
                perform_http_connect(&mut stream, target_host, target_port),
            )
            .await
            .map_err(|_| {
                VericodeError::Email(format!("HTTP proxy CONNECT handshake timed out ({proxy_addr})"))
            })??;
            Ok(stream)
        }
        EmailProxyMode::Socks5 => {
            let proxy_addr = resolve_proxy_addr(params)?;
            let mut stream = tokio::time::timeout(CONNECT_TIMEOUT, TcpStream::connect(&proxy_addr))
                .await
                .map_err(|_| {
                    VericodeError::Email(format!("Timed out connecting to SOCKS5 proxy {proxy_addr}"))
                })?
                .map_err(|err| {
                    VericodeError::Email(format!(
                        "Failed to connect to SOCKS5 proxy {proxy_addr}: {err}"
                    ))
                })?;

            tokio::time::timeout(
                CONNECT_TIMEOUT,
                perform_socks5_connect(&mut stream, target_host, target_port),
            )
            .await
            .map_err(|_| {
                VericodeError::Email(format!(
                    "SOCKS5 proxy handshake timed out ({proxy_addr})"
                ))
            })??;
            Ok(stream)
        }
    }
}

fn resolve_proxy_addr(params: &ImapConnectionParams) -> VericodeResult<String> {
    let host = params
        .proxy_host
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| VericodeError::InvalidInput("Proxy host is required".to_string()))?;
    let port = params
        .proxy_port
        .filter(|&p| p > 0)
        .ok_or_else(|| VericodeError::InvalidInput("Proxy port is required".to_string()))?;
    Ok(format!("{host}:{port}"))
}

async fn perform_http_connect(
    stream: &mut TcpStream,
    target_host: &str,
    target_port: u16,
) -> VericodeResult<()> {
    let req = format!(
        "CONNECT {target_host}:{target_port} HTTP/1.1\r\nHost: {target_host}:{target_port}\r\nProxy-Connection: Keep-Alive\r\n\r\n"
    );
    stream
        .write_all(req.as_bytes())
        .await
        .map_err(|err| VericodeError::Email(format!("Failed sending HTTP CONNECT request: {err}")))?;
    stream
        .flush()
        .await
        .map_err(|err| VericodeError::Email(format!("Failed flushing HTTP CONNECT request: {err}")))?;

    // Read response header byte-by-byte up to \r\n\r\n so we never over-read the TLS/IMAP stream.
    let mut header = Vec::with_capacity(256);
    let mut byte = [0u8; 1];
    while header.len() < 4096 {
        let n = stream.read(&mut byte).await.map_err(|err| {
            VericodeError::Email(format!("Failed reading HTTP proxy response: {err}"))
        })?;
        if n == 0 {
            return Err(VericodeError::Email(
                "HTTP proxy closed connection before completing CONNECT".to_string(),
            ));
        }
        header.push(byte[0]);
        if header.ends_with(b"\r\n\r\n") {
            break;
        }
    }

    parse_http_connect_status(&header)
}

fn parse_http_connect_status(header: &[u8]) -> VericodeResult<()> {
    let text = String::from_utf8_lossy(header);
    let status_line = text.lines().next().unwrap_or("").trim();
    let code = status_line.split_whitespace().nth(1).unwrap_or("");
    if code == "200" {
        Ok(())
    } else {
        Err(VericodeError::Email(format!(
            "HTTP proxy rejected CONNECT tunnel: {status_line}"
        )))
    }
}

async fn perform_socks5_connect(
    stream: &mut TcpStream,
    target_host: &str,
    target_port: u16,
) -> VericodeResult<()> {
    // Greeting: VER=5, NMETHODS=1, METHOD=0x00 (No Auth)
    stream
        .write_all(&[0x05, 0x01, 0x00])
        .await
        .map_err(|err| VericodeError::Email(format!("Failed sending SOCKS5 greeting: {err}")))?;
    let mut method_resp = [0u8; 2];
    stream
        .read_exact(&mut method_resp)
        .await
        .map_err(|err| VericodeError::Email(format!("Failed reading SOCKS5 greeting reply: {err}")))?;
    if method_resp[0] != 0x05 || method_resp[1] != 0x00 {
        return Err(VericodeError::Email(format!(
            "SOCKS5 proxy rejected authentication method (code 0x{:02X})",
            method_resp[1]
        )));
    }

    let req = build_socks5_connect_request(target_host, target_port)?;
    stream
        .write_all(&req)
        .await
        .map_err(|err| VericodeError::Email(format!("Failed sending SOCKS5 CONNECT: {err}")))?;

    let mut head = [0u8; 4];
    stream
        .read_exact(&mut head)
        .await
        .map_err(|err| VericodeError::Email(format!("Failed reading SOCKS5 CONNECT reply: {err}")))?;
    if head[0] != 0x05 {
        return Err(VericodeError::Email(
            "Invalid SOCKS5 protocol version in proxy response".to_string(),
        ));
    }
    if head[1] != 0x00 {
        return Err(VericodeError::Email(format!(
            "SOCKS5 proxy failed to connect to IMAP server (reply code 0x{:02X})",
            head[1]
        )));
    }

    // Drain BND.ADDR + BND.PORT so subsequent bytes belong strictly to TLS/IMAP.
    match head[3] {
        0x01 => {
            let mut rest = [0u8; 6];
            stream.read_exact(&mut rest).await.map_err(|err| {
                VericodeError::Email(format!("Failed reading SOCKS5 IPv4 bind tail: {err}"))
            })?;
        }
        0x04 => {
            let mut rest = [0u8; 18];
            stream.read_exact(&mut rest).await.map_err(|err| {
                VericodeError::Email(format!("Failed reading SOCKS5 IPv6 bind tail: {err}"))
            })?;
        }
        0x03 => {
            let mut len = [0u8; 1];
            stream.read_exact(&mut len).await.map_err(|err| {
                VericodeError::Email(format!("Failed reading SOCKS5 domain length: {err}"))
            })?;
            let mut rest = vec![0u8; usize::from(len[0]) + 2];
            stream.read_exact(&mut rest).await.map_err(|err| {
                VericodeError::Email(format!("Failed reading SOCKS5 domain bind tail: {err}"))
            })?;
        }
        atyp => {
            return Err(VericodeError::Email(format!(
                "Unsupported SOCKS5 address type 0x{atyp:02X}"
            )));
        }
    }

    Ok(())
}

fn build_socks5_connect_request(target_host: &str, target_port: u16) -> VericodeResult<Vec<u8>> {
    let host_bytes = target_host.as_bytes();
    if host_bytes.is_empty() || host_bytes.len() > 255 {
        return Err(VericodeError::InvalidInput(
            "IMAP hostname length invalid for SOCKS5 proxy".to_string(),
        ));
    }
    let mut buf = Vec::with_capacity(7 + host_bytes.len());
    buf.push(0x05); // VER
    buf.push(0x01); // CMD = CONNECT
    buf.push(0x00); // RSV
    buf.push(0x03); // ATYP = DOMAINNAME (resolve DNS through proxy)
    buf.push(host_bytes.len() as u8);
    buf.extend_from_slice(host_bytes);
    buf.extend_from_slice(&target_port.to_be_bytes());
    Ok(buf)
}

/// Connects and authenticates an IMAP session according to the configured security mode and proxy.
pub async fn connect_and_login(params: &ImapConnectionParams) -> VericodeResult<ImapSession> {
    let tcp = connect_tcp_with_optional_proxy(params).await?;

    let client = match params.security_mode {
        EmailSecurityMode::Tls => {
            let connector = build_tls_connector();
            let server_name = server_name_for_host(params.host.trim())?;
            let tls = tokio::time::timeout(CONNECT_TIMEOUT, connector.connect(server_name, tcp))
                .await
                .map_err(|_| VericodeError::Email("TLS handshake timed out".to_string()))?
                .map_err(|err| VericodeError::Email(format!("TLS handshake failed: {err}")))?;
            let mut client = async_imap::Client::new(ImapStream::Tls(Box::new(tls)));
            read_greeting(&mut client).await?;
            client
        }
        EmailSecurityMode::StartTls => {
            let mut plain_client = async_imap::Client::new(ImapStream::Plain(tcp));
            read_greeting(&mut plain_client).await?;
            plain_client
                .run_command_and_check_ok("STARTTLS", None)
                .await
                .map_err(|err| VericodeError::Email(format!("IMAP STARTTLS failed: {err}")))?;
            let raw_stream = plain_client.into_inner();
            let tcp_stream = match raw_stream {
                ImapStream::Plain(s) => s,
                ImapStream::Tls(_) => unreachable!("plain client always wraps plain TCP"),
            };
            let connector = build_tls_connector();
            let server_name = server_name_for_host(params.host.trim())?;
            let tls =
                tokio::time::timeout(CONNECT_TIMEOUT, connector.connect(server_name, tcp_stream))
                    .await
                    .map_err(|_| VericodeError::Email("STARTTLS handshake timed out".to_string()))?
                    .map_err(|err| {
                        VericodeError::Email(format!("STARTTLS handshake failed: {err}"))
                    })?;
            async_imap::Client::new(ImapStream::Tls(Box::new(tls)))
        }
        EmailSecurityMode::None => {
            let mut client = async_imap::Client::new(ImapStream::Plain(tcp));
            read_greeting(&mut client).await?;
            client
        }
    };

    let session = client
        .login(params.username.trim(), params.password.expose())
        .await
        .map_err(|(err, _)| {
            VericodeError::Email(format!(
                "IMAP authentication failed (check username or app password): {err}"
            ))
        })?;

    Ok(session)
}

async fn read_greeting(client: &mut async_imap::Client<ImapStream>) -> VericodeResult<()> {
    tokio::time::timeout(CONNECT_TIMEOUT, client.read_response())
        .await
        .map_err(|_| VericodeError::Email("Timed out waiting for IMAP greeting".to_string()))?
        .map_err(|err| VericodeError::Email(format!("Failed reading IMAP greeting: {err}")))?
        .ok_or_else(|| VericodeError::Email("IMAP server closed connection immediately".to_string()))?;
    Ok(())
}

/// Tests connectivity, authentication, IDLE capability, and INBOX access.
pub async fn test_imap_connection(
    params: &ImapConnectionParams,
) -> VericodeResult<EmailConnectionTestResult> {
    let started = Instant::now();
    let mut session = connect_and_login(params).await?;

    let supports_idle = session
        .capabilities()
        .await
        .map(|caps| caps.has_str("IDLE"))
        .unwrap_or(false);

    let mailbox = session
        .examine(DEFAULT_FOLDER)
        .await
        .map_err(|err| VericodeError::Email(format!("Failed to examine INBOX: {err}")))?;

    let latency_ms = started.elapsed().as_millis() as u64;
    let _ = session.logout().await;

    let mode = if supports_idle {
        "IMAP IDLE"
    } else {
        "polling fallback"
    };

    Ok(EmailConnectionTestResult {
        ok: true,
        supports_idle,
        mailbox_exists: mailbox.exists,
        latency_ms,
        message: format!(
            "Connected to {} ({} messages, {})",
            params.host.trim(),
            mailbox.exists,
            mode
        ),
    })
}

/// Pure UIDVALIDITY / UID deduplication decision so cursor logic is deterministic and unit-tested.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UidSyncPlan {
    /// First-time initialization or UIDVALIDITY reset: anchor cursor at `anchor_uid` without fetching old history.
    AnchorCursor {
        uidvalidity: Option<u32>,
        anchor_uid: u32,
    },
    /// Fetch strictly unseen messages with UID > `after_uid`.
    FetchAfter {
        uidvalidity: Option<u32>,
        after_uid: u32,
    },
}

pub fn compute_uid_sync_plan(
    stored_cursor: Option<&EmailCursor>,
    server_uidvalidity: Option<u32>,
    server_uid_next: Option<u32>,
) -> UidSyncPlan {
    let anchor_uid = server_uid_next.unwrap_or(1).saturating_sub(1);

    match stored_cursor {
        None => UidSyncPlan::AnchorCursor {
            uidvalidity: server_uidvalidity,
            anchor_uid,
        },
        Some(cursor) => {
            if cursor.uidvalidity.is_some()
                && server_uidvalidity.is_some()
                && cursor.uidvalidity != server_uidvalidity
            {
                UidSyncPlan::AnchorCursor {
                    uidvalidity: server_uidvalidity,
                    anchor_uid,
                }
            } else {
                UidSyncPlan::FetchAfter {
                    uidvalidity: server_uidvalidity.or(cursor.uidvalidity),
                    after_uid: cursor.last_uid,
                }
            }
        }
    }
}

/// Result of syncing unseen messages for a folder.
#[derive(Debug)]
pub struct FolderSyncBatch {
    pub uidvalidity: Option<u32>,
    pub new_last_uid: u32,
    pub emails: Vec<NormalizedEmail>,
}

/// Selects the folder, evaluates the UIDVALIDITY/UID cursor plan, and fetches strictly unseen emails.
pub async fn sync_folder_once(
    session: &mut ImapSession,
    folder: &str,
    stored_cursor: Option<&EmailCursor>,
) -> VericodeResult<FolderSyncBatch> {
    let mailbox = session
        .select(folder)
        .await
        .map_err(|err| VericodeError::Email(format!("Failed to select folder {folder}: {err}")))?;

    match compute_uid_sync_plan(stored_cursor, mailbox.uid_validity, mailbox.uid_next) {
        UidSyncPlan::AnchorCursor {
            uidvalidity,
            anchor_uid,
        } => Ok(FolderSyncBatch {
            uidvalidity,
            new_last_uid: anchor_uid,
            emails: Vec::new(),
        }),
        UidSyncPlan::FetchAfter {
            uidvalidity,
            after_uid,
        } => {
            let search_query = format!("UID {}:*", after_uid.saturating_add(1));
            let uid_set = session
                .uid_search(&search_query)
                .await
                .map_err(|err| VericodeError::Email(format!("IMAP UID SEARCH failed: {err}")))?;

            let mut unseen_uids: Vec<u32> =
                uid_set.into_iter().filter(|&uid| uid > after_uid).collect();
            unseen_uids.sort_unstable();

            if unseen_uids.is_empty() {
                return Ok(FolderSyncBatch {
                    uidvalidity,
                    new_last_uid: after_uid,
                    emails: Vec::new(),
                });
            }

            // Cap per-cycle batch to avoid memory spikes on massive bursts while advancing cursor cleanly.
            if unseen_uids.len() > MAX_FETCH_BATCH {
                let start = unseen_uids.len() - MAX_FETCH_BATCH;
                unseen_uids = unseen_uids[start..].to_vec();
            }

            let sequence = unseen_uids
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(",");

            let fetch_stream = session
                .uid_fetch(&sequence, "(UID RFC822)")
                .await
                .map_err(|err| VericodeError::Email(format!("IMAP UID FETCH failed: {err}")))?;

            let fetches: Vec<_> = fetch_stream
                .try_collect()
                .await
                .map_err(|err| VericodeError::Email(format!("Failed reading IMAP fetch stream: {err}")))?;

            let mut emails = Vec::new();
            let mut max_uid = after_uid;

            for fetch in fetches {
                let Some(uid) = fetch.uid else {
                    continue;
                };
                if uid <= after_uid {
                    continue;
                }
                if uid > max_uid {
                    max_uid = uid;
                }
                if let Some(raw_body) = fetch.body() {
                    match parse_and_normalize_email(uid, uidvalidity, folder, raw_body) {
                        Ok(normalized) => emails.push(normalized),
                        Err(err) => {
                            tracing::warn!(uid, error = %err, "Skipping unparseable email message");
                        }
                    }
                }
            }

            emails.sort_by_key(|m| m.uid);

            Ok(FolderSyncBatch {
                uidvalidity,
                new_last_uid: max_uid,
                emails,
            })
        }
    }
}

/// Computes capped exponential reconnect delay in seconds.
pub fn next_backoff_secs(attempt: u32) -> u64 {
    let shift = attempt.min(5);
    (2_u64 << shift).min(MAX_BACKOFF_SECS)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    #[test]
    fn first_sync_anchors_cursor_without_replaying_old_inbox() {
        let plan = compute_uid_sync_plan(None, Some(777), Some(151));
        assert_eq!(
            plan,
            UidSyncPlan::AnchorCursor {
                uidvalidity: Some(777),
                anchor_uid: 150,
            }
        );
    }

    #[test]
    fn incremental_sync_fetches_strictly_after_last_uid() {
        let cursor = EmailCursor {
            account_id: "acc-1".to_string(),
            folder: "INBOX".to_string(),
            uidvalidity: Some(777),
            last_uid: 150,
            updated_at: Utc::now(),
        };
        let plan = compute_uid_sync_plan(Some(&cursor), Some(777), Some(155));
        assert_eq!(
            plan,
            UidSyncPlan::FetchAfter {
                uidvalidity: Some(777),
                after_uid: 150,
            }
        );
    }

    #[test]
    fn uidvalidity_change_safely_reanchors_cursor() {
        let cursor = EmailCursor {
            account_id: "acc-1".to_string(),
            folder: "INBOX".to_string(),
            uidvalidity: Some(777),
            last_uid: 150,
            updated_at: Utc::now(),
        };
        let plan = compute_uid_sync_plan(Some(&cursor), Some(888), Some(12));
        assert_eq!(
            plan,
            UidSyncPlan::AnchorCursor {
                uidvalidity: Some(888),
                anchor_uid: 11,
            }
        );
    }

    #[test]
    fn reconnect_backoff_grows_exponentially_and_caps() {
        assert_eq!(next_backoff_secs(0), 2);
        assert_eq!(next_backoff_secs(1), 4);
        assert_eq!(next_backoff_secs(2), 8);
        assert_eq!(next_backoff_secs(3), 16);
        assert_eq!(next_backoff_secs(4), 32);
        assert_eq!(next_backoff_secs(5), 60);
        assert_eq!(next_backoff_secs(10), 60);
    }

    #[test]
    fn disconnect_recovery_resumes_without_duplicates_or_gaps() {
        // Initial connect anchors at UID 100.
        let mut cursor = match compute_uid_sync_plan(None, Some(500), Some(101)) {
            UidSyncPlan::AnchorCursor {
                uidvalidity,
                anchor_uid,
            } => EmailCursor {
                account_id: "acc-recover".to_string(),
                folder: "INBOX".to_string(),
                uidvalidity,
                last_uid: anchor_uid,
                updated_at: Utc::now(),
            },
            other => panic!("expected AnchorCursor, got {other:?}"),
        };
        assert_eq!(cursor.last_uid, 100);

        // First disconnect -> while offline, UIDs 101 and 102 arrive (uidnext=103).
        assert_eq!(
            compute_uid_sync_plan(Some(&cursor), Some(500), Some(103)),
            UidSyncPlan::FetchAfter {
                uidvalidity: Some(500),
                after_uid: 100,
            }
        );

        // Cursor advances to 102 after processing.
        cursor.last_uid = 102;

        // Second disconnect -> resumes strictly after UID 102 with zero replay of 101..=102.
        assert_eq!(
            compute_uid_sync_plan(Some(&cursor), Some(500), Some(103)),
            UidSyncPlan::FetchAfter {
                uidvalidity: Some(500),
                after_uid: 102,
            }
        );

        // Third disconnect -> mailbox rebuilt on server with new UIDVALIDITY=501, uidnext=5.
        assert_eq!(
            compute_uid_sync_plan(Some(&cursor), Some(501), Some(5)),
            UidSyncPlan::AnchorCursor {
                uidvalidity: Some(501),
                anchor_uid: 4,
            }
        );
    }

    #[test]
    fn http_connect_and_socks5_proxy_framing_validate_correctly() {
        assert!(parse_http_connect_status(b"HTTP/1.1 200 Connection Established\r\n\r\n").is_ok());
        assert!(parse_http_connect_status(b"HTTP/1.1 407 Proxy Auth Required\r\n\r\n").is_err());

        let socks_req = build_socks5_connect_request("imap.gmail.com", 993).expect("socks5 req");
        assert_eq!(&socks_req[0..4], &[0x05, 0x01, 0x00, 0x03]);
        assert_eq!(socks_req[4] as usize, "imap.gmail.com".len());
        assert_eq!(&socks_req[5..5 + "imap.gmail.com".len()], b"imap.gmail.com");
        assert_eq!(&socks_req[socks_req.len() - 2..], &993u16.to_be_bytes());
    }
}
