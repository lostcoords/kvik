//! Unit tests for [`Client`]: DNS/connect errors, Happy Eyeballs, TLS root loading, URL parsing, and error mapping.

use std::time::Duration;

use tokio::io::AsyncWriteExt;
use tokio::net::TcpListener;

use super::*;

fn client() -> Client {
    Client::new(HeaderValue::from_static("http-test/0"))
}
/// Send to `url`, and return the error.
async fn send_error(url: &str) -> Option<Error> {
    client().send(Request::new(Method::POST, url)).await.err()
}

#[tokio::test]
async fn a_failed_send_names_the_dns_or_the_connect() {
    let nothing_listens = "http://127.0.0.1:1/messages";
    let error = send_error(nothing_listens).await;
    let Some(Error::Connect { attempts }) = error else {
        panic!("{error:?}");
    };
    let [(address, Some(errno))] = attempts[..] else {
        panic!("{attempts:?}");
    };
    assert_eq!(address, SocketAddr::from(([127, 0, 0, 1], 1)));
    assert_eq!(
        io::Error::from_raw_os_error(errno).kind(),
        io::ErrorKind::ConnectionRefused
    );
    // External: the `.invalid` top-level name never resolves (RFC 2606).
    let error = send_error("http://host.invalid/messages").await;
    assert_eq!(
        error,
        Some(Error::Dns {
            host: "host.invalid".to_owned()
        })
    );

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let peer = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        _ = stream.write_all(b"HTTP/1.1 400 Bad Request\r\n\r\n").await;
    });
    let error = send_error(&format!("https://127.0.0.1:{port}/messages")).await;
    assert!(matches!(error, Some(Error::Handshake(_))), "{error:?}");
    peer.await.unwrap();
}

fn ipv6(last: u16) -> SocketAddr {
    SocketAddr::from(([0x2001, 0xdb8, 0, 0, 0, 0, 0, last], 443))
}

fn ipv4(last: u8) -> SocketAddr {
    SocketAddr::from(([192, 0, 2, last], 443))
}

#[test]
fn interleave_alternates_the_families_from_the_first_address() {
    assert_eq!(
        interleave([ipv6(1), ipv6(2), ipv6(3), ipv4(1), ipv4(2)]),
        [ipv6(1), ipv4(1), ipv6(2), ipv4(2), ipv6(3)]
    );
    assert_eq!(interleave([ipv4(1), ipv4(2), ipv6(1)]), [ipv4(1), ipv6(1), ipv4(2)]);
    assert_eq!(interleave([ipv4(1), ipv4(2)]), [ipv4(1), ipv4(2)]);
    assert_eq!(interleave([]), []);
}

/// How one fake connection attempt ends.
#[derive(Clone, Copy)]
enum Fate {
    /// It opens after the milliseconds.
    Opens(u64),
    /// It fails after the milliseconds.
    Refused(u64),
    /// It never ends.
    Silent,
}

/// Race `ipv6(1)` and then `ipv4(1)` with fake attempts that end as `fate` says, and return the winner and the time it
/// took.
async fn race_two(fate: impl Fn(SocketAddr) -> Fate) -> (Option<SocketAddr>, Duration) {
    let start = Instant::now();
    let racing = race([ipv6(1), ipv4(1)], |address| {
        let fate = fate(address);
        async move {
            match fate {
                Fate::Opens(ms) => tokio::time::sleep(Duration::from_millis(ms)).await,
                Fate::Refused(ms) => {
                    tokio::time::sleep(Duration::from_millis(ms)).await;
                    return Err(io::ErrorKind::ConnectionRefused.into());
                }
                Fate::Silent => std::future::pending().await,
            }
            Ok(address)
        }
    });
    let winner = tokio::time::timeout(Duration::from_secs(60), racing)
        .await
        .expect("the race ends")
        .ok();
    (winner, start.elapsed())
}

#[tokio::test(start_paused = true)]
async fn a_silent_address_costs_the_attempt_delay_and_not_the_system_timeout() {
    let fate = |address: SocketAddr| {
        if address.is_ipv6() {
            Fate::Silent
        } else {
            Fate::Opens(0)
        }
    };
    assert_eq!(race_two(fate).await, (Some(ipv4(1)), Duration::from_millis(250)));
}

#[tokio::test(start_paused = true)]
async fn a_refused_address_starts_the_next_at_once() {
    let fate = |address: SocketAddr| {
        if address.is_ipv6() {
            Fate::Refused(10)
        } else {
            Fate::Opens(0)
        }
    };
    assert_eq!(race_two(fate).await, (Some(ipv4(1)), Duration::from_millis(10)));
}

#[tokio::test(start_paused = true)]
async fn an_earlier_attempt_keeps_running_and_wins_when_it_opens_first() {
    let fate = |address: SocketAddr| {
        if address.is_ipv6() {
            Fate::Opens(400)
        } else {
            Fate::Silent
        }
    };
    assert_eq!(race_two(fate).await, (Some(ipv6(1)), Duration::from_millis(400)));
}

#[tokio::test(start_paused = true)]
async fn a_race_where_each_address_fails_opens_nothing() {
    assert_eq!(
        race_two(|_| Fate::Refused(50)).await,
        (None, Duration::from_millis(100))
    );
}

#[tokio::test(start_paused = true)]
async fn the_winner_of_a_race_closes_the_attempts_that_lost() {
    /// Counts its own drop.
    struct Attempt(Arc<std::sync::atomic::AtomicUsize>);
    impl Drop for Attempt {
        fn drop(&mut self) {
            self.0.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
    }
    let dropped = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let winner = race([ipv6(1), ipv4(1)], |address| {
        let attempt = Attempt(Arc::clone(&dropped));
        async move {
            if address.is_ipv6() {
                std::future::pending::<()>().await;
            }
            drop(attempt);
            Ok(address)
        }
    })
    .await;
    assert_eq!(winner.ok(), Some(ipv4(1)));
    assert_eq!(dropped.load(std::sync::atomic::Ordering::Relaxed), 2);
}

#[tokio::test]
async fn a_race_that_no_address_wins_gives_each_address_with_its_error() {
    let failed = race([ipv6(1), ipv4(1)], |address| async move {
        let kind = if address.is_ipv6() {
            io::ErrorKind::NetworkUnreachable
        } else {
            io::ErrorKind::ConnectionRefused
        };
        Err::<(), _>(io::Error::from(kind))
    })
    .await
    .unwrap_err();
    let seen: Vec<_> = failed.iter().map(|(address, error)| (*address, error.kind())).collect();
    assert_eq!(
        seen,
        [
            (ipv6(1), io::ErrorKind::NetworkUnreachable),
            (ipv4(1), io::ErrorKind::ConnectionRefused)
        ]
    );
}

#[tokio::test]
async fn missing_root_certificates_fail_only_https() {
    const NO_ROOTS_CHILD: &str = "HTTP_TEST_NO_ROOTS_CHILD";

    if std::env::var_os(NO_ROOTS_CHILD).is_none() {
        for file in ["/dev/null", "/nonexistent/kvik-test-roots.pem"] {
            let status = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "tests::missing_root_certificates_fail_only_https"])
                .env(NO_ROOTS_CHILD, "1")
                .env("SSL_CERT_FILE", file)
                .env_remove("SSL_CERT_DIR")
                .stdout(std::process::Stdio::null())
                .status()
                .unwrap();
            assert!(status.success(), "{file}");
        }
        return;
    }
    let client = client();
    for _ in 0..2 {
        let request = Request::new(Method::POST, "https://127.0.0.1:9/messages");
        let error = client.send(request).await.err();
        assert_eq!(error, Some(Error::TlsSetupFailed));
    }
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut buf = [0_u8; 256];
        _ = tokio::io::AsyncReadExt::read(&mut stream, &mut buf).await;
        _ = stream
            .write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\n\r\nok")
            .await;
    });
    let response = client
        .send(Request::new(Method::GET, format!("http://127.0.0.1:{port}/")))
        .await
        .unwrap();
    assert_eq!(response.status, StatusCode::OK);
    server.await.unwrap();
}

#[cfg(target_os = "linux")]
#[test]
fn ssl_cert_dir_names_the_exact_roots() {
    const FOLDER_CHILD: &str = "HTTP_TEST_FOLDER_CHILD";

    if let Ok(expected) = std::env::var(FOLDER_CHILD) {
        assert_eq!(client().tls().is_ok(), expected == "roots");
        return;
    }
    let base = std::env::temp_dir().join(format!("kvik-http-roots-{}", std::process::id()));
    let (filled, empty) = (base.join("filled"), base.join("empty"));
    std::fs::create_dir_all(&filled).unwrap();
    std::fs::create_dir_all(&empty).unwrap();
    let bundle = openssl_probe::probe().cert_file.unwrap();
    std::fs::copy(bundle, filled.join("roots.pem")).unwrap();
    for (folder, expected) in [(&filled, "roots"), (&empty, "none")] {
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "tests::ssl_cert_dir_names_the_exact_roots"])
            .env(FOLDER_CHILD, expected)
            .env("SSL_CERT_DIR", folder)
            .env_remove("SSL_CERT_FILE")
            .stdout(std::process::Stdio::null())
            .status()
            .unwrap();
        assert!(status.success(), "{expected}");
    }
    std::fs::remove_dir_all(&base).unwrap();
}

const TEST_ROOT: &str = "-----BEGIN CERTIFICATE-----\nMIIBTTCB9KADAgECAgkAkvlkYLCR9qYwCgYIKoZIzj0EAwIwGTEXMBUGA1UEAwwO\neXVrZSB0ZXN0IHJvb3QwIBcNMjYxMTA0MDg0MDUwWhgPMjEyNjEwMTEwODQwNTBa\nMBkxFzAVBgNVBAMMDnl1a2UgdGVzdCByb290MFkwEwYHKoZIzj0CAQYIKoZIzj0D\nAQcDQgAEvJs2A5BJybNDPGYo2Wg7jU123ITXN8SgtoVG1ulkIM4DzvZtjyJ6atGJ\n348fQEscA5T/e9YoHCIrEvTl8fvgAKMjMCEwDwYDVR0TAQH/BAUwAwEB/zAOBgNV\nHQ8BAf8EBAMCAgQwCgYIKoZIzj0EAwIDSAAwRQIhALhtvWGrB80h1G0g208bHDNT\nR86FZ2jZuRRe+4t3EpLiAiBW/ebDm+qC4hhvk5LBvAGW6/Az6z3eJjBQN8Fo/Yhv\n7g==\n-----END CERTIFICATE-----\n";
const TEST_SERVER_CERTIFICATE: &str = "-----BEGIN CERTIFICATE-----\nMIIBbDCCARKgAwIBAgIJAMwS4tTs0d6yMAoGCCqGSM49BAMCMBkxFzAVBgNVBAMM\nDnl1a2UgdGVzdCByb290MCAXDTI2MTEwNDA4NDA1MFoYDzIxMjYxMDExMDg0MDUw\nWjAUMRIwEAYDVQQDDAkxMjcuMC4wLjEwWTATBgcqhkjOPQIBBggqhkjOPQMBBwNC\nAATHubM1nPCMEtWOgq6R+A+qa6CRD0M8/R3Sxjn0mX8I1L2kYuorctjekDaIf448\nSlqYQNlHDyxafCBOu0mi+MbZo0YwRDAPBgNVHREECDAGhwR/AAABMAwGA1UdEwEB\n/wQCMAAwDgYDVR0PAQH/BAQDAgeAMBMGA1UdJQQMMAoGCCsGAQUFBwMBMAoGCCqG\nSM49BAMCA0gAMEUCIC0sblwbN4PLuOPNFXOqhVpicXsA+qqEVI7imuTAc8VnAiEA\nz2DaaMCV6Texom4GdE4MEK3vFJJXHJz1A6TDdTsS2Co=\n-----END CERTIFICATE-----\n";
const TEST_SERVER_KEY: &str = "-----BEGIN PRIVATE KEY-----\nMIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQgbsZofkPG+78UBJHF\nIaSQYtPEmK8qMkTECacdfs/u8PKhRANCAATHubM1nPCMEtWOgq6R+A+qa6CRD0M8\n/R3Sxjn0mX8I1L2kYuorctjekDaIf448SlqYQNlHDyxafCBOu0mi+MbZ\n-----END PRIVATE KEY-----\n";

#[tokio::test]
async fn ssl_cert_file_decides_whether_a_handshake_succeeds() {
    use rustls::pki_types::pem::PemObject;
    use rustls::pki_types::{CertificateDer, PrivateKeyDer};
    use tokio::io::AsyncReadExt;

    const HANDSHAKE_CHILD: &str = "HTTP_TEST_HANDSHAKE_CHILD";

    let Ok(expected) = std::env::var(HANDSHAKE_CHILD) else {
        let folder = std::env::temp_dir().join(format!("kvik-http-handshake-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let bad_section = format!("-----BEGIN CERTIFICATE-----\n!\n-----END CERTIFICATE-----\n{TEST_ROOT}");
        for (name, roots, expected) in [
            ("root", TEST_ROOT, "trusted"),
            ("bad-section", bad_section.as_str(), "trusted"),
            ("other", TEST_SERVER_CERTIFICATE, "rejected"),
        ] {
            let file = folder.join(format!("{name}.pem"));
            std::fs::write(&file, roots).unwrap();
            let status = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "tests::ssl_cert_file_decides_whether_a_handshake_succeeds"])
                .env(HANDSHAKE_CHILD, expected)
                .env("SSL_CERT_FILE", file)
                .env_remove("SSL_CERT_DIR")
                .stdout(std::process::Stdio::null())
                .status()
                .unwrap();
            assert!(status.success(), "{expected}");
        }
        std::fs::remove_dir_all(&folder).unwrap();
        return;
    };

    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(
            vec![CertificateDer::from_pem_slice(TEST_SERVER_CERTIFICATE.as_bytes()).unwrap()],
            PrivateKeyDer::from_pem_slice(TEST_SERVER_KEY.as_bytes()).unwrap(),
        )
        .unwrap();
    let acceptor = tokio_rustls::TlsAcceptor::from(Arc::new(config));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = tokio::spawn(async move {
        let (tcp, _) = listener.accept().await.unwrap();
        let Ok(mut stream) = acceptor.accept(tcp).await else {
            return;
        };
        let mut seen = Vec::new();
        while !seen.ends_with(b"{}") {
            assert_ne!(stream.read_buf(&mut seen).await.unwrap(), 0);
        }
        stream
            .write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\n\r\nok")
            .await
            .unwrap();
        stream.shutdown().await.unwrap();
    });

    let request = Request {
        body: vec![Bytes::from_static(b"{}")],
        ..Request::new(Method::POST, format!("https://127.0.0.1:{port}/messages"))
    };
    let result = client().send(request).await;
    if expected == "trusted" {
        let mut response = result.unwrap();
        assert_eq!(response.status, StatusCode::OK);
        let mut bytes = Vec::new();
        while let Some(chunk) = response.body.chunk().await {
            bytes.extend_from_slice(&chunk.unwrap());
        }
        assert_eq!(bytes, b"ok");
    } else {
        assert_eq!(
            result.err(),
            Some(Error::Certificate {
                problem: CertificateProblem::UnknownIssuer,
                host: "127.0.0.1".to_owned()
            })
        );
    }
    server.await.unwrap();
}

#[test]
fn url_parses_or_fails_as_bad_url() {
    let target = Target::parse("https://api.example.test/v1/messages?x=1").unwrap();
    assert!(target.tls);
    assert_eq!((target.host.as_str(), target.port), ("api.example.test", 443));
    assert_eq!(target.host_header, "api.example.test");
    assert_eq!(target.path, "/v1/messages?x=1");
    let local = Target::parse("http://[::1]:8080/chat").unwrap();
    assert_eq!((local.host.as_str(), local.port), ("::1", 8080));
    assert_eq!(local.host_header, "[::1]:8080");
    let named = Target::parse("http://user@host:9/x").unwrap();
    assert_eq!((named.host.as_str(), named.port), ("host", 9));
    assert_eq!(named.host_header, "host:9");
    for url in [
        "ftp://host/x",
        "/relative",
        "http://",
        "not a url",
        "http://host:bad/x",
        "http://host:/x",
        "http://host:70000/x",
    ] {
        assert_eq!(Target::parse(url).map(|_| ()), Err(Error::BadUrl), "{url}");
    }
}

#[test]
fn a_presented_name_of_rustls_becomes_the_plain_name() {
    assert_eq!(plain_name("DnsName(\"example.com\")"), "example.com");
    assert_eq!(plain_name("IpAddress(192.0.2.1)"), "192.0.2.1");
    assert_eq!(plain_name("DirectoryName"), "DirectoryName");
}

#[test]
fn io_errors_map_to_errors() {
    let tls = io::Error::new(io::ErrorKind::InvalidData, rustls::Error::DecryptError);
    assert_eq!(io_error(&tls), Error::ConnectionLost(None));
    let chunk = io::Error::new(io::ErrorKind::InvalidData, "invalid chunk size");
    assert_eq!(io_error(&chunk), Error::MalformedResponse);
    let numbered = io::Error::from_raw_os_error(4242);
    assert_eq!(
        io_error(&numbered),
        Error::ConnectionLost(Some(4242)),
        "the error number is carried"
    );
}
