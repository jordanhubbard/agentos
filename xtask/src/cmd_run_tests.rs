use crate::RunTestsArgs;
use anyhow::{Context, Result};
use std::io::Read;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TapStatus {
    Pass,
    Fail(i32),
}

pub fn run(args: &RunTestsArgs) -> Result<()> {
    if let Some(input_log) = &args.input_log {
        let text = std::fs::read_to_string(input_log)
            .with_context(|| format!("failed to read {}", input_log.display()))?;
        return report_tap_result(&text, &args.board);
    }

    let repo_root = repo_root()?;
    if !args.no_build {
        crate::cmd_test::run_make(
            &["sel4-test-image", &format!("BOARD={}", args.board)],
            &repo_root,
        )
        .context("seL4-target test image build failed")?;
    }

    let log_file = crate::build_paths::tempfile().context("failed to create temp log file")?;
    let log_path = log_file.path().to_path_buf();

    let mut qemu = spawn_qemu_test_image(&args.board, &repo_root, &log_path)
        .with_context(|| format!("failed to launch seL4-target TAP image for {}", args.board))?;

    let wait = wait_for_tap_done(&log_path, Duration::from_secs(args.timeout_secs), &mut qemu);

    let _ = qemu.kill();
    let _ = qemu.wait();

    let text = std::fs::read_to_string(&log_path).unwrap_or_default();
    println!("\n=== Serial output ===");
    print!("{}", text);
    println!("=====================\n");

    wait?;
    report_tap_result(&text, &args.board)
}

fn repo_root() -> Result<PathBuf> {
    let output = std::process::Command::new("git")
        .args(["rev-parse", "--show-toplevel"])
        .output()
        .context("failed to run git rev-parse")?;
    anyhow::ensure!(output.status.success(), "not in a git repository");
    let root = String::from_utf8(output.stdout)
        .context("git output is not utf-8")?
        .trim()
        .to_string();
    Ok(PathBuf::from(root))
}

fn spawn_qemu_test_image(
    board: &str,
    repo_root: &Path,
    log_path: &Path,
) -> Result<std::process::Child> {
    let log_file = std::fs::File::create(log_path).context("failed to create QEMU log file")?;
    let build_dir = repo_root.join("_build").join(format!("{board}-test"));

    let mut cmd = match board {
        "qemu_virt_aarch64" => {
            let mut c = std::process::Command::new("qemu-system-aarch64");
            c.arg("-machine")
                .arg("virt,virtualization=on,highmem=off,secure=off")
                .arg("-cpu")
                .arg("cortex-a57")
                .arg("-m")
                .arg("2G")
                .arg("-display")
                .arg("none")
                .arg("-monitor")
                .arg("none")
                .arg("-serial")
                .arg("stdio")
                .arg("-global")
                .arg("virtio-mmio.force-legacy=off")
                .arg("-device")
                .arg(format!(
                    "loader,file={},cpu-num=0",
                    build_dir.join("loader.elf").display()
                ))
                .arg("-device")
                .arg(format!(
                    "loader,file={},addr=0x48000000",
                    build_dir.join("agentos.img").display()
                ));
            c
        }
        "x86_64_generic" => {
            let kernel = crate::cmd_test::sel4_sdk_path()?
                .join("board/x86_64_generic/release/elf/sel4_32.elf");
            let mut c = std::process::Command::new("qemu-system-x86_64");
            c.arg("-machine")
                .arg("q35")
                .arg("-cpu")
                .arg("max")
                .arg("-m")
                .arg("2G")
                .arg("-display")
                .arg("none")
                .arg("-monitor")
                .arg("none")
                .arg("-serial")
                .arg("stdio")
                .arg("-kernel")
                .arg(kernel)
                .arg("-initrd")
                .arg(build_dir.join("root_task.elf"));
            c
        }
        other => anyhow::bail!(
            "unknown board: {} -- add QEMU invocation to cmd_run_tests.rs",
            other
        ),
    };

    #[cfg(target_os = "linux")]
    crate::cmd_test::bind_to_launcher(&mut cmd);
    let child = cmd
        .stdout(log_file.try_clone()?)
        .stderr(log_file)
        .process_group(0)
        .spawn()
        .context("failed to spawn QEMU")?;
    println!("[xtask:run-tests] QEMU pid={}", child.id());
    Ok(child)
}

fn wait_for_tap_done(
    log_path: &Path,
    timeout: Duration,
    qemu: &mut std::process::Child,
) -> Result<()> {
    let start = Instant::now();
    let mut buf = String::new();

    loop {
        if start.elapsed() >= timeout {
            anyhow::bail!("timeout after {}s waiting for TAP_DONE", timeout.as_secs());
        }
        if let Some(status) = qemu.try_wait().context("failed to poll QEMU")? {
            anyhow::bail!("QEMU exited with status {status} before TAP_DONE");
        }

        buf.clear();
        if let Ok(mut f) = std::fs::File::open(log_path) {
            let _ = f.read_to_string(&mut buf);
            if parse_tap_done(&buf).is_some() {
                return Ok(());
            }
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

pub fn parse_tap_done(output: &str) -> Option<TapStatus> {
    for line in output.lines() {
        let Some(rest) = line.trim().strip_prefix("TAP_DONE:") else {
            continue;
        };
        let code = rest.trim().parse::<i32>().ok()?;
        return Some(if code == 0 {
            TapStatus::Pass
        } else {
            TapStatus::Fail(code)
        });
    }
    None
}

// Other boards can emit a root-only smoke plan. AArch64 must exercise
// every live service, including the bytes emitted through the new slot.
const ARM_CONTRACT: &str = "\
TAP version 14
ok 1 - eventbus: STATUS returns ok
ok 2 - eventbus: SUBSCRIBE returns ok or already-subscribed
ok 3 - eventbus: UNSUBSCRIBE returns ok or not-found
ok 4 - eventbus: INIT returns ok or busy
ok 5 - eventbus: STATUS still ok after ops
ok 6 - serial_pd: OPEN independent slot
ok 7 - serial_pd: CONFIGURE 115200
ok 8 - serial_pd: reject truncated WRITE
# serial-slot-probe
ok 9 - serial_pd: WRITE shared slot
ok 10 - serial_pd: READ zero limit
ok 11 - serial_pd: STATUS exact transmit count
ok 12 - serial_pd: CLOSE
ok 13 - serial_pd: reject closed slot
ok 14 - serial_pd: reopened slot sees 38400
ok 15 - serial_pd: shared rate restored to 115200
ok 16 - log_drain: STATUS returns ok
ok 17 - log_drain: WRITE returns ok, inval, or exists
ok 18 - log_drain: STATUS still ok after WRITE
1..18
# passed: 18
# failed: 0
TAP_DONE:0
";

const X86_BOOT: &str =
    "TAP version 14\nok 1 - root task booted current board topology\n1..1\nTAP_DONE:0\n";

fn check_transcript(output: &str, expected: &str) -> Result<()> {
    // Ignore interleaved diagnostics from unrelated PDs. Preserve order
    // and multiplicity of all contract records, including failure lines.
    let records = output.lines().map(str::trim).filter(|line| {
        [
            "TAP ",
            "ok ",
            "not ok",
            "1..",
            "# passed:",
            "# failed:",
            "# serial-slot-probe",
            "Bail out!",
            "TAP_DONE:",
        ]
        .iter()
        .any(|prefix| line.starts_with(prefix))
    });
    anyhow::ensure!(
        records.eq(expected.lines()),
        "incomplete or contradictory board transcript"
    );
    Ok(())
}

fn report_tap_result(output: &str, board: &str) -> Result<()> {
    match parse_tap_done(output) {
        Some(TapStatus::Pass) => {
            let (expected, scope) = match board {
                "qemu_virt_aarch64" => (ARM_CONTRACT, "18 service assertions"),
                "x86_64_generic" => (X86_BOOT, "root boot only"),
                _ => anyhow::bail!("unsupported TAP board {board}"),
            };
            check_transcript(output, expected)?;
            println!("PASS [board={board}]: TAP_DONE:0 ({scope})");
            Ok(())
        }
        Some(TapStatus::Fail(code)) => {
            anyhow::bail!("FAIL [board={}]: TAP_DONE:{}", board, code)
        }
        None => anyhow::bail!("FAIL [board={}]: no TAP_DONE sentinel found", board),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parser_accepts_success_sentinel() {
        assert_eq!(
            parse_tap_done("TAP version 14\nok 1 - boot\n1..1\nTAP_DONE:0\n"),
            Some(TapStatus::Pass)
        );
    }

    #[test]
    fn parser_reports_failure_code() {
        assert_eq!(
            parse_tap_done("not ok 1 - boot\nTAP_DONE:2\n"),
            Some(TapStatus::Fail(2))
        );
    }

    #[test]
    fn parser_reports_missing_sentinel_as_incomplete() {
        assert_eq!(
            parse_tap_done("TAP version 14\nok 1 - still running\n"),
            None
        );
    }

    #[test]
    fn arm_requires_observed_slot_and_complete_contract() {
        let board = "qemu_virt_aarch64";
        let live = ARM_CONTRACT.replace("ok 2 -", "[rt] boot complete\nok 2 -");
        assert!(report_tap_result(&live, board).is_ok());
        for bad in [
            "TAP_DONE:0\n".to_owned(),
            ARM_CONTRACT.replace("# serial-slot-probe", ""),
            ARM_CONTRACT.replace("ok 8 -", "not ok 8 -"),
            ARM_CONTRACT.replace("1..18", "1..16"),
            ARM_CONTRACT.replace("reopened slot sees 38400", "reopened slot sees 115200"),
            ARM_CONTRACT.replace("# failed: 0", "# failed: 1"),
            format!("{ARM_CONTRACT}TAP_DONE:1\n"),
        ] {
            assert!(report_tap_result(&bad, board).is_err());
        }
    }

    #[test]
    fn root_boot_cannot_substitute_for_contracts() {
        assert!(report_tap_result(X86_BOOT, "x86_64_generic").is_ok());
        assert!(report_tap_result(X86_BOOT, "qemu_virt_aarch64").is_err());
        assert!(report_tap_result(ARM_CONTRACT, "x86_64_generic").is_err());
        assert!(report_tap_result("TAP_DONE:0", "x86_64_generic").is_err());
    }
}
