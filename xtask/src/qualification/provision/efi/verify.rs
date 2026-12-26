// Fresh firmware, fresh Block I/O handles, and no writer in the exported image.
use super::*;

fn flip(path: &Path, offset: u64) -> Result<()> {
    let mut disk = File::options().read(true).write(true).open(path)?;
    let mut byte = [0];
    disk.seek(SeekFrom::Start(offset))?;
    disk.read_exact(&mut byte)?;
    disk.seek(SeekFrom::Start(offset))?;
    disk.write_all(&[byte[0] ^ 1])?;
    disk.sync_all()?;
    Ok(())
}

pub(super) fn check(run: &Run, dir: &Path, receipt: &Value) -> Result<Value> {
    let (pc, pc_sha) = provision_record(receipt, "pc99")?;
    let (pi, pi_sha) = provision_record(receipt, "pi5b")?;
    ensure!(
        pc == 8_000_000_000 && pi == 16_000_000_000,
        "expected full desktop kit"
    );
    let layout = Layout {
        pc,
        pi,
        pc_sha,
        pi_sha,
    };
    let writer = build(&run.child("writer")?, dir, Some(&layout))?;
    let image = compile(run, dir, Some(&layout), Program::Verify)?;
    let digest = sha256_file(&image)?;
    ensure!(
        digest != sha256_file(&writer)?,
        "writer exported as verifier"
    );
    let desktop = dir.join("pc99-installed");
    let arm = dir.join("pi5b-installed");
    for (board, disk, size, pin, aarch64) in [
        ("pc99", &desktop, pc, &layout.pc_sha, false),
        ("pi5b", &arm, pi, &layout.pi_sha, true),
    ] {
        fresh(disk, &format!("agentOS blank v1 {board} {pin}"), size)?;
        launch(
            run,
            &writer,
            aarch64,
            &format!("write-{board}"),
            &[disk],
            &format!("AOS {board} readback passed - persistence unverified"),
        )?;
        ensure!(
            disk_hash(run, disk, &format!("{board}-before"))? == *pin,
            "writer mismatch"
        );
        launch(
            run,
            &image,
            aarch64,
            &format!("verify-{board}"),
            &[disk],
            &format!("AOS {board} disk matches"),
        )?;
        if !aarch64 {
            launch(run, &image, false, "verify-screen", &[disk], "")?;
        }
        ensure!(
            disk_hash(run, disk, &format!("{board}-after"))? == *pin,
            "verification changed disk"
        );
        run.event(json!({"verified":board,"sha256":pin,"bytes":size}))?;
    }
    launch(
        run,
        &image,
        false,
        "verify-sata",
        &[&desktop],
        "AOS transport refused",
    )?;
    launch(
        run,
        &image,
        false,
        "verify-ambiguous",
        &[&desktop, &arm],
        "AOS ambiguous target",
    )?;
    for (case, offset, message) in [
        ("verify-header", 100, "AOS header check failed"),
        ("verify-gap", 128 * MIB, "AOS body check failed"),
        ("verify-tail", pc - 1, "AOS body check failed"),
    ] {
        flip(&desktop, offset)?;
        launch(run, &image, false, case, &[&desktop], message)?;
        flip(&desktop, offset)?;
        run.event(json!({"case":case,"flipped_byte":offset}))?;
    }
    for (board, disk, pin) in [
        ("pc99", desktop, layout.pc_sha),
        ("pi5b", arm, layout.pi_sha),
    ] {
        ensure!(
            disk_hash(run, &disk, &format!("{board}-restored"))? == pin,
            "changed disk after faults"
        );
    }
    snapshot(&image, &run.dir.join("verify.img"), 64 * MIB, &digest)?;
    Ok(
        json!({"verifier_sha256":digest,"physical_boot_tested":false,"power_loss_durability_verified":false}),
    )
}
