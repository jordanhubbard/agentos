//! A random header identifies this run's disposable disk before any write.
//! Use only the unpartitioned tail beyond the pinned installer.
use super::*;
use sha2::{Digest, Sha256};
use std::io::Read;
use std::os::unix::fs::FileExt;

const SIZE: u64 = 4 << 30;
const BLOCK: usize = 4096;
const OFFSET: u64 = 3 << 30;
const HEADER: u64 = OFFSET / BLOCK as u64;
const DATA: u64 = HEADER + 1;
fn sha(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}
fn valid(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit())
}
fn request(trial: &str, rocky: bool) -> Result<String> {
    let (phase, guard) = trial.split_once('-').context("disk trial")?;
    ensure!(valid(guard), "invalid disk guard");
    let root = if rocky { "" } else { "sudo -n " };
    let write = format!(
        "of=/dev/vda bs={BLOCK} seek={DATA} count=1 oflag=direct conv=notrunc,fsync status=none"
    );
    let command = match phase {
        "write" => format!("head -c {BLOCK} /dev/urandom >/tmp/witness && \
            {root}dd if=/tmp/witness {write} && a=$(sha256sum /tmp/witness)"),
        "deny" => format!("a=$(rd {DATA}) && ! LC_ALL=C {root}dd if=/dev/zero {write} 2>/tmp/denial && \
            cat /tmp/denial && grep -Eq 'Read-only file system|Input/output error|Operation not permitted' /tmp/denial"),
        _ => bail!("invalid disk phase"),
    };
    Ok(format!("set -o pipefail; rd() {{ {root}dd if=/dev/vda bs={BLOCK} skip=\"$1\" count=1 iflag=direct status=none | sha256sum; }}; \
        g=$(rd {HEADER}) && test \"${{g%% *}}\" = {guard} && \
        d=$(cat /sys/block/vda/dev) && m=${{d%:*}} && test \"$d\" = \"$m:0\" && \
        test ! -e /sys/block/vdb && test ! -e /sys/dev/block/$m:16 && \
        {root}mknod /dev/aos-other b $m 16 && \
        ! {root}env LC_ALL=C dd if=/dev/zero of=/dev/aos-other count=1 conv=nocreat,notrunc 2>/tmp/other && \
        grep -F 'No such device' /tmp/other && {command} && \
        b=$(rd {DATA}) && test \"${{a%% *}}\" = \"${{b%% *}}\" && \
        printf '%s-%s:%s:end\\n' disk {phase} \"${{b%% *}}\"\r"))
}

fn witness(data: &[u8], phase: &str) -> Result<Option<String>> {
    let text = String::from_utf8_lossy(data);
    let Some(last) = text.rfind('\n') else {
        return Ok(None);
    };
    let prefix = format!("disk-{phase}:");
    let Some((_, rest)) = text[..=last].split_once(&prefix) else {
        return Ok(None);
    };
    let Some((value, _)) = rest.split_once(":end") else {
        return Ok(None);
    };
    ensure!(valid(value), "invalid witness");
    Ok(Some(value.to_owned()))
}

pub(in crate::cmd_test) fn exercise(
    stream: &mut UnixStream,
    log: &Path,
    deadline: Instant,
    trial: &str,
    rocky: bool,
) -> Result<String> {
    let cmd = request(trial, rocky)?;
    let phase = trial.split_once('-').unwrap().0;
    stream.write_all(cmd.as_bytes())?;
    let mut out = File::options()
        .append(true)
        .open(log.with_extension("console.log"))?;
    let mut data = Vec::new();
    let end = deadline.min(Instant::now() + Duration::from_secs(45));
    while Instant::now() < end && data.len() < 65536 {
        let mut buf = [0; 4096];
        let n = match stream.read(&mut buf) {
            Ok(0) => bail!("guest disconnected during disk trial"),
            Ok(n) => n,
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::Interrupted
                ) =>
            {
                sleep(Duration::from_millis(10));
                continue;
            }
            Err(e) => return Err(e.into()),
        };
        out.write_all(&buf[..n])?;
        data.extend_from_slice(&buf[..n]);
        if let Some(value) = witness(&data, phase)? {
            return Ok(value);
        }
    }
    bail!("no {phase} proof from guest")
}

fn verify(iso: &Path, disk: &Path, guard: &[u8], value: &str) -> Result<()> {
    let source = File::open(iso)?;
    let len = source.metadata()?.len();
    let target = File::open(disk)?;
    ensure!(
        len < OFFSET && target.metadata()?.len() == SIZE,
        "wrong disk geometry"
    );
    let mut a = vec![0u8; 1 << 20];
    let mut b = a.clone();
    let mut pos = 0;
    while pos < SIZE {
        a.fill(0);
        if pos < len {
            let n = (len - pos).min(a.len() as u64) as usize;
            source.read_exact_at(&mut a[..n], pos)?;
        }
        target.read_exact_at(&mut b, pos)?;
        if pos == OFFSET {
            a[..BLOCK].copy_from_slice(guard);
            let proof = &b[BLOCK..2 * BLOCK];
            ensure!(
                sha(proof) == value && proof.iter().any(|&v| v != 0),
                "host witness mismatch"
            );
            a[BLOCK..2 * BLOCK].copy_from_slice(proof);
        }
        ensure!(a == b, "unexpected disk change near byte {pos}");
        pos += a.len() as u64;
    }
    Ok(())
}

pub(super) fn test(run: &Run, rocky: bool) -> Result<Value> {
    let (name, profile, digest) = if rocky {
        (
            "rocky",
            "rocky-amd64-media.toml",
            "56772c6c07464ea8e55b64cb5ec2448d16e1b4673b8041678dacfd540131401c",
        )
    } else {
        (
            "nixos",
            "nixos-amd64-pci.toml",
            "e5af03c4566327c5889cefb327aeadfd657435a45e759bbcaceb52b410b9ac77",
        )
    };
    let exe = std::env::current_exe()?;
    run.step(
        "fetch",
        Command::new(&exe).args(["fetch-guest", "--profile", profile]),
        600,
    )?;
    let iso = run
        .root
        .join(format!("_build/guest-images/{name}/medium.iso"));
    let disk = run.dir.join("private.raw");
    ensure!(
        iso.metadata()?.len() < OFFSET
            && output(Command::new("sha256sum").arg(&iso))?
                .split_whitespace()
                .next()
                == Some(digest),
        "unexpected installer"
    );
    super::super::stage_arch_install_disk(&iso, &disk, SIZE)?;
    let mut guard = [0; BLOCK];
    File::open("/dev/urandom")?.read_exact(&mut guard)?;
    let f = File::options().write(true).open(&disk)?;
    f.write_all_at(&guard, OFFSET)?;
    f.sync_all()?;
    drop(f);
    let other = run.dir.join("unassigned.raw");
    let mut data = vec![0; 1 << 20];
    File::open("/dev/urandom")?.read_exact(&mut data)?;
    let mut file = File::create_new(&other)?;
    file.write_all(&data)?;
    file.sync_all()?;
    drop(file);
    let mut written = None;
    let mut pids = Vec::new();
    for phase in ["write", "deny"] {
        let mut cmd = Command::new(&exe);
        cmd.env(
            "AOS_TEST_MEDIA_LOAD",
            format!("disk-{phase}-{}", sha(&guard)),
        )
        .env("AOS_TEST_HIDE_POPCNT", "0")
        .args([
            "qemu-test",
            "--board",
            "x86_64_generic_vtx",
            "--guest-os",
            "none",
            "--assert-vmx-exit",
            "--assert-firmware-reset",
            "--assert-x86-linux-login",
            "--x86-boot-profile",
            profile,
            "--x86-block-image",
        ])
        .arg(&disk)
        .arg("--x86-secondary-block-image")
        .arg(&other)
        .arg("--x86-secondary-block-write")
        .args(["--timeout-secs", "360"]);
        if phase == "write" {
            cmd.arg("--x86-block-write");
        }
        let result = run.step(phase, &mut cmd, 900);
        let log = fs::read_to_string(run.dir.join(format!("{phase}.log")))?;
        if let Some(path) = log
            .lines()
            .find_map(|l| l.strip_prefix("[xtask:test] Intel Linux console transcript: "))
        {
            let path = fs::canonicalize(path)?;
            ensure!(
                path.starts_with(fs::canonicalize(run.root.join("_build/tmp"))?),
                "invalid console path"
            );
            fs::copy(path, run.dir.join(format!("{phase}.console")))?;
        }
        ensure!(fs::read(&other)? == data, "unassigned disk changed");
        result?;
        ensure!(
            log.contains("two host PCI block devices initialized"),
            "secondary medium missing"
        );
        run.event(json!({"phase":phase,"unassigned_sha256":sha(&data),"unassigned_bytes_checked":data.len()}))?;
        let pid = log
            .lines()
            .find_map(|l| l.strip_prefix("[xtask:test] QEMU pid="))
            .context("missing emulator PID")?
            .parse::<u32>()?;
        ensure!(
            pid > 1 && !pids.contains(&pid),
            "missing distinct QEMU launch"
        );
        pids.push(pid);
        let proof = log
            .lines()
            .find_map(|l| l.strip_prefix("[xtask:test] PCI disk witness "))
            .context("missing disk digest")?;
        ensure!(
            valid(proof) && run.dir.join(format!("{phase}.console")).is_file(),
            "missing disk evidence"
        );
        if let Some(old) = &written {
            ensure!(old == proof, "cold boot lost witness");
        }
        verify(&iso, &disk, &guard, proof)?;
        written = Some(proof.to_owned());
        run.event(json!({"phase":phase,"disk_bytes_checked":SIZE,"witness":proof,"qemu_pid":pid,"console_sha256":sha256_file(&run.dir.join(format!("{phase}.console")))?}))?;
    }
    ensure!(
        output(Command::new("sha256sum").arg(&iso))?
            .split_whitespace()
            .next()
            == Some(digest),
        "installer modified"
    );
    Ok(
        json!({"profile":profile,"iso":digest,"witness":written,"boots":2,"installed_root":false,"read_only_denial":true}),
    )
}

#[test]
fn bounded_disk_challenge() {
    let id = sha(b"per run");
    for bad in ["write-", "write-;exit", "bad-a", "deny-123"] {
        assert!(request(bad, false).is_err());
    }
    assert!(request(&format!("override-{id}"), true).is_err());
    for rocky in [false, true] {
        for phase in ["write", "deny"] {
            let command = request(&format!("{phase}-{id}"), rocky).unwrap();
            assert!(command.find(&id).unwrap() < command.find("of=/dev/vda").unwrap());
            assert!(command.find(&id).unwrap() < command.find("mknod").unwrap());
            assert!(command.contains("grep -F 'No such device' /tmp/other &&"));
            let echo = format!("{command}\n");
            assert!(witness(echo.as_bytes(), phase).unwrap().is_none());
            let text = format!("{echo}disk-{phase}:{id}:end\r\n");
            assert_eq!(witness(text.as_bytes(), phase).unwrap(), Some(id.clone()));
            assert_eq!(witness(text.trim_end().as_bytes(), phase).unwrap(), None);
            assert_eq!(witness(text.as_bytes(), "other").unwrap(), None);
        }
    }
    assert!(witness(b"disk-write:123:end\n", "write").is_err());
}
