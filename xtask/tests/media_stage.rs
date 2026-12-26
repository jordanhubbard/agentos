// SPDX-License-Identifier: BSD-2-Clause
//! Real curl, a private TLS endpoint and the guest profile CLI.
#![cfg(target_os = "linux")]
use anyhow::{ensure, Result};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    process::{Command, Stdio},
    thread::sleep,
    time::{Duration, Instant},
};

// Serve a deliberately incomplete body until curl closes the connection.
// Waiting for the client instead of sleeping avoids relying on retry timing.
fn serve(listener: TcpListener, server: openssl::ssl::SslAcceptor) -> Result<()> {
    listener.set_nonblocking(true)?;
    let deadline = Instant::now() + Duration::from_secs(45);
    // One corrupt reply, an exhausted three-attempt transfer, then a
    // transient stall and successful retry. Never serve the fixture keys.
    for (attempt, body) in [
        Some(b"incorrect".as_slice()),
        None,
        None,
        None,
        None,
        Some(MEDIA),
    ]
    .into_iter()
    .enumerate()
    {
        let tcp = loop {
            ensure!(Instant::now() < deadline, "missing transfer {attempt}");
            match listener.accept() {
                Ok((stream, _)) => break stream,
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    sleep(Duration::from_millis(10))
                }
                Err(e) => return Err(e.into()),
            }
        };
        tcp.set_nonblocking(false)?;
        tcp.set_read_timeout(Some(Duration::from_secs(6)))?;
        tcp.set_write_timeout(Some(Duration::from_secs(6)))?;
        let mut tls = server.accept(tcp)?;
        let mut request = BufReader::new(&mut tls);
        let mut line = String::new();
        request.read_line(&mut line)?;
        ensure!(line.starts_with("GET /disk.iso HTTP/"));
        while line != "\r\n" {
            line.clear();
            ensure!(request.read_line(&mut line)? > 0);
        }
        let data = body.unwrap_or(b"partial");
        let length = body.map_or(65536, <[u8]>::len);
        write!(
            tls,
            "HTTP/1.1 200 OK\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n"
        )?;
        tls.write_all(data)?;
        tls.flush()?;
        println!(
            "transfer {} sent {} of {} bytes",
            attempt + 1,
            data.len(),
            length
        );
        if body.is_none() {
            let mut buf = [0; 1];
            match tls.ssl_read(&mut buf) {
                Err(e)
                    if e.io_error().is_none_or(|io| {
                        !matches!(
                            io.kind(),
                            std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                        )
                    }) =>
                {
                    ()
                }
                result => anyhow::bail!("client failed to abandon incomplete body: {result:?}"),
            }
        }
    }
    Ok(())
}

const MEDIA: &[u8] = b"guest media fixture\n";

#[test]
#[ignore = "requires OpenSSL and curl"]
fn verified_guest_media() -> Result<()> {
    let lab = tempfile::tempdir()?;
    let root = lab.path();
    let cache = root.join("cache");
    let output = root.join("output");
    ensure!(Command::new("openssl")
        .current_dir(root)
        .args([
            "req",
            "-x509",
            "-newkey",
            "rsa:2048",
            "-nodes",
            "-days",
            "1",
            "-subj",
            "/CN=localhost",
            "-addext",
            "subjectAltName=IP:127.0.0.1",
            "-keyout",
            "key.pem",
            "-out",
            "cert.pem"
        ])
        .stderr(Stdio::null())
        .status()?
        .success());
    use openssl::ssl::{SslAcceptor, SslFiletype, SslMethod};
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let addr = listener.local_addr()?;
    let mut tls = SslAcceptor::mozilla_intermediate(SslMethod::tls())?;
    tls.set_private_key_file(root.join("key.pem"), SslFiletype::PEM)?;
    tls.set_certificate_file(root.join("cert.pem"), SslFiletype::PEM)?;
    let server = tls.build();
    let worker = std::thread::spawn(move || serve(listener, server));

    // Limit the fixture to acquisition. Production media and hash stay untouched.
    let original = include_str!("../../guest-profiles/freebsd.toml");
    let (prefix, _) = original.split_once("[[host.acquire]]").unwrap();
    let bytes = MEDIA;
    let hash = format!("{:x}", Sha256::digest(bytes));
    fs::write(
        root.join("fixture.toml"),
        format!(
            r#"{prefix}
[[host.acquire]]
action = "stage-url"
args = {{ cache_name = "disk.iso", output = "stage.iso", url = "https://{addr}/disk.iso", sha256 = "{hash}" }}
"#
        ),
    )?;
    let run = |copy: bool, stall: bool| -> Result<bool> {
        let result = Command::new(env!("CARGO_BIN_EXE_xtask"))
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .args(["fetch-guest", "--profile", "fixture.toml", "--profile-root"])
            .arg(root)
            .arg("--output-dir")
            .arg(&output)
            .env("AGENTOS_ISO_DIR", &cache)
            .env("AGENTOS_COPY_ISOS", if copy { "1" } else { "0" })
            .env("AGENTOS_MEDIA_STALL_SECONDS", "1")
            .env("CURL_HOME", root)
            .env("CURL_CA_BUNDLE", root.join("cert.pem"))
            .env("NO_PROXY", "127.0.0.1")
            .env("no_proxy", "127.0.0.1")
            .output()?;
        println!("{}", String::from_utf8_lossy(&result.stdout));
        if !result.status.success() {
            let err = String::from_utf8_lossy(&result.stderr);
            ensure!(
                err.contains(if stall {
                    "ISO download failed"
                } else {
                    "SHA-256 mismatch"
                }),
                "{err}"
            );
        }
        Ok(result.status.success())
    };
    let stage = output.join("stage.iso");

    ensure!(
        !run(false, false)?
            && fs::read_dir(&cache)?.count() == 0
            && fs::symlink_metadata(&stage).is_err()
    );
    ensure!(
        !run(false, true)?
            && fs::read_dir(&cache)?.count() == 0
            && fs::symlink_metadata(&stage).is_err()
    );
    ensure!(run(false, false)? && fs::read(&stage)? == bytes && fs::read_dir(&cache)?.count() == 1);
    worker.join().unwrap()?;
    fs::remove_file(&stage)?;
    ensure!(run(false, false)? && fs::read(&stage)? == bytes);
    fs::write(cache.join("disk.iso"), b"corrupted cache")?;
    ensure!(!run(false, false)?);
    fs::write(cache.join("disk.iso"), bytes)?;
    ensure!(stage.is_symlink() && run(true, false)? && !stage.is_symlink());
    fs::write(cache.join("disk.iso"), b"changed after copy")?;
    ensure!(run(true, false)? && fs::read(&stage)? == bytes);
    fs::write(&stage, b"corrupted copy")?;
    ensure!(!run(true, false)?);
    Ok(())
}
