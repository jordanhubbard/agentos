// SPDX-License-Identifier: BSD-2-Clause
//! Real curl, a private TLS endpoint and the guest profile CLI.
#![cfg(target_os = "linux")]
use anyhow::{ensure, Result};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{BufRead, BufReader, Read, Seek, Write},
    net::TcpListener,
    process::{Command, Stdio},
    thread::sleep,
    time::{Duration, Instant},
};

// Serve a deliberately incomplete body until curl closes the connection.
// Waiting for the client instead of sleeping avoids relying on retry timing.
fn serve(
    listener: TcpListener,
    server: openssl::ssl::SslAcceptor,
    mut dvd: Option<fs::File>,
    root: &std::path::Path,
) -> Result<()> {
    listener.set_nonblocking(true)?;
    let deadline = Instant::now() + Duration::from_secs(90);
    let split = 3usize << 30;
    let size = match &dvd {
        Some(f) => usize::try_from(f.metadata()?.len())?,
        None => MEDIA.len(),
    };
    // Expected requested offset, actual response offset, bytes, stall.
    // A zero requested offset means no Range header at all.
    let small = [
        // A declared overrun, then a range that fits in isolation but
        // would exceed the file budget when appended to the first half.
        (0, 0, b"guest media fixture\n!".as_slice(), false),
        (0, 0, &MEDIA[..10], true),
        (10, 10, b"a fixture\n!", false),
        (0, 0, b"incorrect".as_slice(), false),
        // Exhaust the attempt budget while making partial progress.
        (0, 0, &MEDIA[..3], true),
        (3, 3, &MEDIA[3..6], true),
        (6, 6, &MEDIA[6..9], true),
        // A changed suffix must fail the complete digest check.
        (0, 0, &MEDIA[..7], true),
        (7, 7, &[b'!'; MEDIA.len() - 7], false),
        // Short successful ranges cannot extend the attempt budget.
        (0, 0, &MEDIA[..2], true),
        (2, 2, &MEDIA[2..6], false),
        (6, 6, &MEDIA[6..13], false),
        // The advertised range exceeds the actual payload by one.
        (0, 0, &MEDIA[..9], true),
        (9, 9, &MEDIA[9..12], false),
        // A server that ignores Range requires one fresh full GET.
        (0, 0, &MEDIA[..8], true),
        (8, 0, MEDIA, false),
        (0, 0, MEDIA, false),
        // The server honors Range but caps a successful response.
        (0, 0, &MEDIA[..4], true),
        (4, 4, &MEDIA[4..11], false),
        (11, 11, &MEDIA[11..], false),
        // Two interrupted responses, then just the final byte.
        (0, 0, &MEDIA[..5], true),
        (5, 5, &MEDIA[5..MEDIA.len() - 1], true),
        (
            MEDIA.len() - 1,
            MEDIA.len() - 1,
            &MEDIA[MEDIA.len() - 1..],
            false,
        ),
    ];
    let cap = 64usize << 20;
    let large = [
        (0, 0, &[][..], true),
        (split, split, &[][..], false),
        (split + cap, split + cap, &[][..], false),
    ];
    let transfers = if dvd.is_some() {
        &large[..]
    } else {
        &small[..]
    };
    for (attempt, &(want, start, data, stall)) in transfers.iter().enumerate() {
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
        let mut ranges = Vec::new();
        while line != "\r\n" {
            line.clear();
            ensure!(request.read_line(&mut line)? > 0);
            if let Some((key, value)) = line.split_once(':') {
                if key.eq_ignore_ascii_case("range") {
                    ranges.push(value.trim().to_owned());
                }
            }
        }
        ensure!(
            if want == 0 {
                ranges.is_empty()
            } else {
                ranges == [format!("bytes={want}-")]
            },
            "transfer {attempt} expected offset {want}, got {ranges:?}"
        );
        let overflow = start == 10 && dvd.is_none();
        // Retain the inode outside the cache to inspect the actual downloader
        // write bound even after a rejected transfer has been unlinked.
        if dvd.is_none() && (attempt == 0 || overflow) {
            let mut files = fs::read_dir(root.join("cache"))?;
            let tmp = files.next().unwrap()?;
            ensure!(files.next().is_none() && tmp.metadata()?.len() == start as u64);
            fs::hard_link(tmp.path(), root.join(format!("partial-{start}")))?;
        }
        let end = if overflow { size + 1 } else { size };
        if start == 0 {
            write!(tls, "HTTP/1.1 200 OK\r\n")?;
        } else {
            write!(
                tls,
                "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {start}-{}/{}\r\n",
                if dvd.is_some() && start == split {
                    split + cap - 1
                } else if start == 9 && !stall {
                    start + data.len()
                } else if !stall && !data.is_empty() {
                    start + data.len() - 1
                } else {
                    end - 1
                },
                end
            )?;
        }
        let length = if dvd.is_some() && start == split {
            cap
        } else if stall || dvd.is_some() {
            size - start
        } else {
            data.len()
        };
        if overflow {
            write!(
                tls,
                "Transfer-Encoding: chunked\r\nConnection: close\r\n\r\n{length:x}\r\n"
            )?;
        } else {
            write!(tls, "Content-Length: {length}\r\nConnection: close\r\n\r\n")?;
        }
        let sent = if let Some(file) = dvd.as_mut() {
            ensure!(file.stream_position()? == start as u64);
            let count = if stall { split } else { length };
            ensure!(std::io::copy(&mut file.take(count as u64), &mut tls)? == count as u64);
            count
        } else {
            tls.write_all(data)?;
            if overflow {
                tls.write_all(b"\r\n0\r\n\r\n")?;
            }
            data.len()
        };
        tls.flush()?;
        println!(
            "transfer {} requested {want}, served from {start}, sent {} of {} bytes",
            attempt + 1,
            sent,
            length
        );
        if stall && dvd.is_some() {
            // A fast multi-GiB burst can keep curl's moving average high
            // beyond the server timeout. Close this short response explicitly.
            tls.shutdown()?;
        } else if stall {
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
    staging(None)
}

const FREEBSD: &str = include_str!("../../guest-profiles/freebsd.toml");

fn dvd_path(profile: &toml::Value) -> std::path::PathBuf {
    let cache = std::env::var_os("AGENTOS_ISO_DIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::path::PathBuf::from(std::env::var_os("HOME").unwrap()).join(".cache/agentos/isos")
        });
    cache.join(
        profile["host"]["acquire"][0]["args"]["cache_name"]
            .as_str()
            .unwrap(),
    )
}

#[test]
#[ignore = "requires cached FreeBSD DVD, bsdtar and llvm-objcopy"]
fn pinned_freebsd_kernel() -> Result<()> {
    let profile: toml::Value = toml::from_str(FREEBSD)?;
    let dvd = dvd_path(&profile).canonicalize()?;
    let pin = profile["artifacts"]["kernel"]["sha256"].as_str().unwrap();
    let name = profile["host"]["acquire"][1]["args"]["output"]
        .as_str()
        .unwrap();
    let lab = tempfile::tempdir()?;
    let root = lab.path();
    let output = root.join("staged");
    let kernel = output.join(name);
    let stamp = output.join(format!("{name}.source"));
    let run = |recipe: &str, failure: Option<&str>| -> Result<()> {
        fs::write(root.join("freebsd.toml"), recipe)?;
        let result = Command::new(env!("CARGO_BIN_EXE_xtask"))
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .args(["fetch-guest", "--profile", "freebsd.toml", "--profile-root"])
            .arg(root)
            .arg("--output-dir")
            .arg(&output)
            .env("AGENTOS_FREEBSD_IMAGE", &dvd)
            .env("AGENTOS_COPY_ISOS", "0")
            .output()?;
        let stdout = String::from_utf8_lossy(&result.stdout);
        let stderr = String::from_utf8_lossy(&result.stderr);
        println!("{stdout}{stderr}");
        if let Some(reason) = failure {
            ensure!(
                !result.status.success()
                    && stderr.contains(reason)
                    && !stdout.contains("assets ready")
            );
        } else {
            ensure!(result.status.success() && stdout.contains("assets ready"));
            ensure!(format!("{:x}", Sha256::digest(fs::read(&kernel)?)) == pin);
        }
        Ok(())
    };
    run(
        &FREEBSD.replace(pin, &"1".repeat(64)),
        Some("SHA-256 mismatch"),
    )?;
    ensure!(!kernel.try_exists()? && !stamp.try_exists()?);
    let mut small = profile.clone();
    small["artifacts"]["kernel"]["max_bytes"] = toml::Value::Integer(4096);
    let limited = toml::to_string(&small)?;
    run(&limited, Some("ELF image exceeds kernel limit"))?;
    ensure!(!kernel.try_exists()? && !stamp.try_exists()?);
    run(FREEBSD, None)?;
    run(FREEBSD, None)?;
    run(&limited, Some("invalid cached ELF image type or size"))?;
    let identity = fs::read(&stamp)?;
    let original = fs::metadata(&kernel)?.modified()?;
    let saved = root.join("saved.source");
    fs::rename(&stamp, &saved)?;
    std::os::unix::fs::symlink(&saved, &stamp)?;
    run(FREEBSD, Some("invalid guest source stamp"))?;
    ensure!(stamp.is_symlink() && fs::read(&saved)? == identity);
    fs::remove_file(&stamp)?;
    ensure!(Command::new("mkfifo").arg(&stamp).status()?.success());
    run(FREEBSD, Some("invalid guest source stamp"))?;
    use std::os::unix::fs::FileTypeExt;
    ensure!(fs::symlink_metadata(&stamp)?.file_type().is_fifo());
    ensure!(fs::metadata(&kernel)?.modified()? == original);
    fs::remove_file(&stamp)?;
    fs::write(&stamp, b"stale")?;
    run(FREEBSD, None)?;
    ensure!(fs::read(&stamp)? == identity);
    let mut bytes = fs::read(&kernel)?;
    bytes[3] ^= 1;
    fs::write(&kernel, &bytes)?;
    run(FREEBSD, Some("SHA-256 mismatch"))?;
    ensure!(fs::read(&stamp)? == identity && fs::read(&kernel)? == bytes);
    Ok(())
}

#[test]
#[ignore = "requires cached FreeBSD DVD and 4 GiB scratch"]
fn resume_freebsd_dvd() -> Result<()> {
    let profile: toml::Value = toml::from_str(FREEBSD)?;
    let args = &profile["host"]["acquire"][0]["args"];
    let mut file = fs::File::open(dvd_path(&profile))?;
    let mut digest = Sha256::new();
    ensure!(std::io::copy(&mut file, &mut digest)? > 3u64 << 30);
    let hash = format!("{:x}", digest.finalize());
    ensure!(args["sha256"].as_str() == Some(hash.as_str()));
    file.rewind()?;
    staging(Some((file, hash)))
}

fn staging(dvd: Option<(fs::File, String)>) -> Result<()> {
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
    let (file, hash) = match dvd {
        Some((file, hash)) => (Some(file), hash),
        None => (None, format!("{:x}", Sha256::digest(MEDIA))),
    };
    let full = file.is_some();
    let limit = if let Some(f) = &file {
        f.metadata()?.len()
    } else {
        MEDIA.len() as u64
    };
    let scratch = root.to_owned();
    let worker = std::thread::spawn(move || serve(listener, server, file, &scratch));

    // Limit the fixture to acquisition. Production media and hash stay untouched.
    let original = include_str!("../../guest-profiles/freebsd.toml");
    let (prefix, _) = original.split_once("[[host.acquire]]").unwrap();
    let bytes = MEDIA;
    fs::write(
        root.join("fixture.toml"),
        format!(
            r#"{prefix}
[[host.acquire]]
action = "stage-url"
args = {{ cache_name = "disk.iso", output = "stage.iso", url = "https://{addr}/disk.iso", sha256 = "{hash}", max_bytes = "{limit}" }}
"#
        ),
    )?;
    let fetch = |copy: bool, transfer_failure: bool, watchdog: bool| -> Result<bool> {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_xtask"));
        cmd.env_remove("AGENTOS_MEDIA_STALL_SECONDS");
        if watchdog {
            cmd.env("AGENTOS_MEDIA_STALL_SECONDS", "1");
        }
        let result = cmd
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .args(["fetch-guest", "--profile", "fixture.toml", "--profile-root"])
            .arg(root)
            .arg("--output-dir")
            .arg(&output)
            .env("AGENTOS_ISO_DIR", &cache)
            .env("AGENTOS_COPY_ISOS", if copy { "1" } else { "0" })
            .env("CURL_HOME", root)
            .env("CURL_CA_BUNDLE", root.join("cert.pem"))
            .env("NO_PROXY", "127.0.0.1")
            .env("no_proxy", "127.0.0.1")
            .output()?;
        println!("{}", String::from_utf8_lossy(&result.stdout));
        if !result.status.success() {
            let err = String::from_utf8_lossy(&result.stderr);
            ensure!(
                err.contains(if transfer_failure {
                    "ISO download failed"
                } else {
                    "SHA-256 mismatch"
                }),
                "{err}"
            );
        }
        Ok(result.status.success())
    };
    let run = |copy, transfer_failure| fetch(copy, transfer_failure, true);
    let stage = output.join("stage.iso");
    if full {
        let result = run(false, false);
        worker.join().unwrap()?;
        ensure!(result?);
        ensure!(fs::canonicalize(stage)? == fs::canonicalize(cache.join("disk.iso"))?);
        return Ok(());
    }

    for offset in [0, 10] {
        ensure!(
            !fetch(false, true, offset != 0)?
                && fs::read_dir(&cache)?.count() == 0
                && fs::symlink_metadata(&stage).is_err()
        );
        let written = fs::metadata(root.join(format!("partial-{offset}")))?.len();
        println!("rejected transfer from {offset} retained {written} bytes, limit {limit}");
        ensure!((offset..=limit).contains(&written));
    }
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
    ensure!(
        !run(false, false)?
            && fs::read_dir(&cache)?.count() == 0
            && fs::symlink_metadata(&stage).is_err()
    );
    for _ in 0..2 {
        ensure!(
            !run(false, true)?
                && fs::read_dir(&cache)?.count() == 0
                && fs::symlink_metadata(&stage).is_err()
        );
    }
    ensure!(run(false, false)? && fs::read(&stage)? == bytes && fs::read_dir(&cache)?.count() == 1);
    fs::remove_file(&stage)?;
    fs::remove_file(cache.join("disk.iso"))?;
    ensure!(run(false, false)? && fs::read(&stage)? == bytes && fs::read_dir(&cache)?.count() == 1);
    fs::remove_file(&stage)?;
    fs::remove_file(cache.join("disk.iso"))?;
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
