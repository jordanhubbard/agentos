//! Loopback lab identities. Only Linux has the three distinct API IPs.
//! Peer IPs stay at localhost for etcd's reverse source-address checks.
use super::*;
use std::net::{IpAddr, Ipv4Addr};

pub(super) fn address(i: usize) -> Ipv4Addr {
    if cfg!(target_os = "linux") && i < 3 {
        Ipv4Addr::new(127, 0, 0, 1 + i as u8)
    } else {
        Ipv4Addr::LOCALHOST
    }
}
pub(super) fn is_api(ip: IpAddr) -> bool {
    (0..3).any(|i| ip == address(i))
}

pub(super) fn issue(run: &Run, dir: &Path) -> Result<()> {
    // Keep the public API bundle's old name for delegated clients.
    for (role, bundle, usage) in [
        ("api", "member.crt", "serverAuth"),
        ("peer", "peers.pem", "serverAuth,clientAuth"),
    ] {
        let mut trust = File::create_new(dir.join(bundle))?;
        for i in 0..3 {
            let label = format!("{role}-{i}");
            let ip = if role == "api" {
                address(i)
            } else {
                Ipv4Addr::LOCALHOST
            };
            let cert = dir.join(format!("{label}.crt"));
            run.step(
                &label,
                command("openssl")
                    .args([
                        "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "1", "-subj",
                    ])
                    .arg(format!("/CN={label}"))
                    .args(["-addext", "basicConstraints=critical,CA:FALSE", "-addext"])
                    .arg(format!("extendedKeyUsage={usage}"))
                    .arg("-addext")
                    .arg(format!("subjectAltName=IP:{ip}"))
                    .arg("-keyout")
                    .arg(dir.join(format!("{label}.key")))
                    .arg("-out")
                    .arg(&cert),
                20,
            )?;
            trust.write_all(&fs::read(cert)?)?;
        }
    }
    Ok(())
}

#[cfg(target_os = "linux")]
pub(super) fn rotate(run: &Run, dir: &Path) -> Result<()> {
    // Called only after every process has been killed and waited for.
    // Keep superseded material private for stale-credential probes.
    let retired = dir.join("retired");
    fs::create_dir(&retired)?;
    for bundle in ["member.crt", "peers.pem"] {
        fs::rename(dir.join(bundle), retired.join(bundle))?;
    }
    for i in 0..3 {
        for role in ["api", "peer"] {
            for suffix in ["crt", "key"] {
                let name = format!("{role}-{i}.{suffix}");
                fs::rename(dir.join(&name), retired.join(name))?;
            }
        }
    }
    issue(run, dir)
}

#[cfg(target_os = "linux")]
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Phase {
    Startup,
    Restart,
    Rotated,
}

#[cfg(target_os = "linux")]
pub(super) fn observe(run: &Run, store: &Cluster, phase: Phase) -> Result<()> {
    use openssl::{
        ssl::{HandshakeError, SslConnector, SslFiletype, SslMethod},
        x509::{store::X509StoreBuilder, X509},
    };
    use sha2::{Digest, Sha256};
    use std::net::{SocketAddr, TcpStream};
    let dir = store.private.path();
    let clients = &store.endpoints;
    let peers = &store.peer_endpoints;
    let prefix = match phase {
        Phase::Startup => "n",
        Phase::Restart => "restart-n",
        Phase::Rotated => "restart-",
    };
    let mut seen = std::collections::HashSet::new();
    let mut retired = std::collections::HashSet::new();
    if phase == Phase::Rotated {
        for bundle in ["member.crt", "peers.pem"] {
            for leaf in X509::stack_from_pem(&fs::read(dir.join("retired").join(bundle))?)? {
                retired.insert(leaf.public_key()?.public_key_to_der()?);
            }
        }
        ensure!(retired.len() == 6, "missing retired keys");
    }
    for (role, endpoints, user, bundle) in [
        ("api", clients, "controller", "member.crt"),
        ("peer", peers, "peer-0", "peers.pem"),
    ] {
        let mut pins = X509StoreBuilder::new()?;
        for leaf in X509::stack_from_pem(&fs::read(dir.join(bundle))?)? {
            pins.add_cert(leaf)?;
        }
        let mut ctx = SslConnector::builder(SslMethod::tls_client())?;
        ctx.set_cert_store(pins.build());
        ctx.set_certificate_file(dir.join(format!("{user}.crt")), SslFiletype::PEM)?;
        ctx.set_private_key_file(dir.join(format!("{user}.key")), SslFiletype::PEM)?;
        ctx.check_private_key()?;
        let ctx = ctx.build();
        for (i, url) in endpoints.iter().enumerate() {
            let addr: SocketAddr = url
                .strip_prefix("https://")
                .context("expected HTTPS")?
                .parse()?;
            let socket = || -> Result<TcpStream> {
                let deadline = Duration::from_secs(4);
                let s = TcpStream::connect_timeout(&addr, deadline)?;
                s.set_read_timeout(Some(deadline))?;
                s.set_write_timeout(Some(deadline))?;
                Ok(s)
            };
            let mut stream = ctx.connect(&addr.ip().to_string(), socket()?)?;
            let cert = stream
                .ssl()
                .peer_certificate()
                .context("no server identity")?;
            let expected = X509::from_pem(&fs::read(dir.join(format!("{role}-{i}.crt")))?)?;
            ensure!(
                cert.to_der()? == expected.to_der()?,
                "server identity mismatch"
            );
            let hash = format!(
                "{:x}",
                Sha256::digest(cert.public_key()?.public_key_to_der()?)
            );
            ensure!(seen.insert(hash.clone()), "reused member public key");
            ensure!(
                !retired.contains(&cert.public_key()?.public_key_to_der()?),
                "retired key reused"
            );
            if role == "peer" {
                // Read a real peer response. A TLS 1.3 client can complete
                // connect before the server has accepted its certificate.
                stream.write_all(b"GET /members HTTP/1.0\r\nHost: localhost\r\n\r\n")?;
                let mut response = String::new();
                BufReader::new(&mut stream).read_line(&mut response)?;
                ensure!(
                    response.starts_with("HTTP/1.0 200 ") || response.starts_with("HTTP/1.1 200 "),
                    "peer did not serve members: {response}"
                );
                let log = run.dir.join(format!("{prefix}{i}.log"));
                deny_client(&log, dir, Listener::Peer, "controller", socket()?)?;
                if phase == Phase::Rotated {
                    deny_client(
                        &log,
                        dir,
                        Listener::Peer,
                        &format!("retired/peer-{i}"),
                        socket()?,
                    )?;
                }
            }
            let _ = stream.shutdown();
            if role == "api" {
                let other = address((i + 1) % 3).to_string();
                match ctx.connect(&other, socket()?) {
                    Err(HandshakeError::Failure(s))
                        if s.ssl().verify_result().error_string() == "IP address mismatch" => {}
                    _ => bail!("missing API address rejection"),
                }
            }
            let denied = if role == "api" {
                "wrong-ip"
            } else {
                "controller"
            };
            run.event(
                json!({"transport":role,"voter":i,"url":url,"spki_sha256":hash,"denied":denied,
                    "generation":format!("{phase:?}"), "retired_peer_denied":role=="peer" && phase==Phase::Rotated}),
            )?;
        }
    }
    ensure!(seen.len() == 6, "incomplete listener coverage");
    Ok(())
}

#[cfg(target_os = "linux")]
#[derive(Clone, Copy)]
pub(super) enum Listener {
    Peer,
    Api,
}

#[cfg(target_os = "linux")]
pub(super) fn deny_client(
    log: &Path,
    dir: &Path,
    listener: Listener,
    client: &str,
    socket: std::net::TcpStream,
) -> Result<()> {
    use openssl::ssl::{SslConnector, SslFiletype, SslMethod};
    use std::io::Read;
    let mut ctx = SslConnector::builder(SslMethod::tls_client())?;
    let bundle = match listener {
        Listener::Peer => "peers.pem",
        Listener::Api => "member.crt",
    };
    ctx.set_ca_file(dir.join(bundle))?;
    ctx.set_certificate_file(dir.join(format!("{client}.crt")), SslFiletype::PEM)?;
    ctx.set_private_key_file(dir.join(format!("{client}.key")), SslFiletype::PEM)?;
    ctx.check_private_key()?;
    let offset = log.metadata()?.len() as usize;
    let src = socket.local_addr()?.to_string();
    if let Ok(mut conn) = ctx
        .build()
        .connect(&socket.peer_addr()?.ip().to_string(), socket)
    {
        if conn
            .write_all(b"GET /members HTTP/1.0\r\nHost: localhost\r\n\r\n")
            .is_ok()
        {
            ensure!(
                !matches!(conn.read(&mut [0u8; 1]), Ok(1)),
                "unexpected listener response to {client}"
            );
        }
    }
    for _ in 0..50 {
        let bytes = fs::read(log)?;
        let window = bytes.get(offset..).context("truncated voter log")?;
        if window
            .split(|b| *b == b'\n')
            .any(|line| issuer_denial(line, &src, listener))
        {
            return Ok(());
        }
        sleep(Duration::from_millis(10));
    }
    bail!(
        "no issuer rejection of {client} for {src} in {}",
        log.display()
    )
}

#[cfg(target_os = "linux")]
fn issuer_denial(line: &[u8], src: &str, listener: Listener) -> bool {
    let msg = match listener {
        Listener::Peer => "rejected connection on peer endpoint",
        Listener::Api => "rejected connection on client endpoint",
    };
    serde_json::from_slice::<Value>(line).is_ok_and(|v| {
        v["remote-addr"] == src
            && v["msg"] == msg
            && v["error"]
                .as_str()
                .is_some_and(|s| s.contains("x509: certificate signed by unknown authority"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(target_os = "linux")]
    #[test]
    fn denial_requires_probe_socket_and_peer_verifier() {
        let source = "127.0.0.1:40123";
        let mut row = json!({"remote-addr":source,"msg":"rejected connection on peer endpoint",
            "error":"tls: failed to verify certificate: x509: certificate signed by unknown authority"});
        let matches = |v: &Value| issuer_denial(v.to_string().as_bytes(), source, Listener::Peer);
        assert!(matches(&row));
        assert!(!issuer_denial(
            row.to_string().as_bytes(),
            "127.0.0.1:40124",
            Listener::Peer
        ));
        row["msg"] = json!("rejected connection on client endpoint");
        assert!(issuer_denial(
            row.to_string().as_bytes(),
            source,
            Listener::Api
        ));
        assert!(!issuer_denial(
            row.to_string().as_bytes(),
            "127.0.0.1:40124",
            Listener::Api
        ));
        assert!(!matches(&row));
        row["msg"] = json!("rejected connection on peer endpoint");
        row["error"] = json!("broken pipe");
        assert!(!matches(&row));
    }
    #[test]
    fn only_configured_loopback_addresses() {
        for i in 0..3 {
            assert!(is_api(address(i).into()));
        }
        for s in [
            "127.0.0.4",
            "127.1.0.1",
            "192.0.2.1",
            "::1",
            "::ffff:127.0.0.1",
        ] {
            assert!(!is_api(s.parse().unwrap()));
        }
    }
}
