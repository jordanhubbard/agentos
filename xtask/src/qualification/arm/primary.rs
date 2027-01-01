// SPDX-License-Identifier: BSD-2-Clause
//! Private release lab with only virt's primary UART, including U-Boot.
use super::*;

const READY: &[u8] = b"\r\nAOS-PORT-1\r\n";
const REFUSED: &[u8] = b"AOS hash refused";
fn contains(data: &[u8], token: &[u8]) -> bool {
    data.windows(token.len()).any(|w| w == token)
}

fn trial(root: &Path, mode: &str) -> Result<usize> {
    let dir = root.join("test").join(mode);
    fs::create_dir(&dir)?;
    let run = Run {
        root: repo_root()?,
        dir: dir.clone(),
        start: Instant::now(),
    };
    let sockets = private_dir().tempdir()?;
    let qmp = sockets.path().join("qmp");
    let uart = sockets.path().join("uart");
    let serial = dir.join("primary.tx");
    let image = root.join("qemu_virt_aarch64/agentos.img");
    let direct = mode == "direct";
    let bad = mode == "damaged";
    let mut q = Command::new("qemu-system-aarch64");
    q.args("-machine virt,virtualization=on,secure=off,highmem=off -cpu cortex-a57 -accel tcg -m 2G -smp 1 -nodefaults -display none -monitor none -S -qmp".split_whitespace())
        .arg(format!("unix:{},server=on,wait=off",qmp.display()))
        .arg("-chardev").arg(format!("socket,id=primary,path={},server=on,wait=off,logfile={}",uart.display(),serial.display()))
        .args(["-serial","chardev:primary"]);
    if direct {
        q.arg("-device").arg(format!(
            "loader,file={},addr=0x70000000,cpu-num=0,force-raw=on",
            image.display()
        ));
    } else {
        let disk = root.join(if bad {
            "bad.raw"
        } else {
            "qemu_virt_aarch64.raw"
        });
        q.arg("-bios")
            .arg(root.join("virtboot/u-boot.bin"))
            .arg("-drive")
            .arg(format!(
                "if=none,id=media,format=raw,readonly=on,file={}",
                disk.display()
            ))
            .args(["-device", "virtio-blk-pci,drive=media"]);
    }
    let mut child = run.launch(&mut q, "primary")?;
    let mut monitor = Monitor::open(&qmp, &mut child)?;
    let mut socket = UnixStream::connect(&uart)?;
    socket.set_read_timeout(Some(Duration::from_secs(5)))?;
    socket.set_write_timeout(Some(Duration::from_secs(3)))?;
    monitor.call("cont", json!({}))?;
    let mut prelude = Vec::new();
    loop {
        ensure!(
            prelude.len() < 16384 && run.start.elapsed() < Duration::from_secs(15),
            "no handoff"
        );
        let mut byte = [0];
        socket.read_exact(&mut byte)?;
        prelude.push(byte[0]);
        if prelude.ends_with(READY) || prelude.ends_with(REFUSED) {
            break;
        }
    }
    if bad {
        ensure!(prelude.ends_with(REFUSED));
        sleep(Duration::from_millis(500));
        monitor.quit(&mut child)?;
        let tx = fs::read(serial)?;
        ensure!(!contains(&tx, READY) && !contains(&tx, b"AOS payload matched"));
        run.event(json!({"shutdown":"QMP quit","hash_refusal":true}))?;
        return Ok(0);
    }
    ensure!(prelude.ends_with(READY));
    if direct {
        ensure!(prelude == READY);
    } else {
        ensure!(contains(&prelude, b"AOS payload matched"));
    }
    let mut operator = Operator {
        socket,
        run: &run,
        name: "primary",
        serial: serial.clone(),
        start: run.start,
    };
    operator.exercise()?;
    monitor.quit(&mut child)?;
    let tx = fs::read(serial)?;
    ensure!(
        tx.starts_with(&prelude) && tx.len() == prelude.len() + 260 * 39,
        "unexpected UART output"
    );
    run.event(json!({"shutdown":"QMP quit","image":sha256_file(&image)?,"exhausted":255,"prelude":prelude.len(),"bytes":tx.len()}))?;
    Ok(260)
}

#[test]
#[ignore = "requires test-arm-primary"]
fn handoff() -> Result<()> {
    let root = PathBuf::from(std::env::var("PRIMARY_OUT")?).canonicalize()?;
    ensure!(
        !root.as_os_str().as_encoded_bytes().contains(&b','),
        "invalid QEMU path"
    );
    let out = root.join("test");
    fs::create_dir(&out)?;
    fs::write(out.join("result.json"), br#"{"passed":false}"#)?;
    let exchanges = trial(&root, "direct")? + trial(&root, "damaged")? + trial(&root, "fat")?;
    fs::write(
        out.join("result.json"),
        serde_json::to_vec_pretty(
            &json!({"passed":true,"exchanges":exchanges,"corrupt_refused":true,"physical":false}),
        )?,
    )?;
    Ok(())
}
