//! Writable internal-drive stand-ins. Only disposable regular files under
//! the emulator's private socket directory are eligible for attachment.
use super::*;
use std::io::Read;
const DISKS: [(&str, u8); 2] = [("sata", 0xa5), ("nvme", 0x5a)];
const SIZE: usize = 64 << 20;

pub(super) fn attach(cmd: &mut Command, dir: &Path) -> Result<()> {
    for (name, fill) in DISKS {
        let path = dir.join(name);
        let mut out = File::create_new(&path)?;
        for _ in 0..SIZE / 65536 {
            out.write_all(&[fill; 65536])?;
        }
        out.sync_all()?;
        let device = match name {
            "sata" => "ide-hd,bus=ide.0,drive=sata,bootindex=1,logical_block_size=512,physical_block_size=4096",
            _ => "nvme,drive=nvme,bootindex=2,serial=AOS-TEST,logical_block_size=512,physical_block_size=512",
        };
        cmd.arg("-drive")
            .arg(format!(
                "if=none,id={name},format=raw,file={}",
                path.display().to_string().replace(',', ",,")
            ))
            .args(["-device", device]);
    }
    Ok(())
}

fn unchanged(path: &Path, fill: u8) -> Result<()> {
    let mut f = File::open(path)?;
    ensure!(f.metadata()?.len() == SIZE as u64, "decoy size changed");
    let mut bytes = [0; 65536];
    for i in 0..SIZE / bytes.len() {
        f.read_exact(&mut bytes)?;
        ensure!(
            bytes.iter().all(|b| *b == fill),
            "decoy changed at chunk {i}"
        );
    }
    Ok(())
}

pub(super) fn verify(run: &Run, qmp: &mut Monitor, child: &mut Process, dir: &Path) -> Result<()> {
    qmp.call("stop", json!({}))?;
    let cpus = qmp.call("query-cpus-fast", json!({}))?;
    let memory = qmp.call("query-memory-size-summary", json!({}))?;
    let devices = qmp.call("query-block", json!({}))?;
    let counters = qmp.call("query-blockstats", json!({}))?;
    fs::write(
        run.dir.join("desktop-qmp.json"),
        serde_json::to_vec_pretty(
            &json!({"cpus":cpus,"memory":memory,"devices":devices,"stats":counters}),
        )?,
    )?;
    qmp.quit(child)?;
    ensure!(
        cpus.as_array().is_some_and(|v| v.len() == 8) && memory["base-memory"] == 8589934592u64,
        "wrong desktop topology"
    );
    for i in 0..8 {
        let p = &cpus[i]["props"];
        ensure!(
            p["socket-id"] == 0 && p["core-id"] == i / 2 && p["thread-id"] == i % 2,
            "incorrect CPU topology"
        );
    }
    ensure!(
        devices
            .as_array()
            .context("missing block list")?
            .iter()
            .any(|r| r["device"] == "stick" && r["inserted"]["ro"] == true),
        "missing read-only USB"
    );
    for (name, fill) in DISKS {
        let row = |rows: &Value| -> Result<Value> {
            let mut matches = rows
                .as_array()
                .context("missing device rows")?
                .iter()
                .filter(|r| r["device"] == name);
            let r = matches.next().context("missing internal decoy")?;
            ensure!(matches.next().is_none(), "duplicate internal decoy");
            Ok(r.clone())
        };
        let disk = row(&devices)?;
        ensure!(
            disk["inserted"]["ro"] == false
                && disk["inserted"]["file"] == dir.join(name).to_str().context("disk path")?,
            "incorrect decoy attachment"
        );
        let stats = &row(&counters)?["stats"];
        run.event(json!({"desktop_drive":name,"stats":stats}))?;
        read_only_stats(name, stats)?;
        unchanged(&dir.join(name), fill)?;
    }
    run.event(json!({"desktop_usb":true,"cpus":8,"memory":memory,"checked_bytes_per_drive":SIZE,"unchanged":["sata","nvme"]}))
}

pub(in super::super) fn read_only_stats(name: &str, stats: &Value) -> Result<()> {
    ensure!(
        stats["rd_bytes"].as_u64().is_some_and(|n| n > 0),
        "unobserved {name} disk"
    );
    no_writes(name, stats)
}

pub(in super::super) fn no_writes(name: &str, stats: &Value) -> Result<()> {
    for field in [
        "wr_bytes",
        "wr_operations",
        "failed_wr_operations",
        "invalid_wr_operations",
        "unmap_bytes",
        "unmap_operations",
        "failed_unmap_operations",
        "invalid_unmap_operations",
    ] {
        ensure!(stats[field] == 0, "unexpected {name} {field}");
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strict_scanout() -> Result<()> {
        let mut ppm = b"P6\n1920 1080\n255\n".to_vec();
        for _ in 0..16 {
            for x in 0..1920 {
                ppm.extend_from_slice(if x / 8 % 2 == 0 {
                    &[0, 255, 0]
                } else {
                    &[255, 255, 255]
                });
            }
        }
        assert!(marker(&ppm, 8, true).is_err());
        ppm.resize(17 + 1920 * 1080 * 3, 0);
        assert!(marker(&ppm, 8, true)?);
        assert!(marker(&ppm, 8, false).is_err());
        assert!(!marker(&ppm, 16, true)?);
        ppm[17 + 15 * 1920 * 3 + 511 * 3] = 0;
        assert!(!marker(&ppm, 8, true)?);
        Ok(())
    }

    // Exercise the guest block path. Monitor-side I/O can bypass device accounting.
    #[test]
    #[ignore = "requires NASM, QEMU and SeaBIOS"]
    fn identical_sata_write() -> Result<()> {
        let scratch = private_dir().tempdir()?;
        let dir = scratch.path();
        let run = Run {
            root: dir.to_owned(),
            dir: dir.to_owned(),
            start: Instant::now(),
        };
        fs::write(dir.join("fixture.asm"), include_bytes!("identical.asm"))?;
        run.step(
            "assemble",
            Command::new("nasm").current_dir(dir).args([
                "-f",
                "bin",
                "-o",
                "floppy",
                "fixture.asm",
            ]),
            10,
        )?;
        let mut cmd = Command::new("qemu-system-x86_64");
        cmd.current_dir(dir).args([
            "-machine",
            "q35,accel=tcg",
            "-display",
            "none",
            "-monitor",
            "none",
            "-nic",
            "none",
            "-serial",
            "none",
            "-no-reboot",
            "-qmp",
            "unix:qmp,server=on,wait=off",
            "-global",
            "isa-fdc.bootindexA=0",
            "-drive",
            "if=floppy,readonly=on,file=floppy,format=raw",
        ]);
        attach(&mut cmd, dir)?;
        let mut child = run.launch(&mut cmd, "rewrite")?;
        let mut q = Monitor::open(&dir.join("qmp"), &mut child)?;
        let start = Instant::now();
        let stats = loop {
            let rows = q.call("query-blockstats", json!({}))?;
            let stats = &rows
                .as_array()
                .context("block stats")?
                .iter()
                .find(|r| r["device"] == "sata")
                .context("sata")?["stats"];
            if stats["wr_bytes"] == 512 {
                break stats.clone();
            }
            ensure!(
                start.elapsed() < Duration::from_secs(15),
                "no guest write: {stats}"
            );
            sleep(Duration::from_millis(100));
        };
        q.quit(&mut child)?;
        unchanged(&dir.join("sata"), 0xa5)?;
        let error = read_only_stats("sata", &stats).unwrap_err();
        assert_eq!(error.to_string(), "unexpected sata wr_bytes");
        println!("unchanged SATA fixture refused: {stats}");
        Ok(())
    }
}
