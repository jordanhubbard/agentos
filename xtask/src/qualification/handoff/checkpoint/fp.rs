// Test workload for the stock AArch64 Linux guest. All endpoints are
// confined to this run's private switch. No persistent guest changes.
use super::*;

// A rejected page can contain stale guest fields. Only the diagnostic
// word and ABI header may be interpreted until admission succeeds.
pub(super) fn refusal(code: u64) -> &'static str {
    match code {
        0 => "unspecified",
        1 => "abi",
        2 => "user-registers",
        3 => "system-registers",
        4 => "interrupts",
        5 => "block-busy",
        6 => "block-state",
        7 => "network-state",
        8 => "console-state",
        9 => "network-link",
        10 => "clock",
        11 => "fp-context",
        12 => "virtual-timer",
        _ => "unknown",
    }
}
pub(super) fn preflight(status: u64, code: u64, vectors: bool, retry_block: bool) -> Result<bool> {
    match (status, code) {
        (1, 0) => Ok(false),
        (11, 11 | 12) if vectors => Ok(false),
        (0, 5) if retry_block => Ok(true),
        _ => bail!("invalid source cut: {}", refusal(code)),
    }
}

#[test]
fn only_busy_block_is_retryable_on_an_invalid_page() {
    for code in (0..=13).chain([u64::MAX]) {
        assert_eq!(
            preflight(0, code, true, true).ok(),
            (code == 5).then_some(true)
        );
        assert!(preflight(0, code, true, false).is_err());
        assert_eq!(
            preflight(1, code, true, true).ok(),
            (code == 0).then_some(false)
        );
        assert_eq!(
            preflight(11, code, true, true).ok(),
            matches!(code, 11 | 12).then_some(false)
        );
        assert!(preflight(11, code, false, false).is_err());
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum ContextWait {
    Early,
    Paced,
    Split,
    Drain,
    DeferredDrain,
    Drain11,
}

impl ContextWait {
    pub(super) fn polls(self) -> bool {
        matches!(self, Self::Drain | Self::DeferredDrain | Self::Drain11)
    }

    pub fn poll_busy(self, blocked: u64) -> bool {
        self.polls() && (self != Self::DeferredDrain || blocked > 1)
    }
}

// Spread repeated IRQ probes across the 100 ms scheduling period.
// This is a host delay hint only. Never reconstruct or clear a guest IRQ.
pub(super) fn irq_wait(attempt: u64) -> u64 {
    100 + (37 * attempt) % 100
}

#[test]
fn irq_retries_cover_distinct_offsets() {
    let offsets: std::collections::BTreeSet<_> = (1..12).map(irq_wait).collect();
    assert_eq!(offsets.len(), 11);
    assert!(offsets.iter().all(|v| (100..200).contains(v)));
}

#[derive(Default)]
pub(super) struct Refusals {
    block: u64,
    context: u64,
}

impl Refusals {
    pub fn delay(&mut self, plan: &CutPlan, attempt: u64, busy: bool, code: u64) -> u64 {
        if matches!(
            plan.context,
            Some(
                ContextWait::Split
                    | ContextWait::Drain
                    | ContextWait::DeferredDrain
                    | ContextWait::Drain11
            )
        ) {
            if busy {
                self.block += 1;
                return (69 * self.block).min(411);
            }
            if code == 11 {
                self.context += 1;
                return plan.delay_ms(self.context, false, code);
            }
        }
        plan.delay_ms(attempt, busy, code)
    }
}

pub(super) struct CutPlan {
    pub earliest: u64,
    pub short: bool,
    pub busy_only: bool,
    pub context: Option<ContextWait>,
}

impl CutPlan {
    pub fn read(spare: bool, busy_trial: bool, direct_fence: bool) -> Result<Self> {
        let earliest = match std::env::var_os("AOS_FP_CUT").as_deref() {
            None => 2,
            Some(x) if spare && x == "third" => 3,
            Some(x) if spare && x == "fourth" => 4,
            Some(x) if spare && x == "fifth" => 5,
            Some(x) if spare && x == "cancel" => 13,
            _ => bail!("AOS_FP_CUT expects third, fourth, fifth or cancel on a v7 spare trial"),
        };
        let backoff = std::env::var_os("AOS_FP_BACKOFF");
        let context = match backoff.as_deref() {
            Some(x) if direct_fence && x == "context" => Some(ContextWait::Early),
            Some(x) if direct_fence && x == "paced" => Some(ContextWait::Paced),
            Some(x)
                if x == "deferred-drain"
                    && std::env::var("AOS_FP_STORAGE").as_deref() == Ok("transfer")
                    && direct_fence
                    && job::direct_clock()
                    && guest_clock::live()
                    && std::env::var_os("AOS_FP_SOURCE_PERIOD").is_none()
                    && std::env::var("AOS_RECEIVER_PERIOD").as_deref() == Ok("seven-net20") =>
            {
                Some(ContextWait::DeferredDrain)
            }
            Some(x)
                if busy_trial
                    && (x == "split" || x == "drain")
                    && std::env::var("AOS_FP_STORAGE").as_deref() == Ok("busy-cancel")
                    && std::env::var("AOS_FP_SOURCE_RAM").as_deref() == Ok("file")
                    && std::env::var_os("AOS_FP_WORKLOAD").is_none()
                    && std::env::var_os("AOS_FP_STAGE").is_none() =>
            {
                Some(if x == "split" {
                    ContextWait::Split
                } else {
                    ContextWait::Drain
                })
            }
            Some(x) if direct_fence && (x == "split" || x == "drain") && job::direct_clock() => {
                Some(if x == "split" {
                    ContextWait::Split
                } else {
                    ContextWait::Drain
                })
            }
            _ => None,
        };
        let context = if let Some(step) = std::env::var_os("AOS_LIVE_CONTEXT_STEP") {
            ensure!(
                step == "11"
                    && context == Some(ContextWait::Drain)
                    && direct_fence
                    && guest_clock::live()
                    && std::env::var("AOS_FP_SOURCE_PERIOD").as_deref() == Ok("live-100")
                    && std::env::var("AOS_LIVE_HOLD").as_deref() == Ok("1")
                    && std::env::var_os("AOS_LIVE_RUNNER_SHA256").is_some(),
                "AOS_LIVE_CONTEXT_STEP=11 requires a held live-100 fenced drain trial"
            );
            Some(ContextWait::Drain11)
        } else {
            context
        };
        let (short, busy_only) = match backoff.as_deref() {
            None => (false, false),
            Some(x) if spare && x == "short" => (true, false),
            Some(x) if spare && x == "legacy" => (false, false),
            Some(x) if busy_trial && x == "io" => (false, true),
            Some(_) if context.is_some() => (false,false),
            _ => bail!(
                "AOS_FP_BACKOFF requires short or legacy on a spare, io on direct busy pre-copy, split or drain on a direct stop-read clock transfer or file-backed busy-cancel, deferred-drain on a default-source seven-net20 live fence, or context or paced on a fenced direct transfer"
            ),
        };
        Ok(Self {
            earliest,
            short,
            busy_only,
            context,
        })
    }

    pub fn delay_ms(&self, attempt: u64, busy: bool, refusal: u64) -> u64 {
        // Only EXPORT_FP_CONTEXT gets the shorter initial waits. Return
        // to the full backoff on persistent refusals.
        if let Some(policy) = self.context {
            if !busy && refusal == 11 {
                // Count only CPU refusals. Stagger the first eight retries
                // across the 100 ms period, then restore the long waits.
                if policy == ContextWait::Drain11 {
                    return if attempt <= 8 {
                        11 * attempt
                    } else {
                        137 * (attempt - 8).min(3)
                    };
                }
                let plateau = if policy == ContextWait::Paced { 8 } else { 3 };
                return if attempt <= plateau {
                    23 * attempt.min(3)
                } else {
                    137 * (attempt - plateau).min(3)
                };
            }
        }
        if busy && self.busy_only {
            // Keep enough time for a slow backend to drain within 12 attempts.
            return (69 * attempt.min(6)).min(411);
        }
        let step = if self.short { 23 } else { 137 };
        step * attempt.min(3)
    }
}

#[test]
fn spare_backoff_is_capped_after_three_retries() {
    for short in [true, false] {
        let policy = CutPlan {
            earliest: 3,
            short,
            busy_only: false,
            context: None,
        };
        let times = (1..=12)
            .map(|i| policy.delay_ms(i, false, 0))
            .collect::<Vec<_>>();
        assert_eq!(
            &times[..3],
            if short {
                &[23, 46, 69]
            } else {
                &[137, 274, 411]
            }
        );
        assert_eq!(&times[3..], &[if short { 69 } else { 411 }; 9]);
    }
}

pub(in super::super) fn enabled(s: Suite) -> bool {
    matches!(
        s,
        Suite::CheckpointFpBoard
            | Suite::CheckpointFpDamage
            | Suite::CheckpointFpGuest
            | Suite::CheckpointFpReject
            | Suite::CheckpointFpAbort
            | Suite::CheckpointFpMove
            | Suite::CheckpointFpPair
            | Suite::CheckpointFpSpare
            | Suite::CheckpointFpExhaust
    )
}

fn expected(id: &str) -> Result<Vec<u8>> {
    ensure!(
        id.len() == 16 && id.bytes().all(|b| b.is_ascii_hexdigit()),
        "invalid FP instance"
    );
    let mut data = Vec::new();
    for i in 0..32u8 {
        data.extend(id.bytes().map(|b| b ^ i));
    }
    data.extend(0x400000u64.to_le_bytes());
    data.extend(0x8000001u64.to_le_bytes());
    Ok(data)
}

pub(super) fn start(
    run: &Run,
    dir: &Path,
    node: &mut Node,
    cc: &mut CcClient,
    profile: &HostProfilePlan,
    id: &str,
    relocated: bool,
    pair: bool,
    before_timer: impl FnOnce() -> Result<()>,
) -> Result<()> {
    let base = if relocated { 0x420000u64 } else { 0x410000 };
    let link = format!("-Wl,-Ttext={base:#x},--build-id=none,-z,max-page-size=4096");
    let elf = run.dir.join("arm-fp");
    let mut compiler = Command::new("clang");
    let timer = guest_clock::live() || std::env::var_os("AOS_RECOVERY_TIMER").is_some();
    if timer {
        ensure!(relocated && !pair, "timer load requires one v7 probe");
        compiler.arg("-DAOS_IRQ_LOAD=1");
    }
    let dirty = std::env::var_os("AOS_FP_DIRTY").is_some();
    if guest_clock::enabled() {
        compiler.arg("-DAOS_CLOCK_SAMPLE=1");
    }
    if guest_clock::paced() {
        compiler.arg("-DAOS_CLOCK_PACED=1");
    }
    if guest_clock::pages() {
        compiler.arg("-DAOS_TIMER_PAGES=1");
    }
    if dirty {
        compiler.arg("-DAOS_DIRTY_PAGES=1");
    }
    run.step(
        "fp-build",
        compiler
            .args([
                "--target=aarch64-linux-gnu",
                "-nostdlib",
                "-static",
                "-fuse-ld=lld",
                &link,
                "-o",
            ])
            .arg(&elf)
            .arg("tests/guest/arm_fp.S"),
        30,
    )?;
    let mut packet = fs::read(&elf)?;
    ensure!(
        packet.len() <= 8192 && packet.get(24..32) == Some(base.to_le_bytes().as_slice()),
        "wrong probe layout"
    );
    packet.resize(if pair { 16384 } else { 12288 }, 0);
    if pair {
        packet[12304..12816].copy_from_slice(&expected(&second_tag(id)?)?[..512]);
    }
    packet[8208..8720].copy_from_slice(&expected(id)?[..512]);
    let pin = format!("{:x}", Sha256::digest(&packet));
    let mut stream = UnixStream::connect(dir.join("fp"))?;
    let timeout = Some(Duration::from_secs(15));
    stream.set_read_timeout(timeout)?;
    stream.set_write_timeout(timeout)?;
    super::super::super::super::cc_send_console_line(
        cc,
        0,
        format!("wget -q -O /tmp/fppkg http://10.0.2.100:82/{id}").as_bytes(),
    )?;
    download::receive(
        &mut stream,
        id,
        "10.0.2.100:82",
        Duration::from_secs(15),
        || Ok(true),
    )?;
    write!(
        stream,
        "HTTP/1.0 200 OK\r\nContent-Length: {}\r\n\r\n",
        packet.len()
    )?;
    stream.write_all(&packet)?;
    let stat = stat_fields();
    let nice = job::nice()?;
    let prefix = if nice == Some(10) { "nice -n 10 " } else { "" };
    let check = nice
        .map(|n| format!(" && test \"$niceness\" = {n}"))
        .unwrap_or_default();
    // First touch of 4096 anonymous pages may span several guest time
    // slices. Wait for the same process without relaunching the writer.
    let wait_ready = if dirty {
        "for n in 1 2 3 4 5 6 7 8; do sleep 1; kill -0 $fpid || break; \
         test \"$(dd if=/tmp/ctrl bs=1 count=1 2>/dev/null)\" = R && break; done"
    } else {
        "sleep 1"
    };
    let setup = node.challenge(
        cc,
        profile,
        &format!(
            "if test \"$(sha256sum /tmp/fppkg | cut -c1-64)\" = {pin} && \
         dd if=/tmp/fppkg of=/tmp/fp bs=4096 count=2 && chmod +x /tmp/fp && \
         dd if=/tmp/fppkg of=/tmp/ctrl bs=4096 skip=2 count=1; then \
         {prefix}/tmp/fp 3<>/tmp/ctrl >/tmp/out & fpid=$!; {wait_ready}; \
         if kill -0 $fpid && test \"$(dd if=/tmp/ctrl bs=1 count=1 2>/dev/null)\" = R && \
         read {stat} </proc/$fpid/stat && test \"$p:$comm:$state\" = \"$fpid:(fp):R\"{check}; \
         then printf 'arm%s-%s-%s\\n' ed \"$fpid\" \"$born\"; fi; fi; printf 'probe-%s\\n' ready"
        ),
        "probe-ready",
    )?;
    fs::write(run.dir.join("fp-start.console"), &setup)?;
    let (pid, born) = armed_identity(&setup)?;
    before_timer()?;
    if timer {
        let wait = if guest_clock::pages() {
            "for n in 1 2 3 4 5 6 7 8; do sleep 1; kill -0 $tp || break; test -s /tmp/ticks && break; done"
        } else {
            "sleep 1"
        };
        let timer_prefix = if guest_clock::workers() {
            "nice -n 10 "
        } else {
            ""
        };
        let guard = timer_guard();
        let out = node.challenge(cc, profile,
            &format!(r#"{timer_prefix}/tmp/fp timer 3<>/tmp/ctrl >/tmp/ticks & tp=$!; {wait}; kill -0 $tp && {guard}printf '\nticks-%s %s %s\n' start "$tp" "$(wc -c </tmp/ticks)"; printf 'timer-%s\n' ready"#),
            "timer-ready")?;
        let (child, count) = timer_sample(&out, "start")?;
        let mut start = json!({"phase":"timer-start","pid":child,"count":count,"sleep_us":250});
        if guest_clock::workers() {
            start["nice"] = json!(10);
        }
        if guest_clock::supervised() {
            start["clock"] = if guest_clock::pages() {
                json!("pages")
            } else if guest_clock::paced() {
                json!("paced")
            } else {
                json!(true)
            };
        }
        run.event(start)?;
    }
    run.event(json!({"phase":"fp-armed","nice":nice,"job_profile":job::profile()?,"pid":pid,"start_ticks":born,"package_sha256":pin,"elf":sha256_file(&elf)?}))?;
    if guest_clock::enabled() {
        sample_clock(run, node, cc, profile, "clock-start")?;
    }
    Ok(())
}

// The controlled comm is exactly "(fp)" without spaces. Field 22 of
// /proc/PID/stat is the process start time in clock ticks.
fn stat_fields() -> String {
    format!("p comm state {}niceness x x born rest", "x ".repeat(15))
}

// Gate tick publication in the console on the observed process priority.
fn timer_guard() -> String {
    if guest_clock::workers() {
        format!(
            r#"read {} </proc/$tp/stat && test "$p:$comm:$niceness" = "$tp:(fp):10" && "#,
            stat_fields()
        )
    } else {
        String::new()
    }
}

fn timer_sample(output: &str, label: &str) -> Result<(u32, u32)> {
    let prefix = format!("ticks-{label} ");
    let mut lines = output
        .lines()
        .filter_map(|s| s.trim().strip_prefix(&prefix));
    let mut parts = lines
        .next()
        .context("missing timer sample")?
        .split_whitespace();
    let pid = parts.next().context("missing timer pid")?.parse::<u32>()?;
    let count = parts
        .next()
        .context("missing timer count")?
        .parse::<u32>()?;
    ensure!(
        pid > 1
            && (1..1 << 20).contains(&count)
            && parts.next().is_none()
            && lines.next().is_none(),
        "invalid timer sample"
    );
    Ok((pid, count))
}

#[test]
fn timer_console_requires_one_bounded_sample() {
    assert_eq!(
        timer_sample("echo\r\nticks-start 201  28\r\n# ", "start").unwrap(),
        (201, 28)
    );
    for sample in [
        "ticks-start 1 5",
        "ticks-start 4 0",
        "ticks-start 4 1048576",
        "ticks-start 4 4 extra",
        "ticks-start 4 5\nticks-start 4 6",
        "ticks-end 4 5",
    ] {
        assert!(timer_sample(sample, "start").is_err());
    }
}

fn armed_identity(setup: &str) -> Result<(u32, u64)> {
    let mut records = setup
        .lines()
        .filter_map(|l| l.trim().strip_prefix("armed-"));
    let (pid, born) = records
        .next()
        .and_then(|s| s.split_once('-'))
        .context("FP probe did not start")?;
    let pid = pid.parse()?;
    ensure!(pid > 1 && records.next().is_none(), "ambiguous FP process");
    Ok((pid, born.parse()?))
}

#[test]
fn require_unique_armed_process() -> Result<()> {
    assert_eq!(armed_identity("ready\r\narmed-42-123\r\n")?, (42, 123));
    assert_eq!(
        armed_identity(
            "then printf\r\n 'arm%s-%s-%s\\n' ed \"$fpid\" \"$born\";\r\narmed-42-123\r\n"
        )?,
        (42, 123)
    );
    for bad in [
        "armed-42",
        "armed-1-10",
        "armed-42-",
        "armed-42-1\narmed-42-2",
    ] {
        assert!(armed_identity(bad).is_err());
    }
    assert_eq!(stat_fields().split_whitespace().nth(18), Some("niceness"));
    assert_eq!(stat_fields().split_whitespace().nth(21), Some("born"));
    Ok(())
}

pub(super) fn live(cpu: &[u8], id: &str) -> Result<bool> {
    live_at(cpu, id, 0x410100)
}
pub(super) fn live_at(cpu: &[u8], id: &str, pc: u64) -> Result<bool> {
    ensure!(cpu.len() >= 8 * 8 && id.len() == 16, "short FP witness");
    let word = |n: usize| u64::from_le_bytes(cpu[n * 8..n * 8 + 8].try_into().unwrap());
    Ok(matches!(word(0).wrapping_sub(pc), 0 | 4 | 8)
        && word(2) & 31 == 0
        && &cpu[48..64] == id.as_bytes())
}

pub(in super::super) fn observation() -> Result<Option<String>> {
    let Some(mode) = std::env::var_os("AOS_FP_OBSERVE") else {
        return Ok(None);
    };
    let mode = mode
        .into_string()
        .map_err(|_| anyhow::anyhow!("invalid observation"))?;
    ensure!(
        matches!(mode.as_str(), "race" | "held" | "done" | "exit" | "gap"),
        "unknown AOS_FP_OBSERVE mode"
    );
    Ok(Some(mode))
}

fn samples(text: &str, pin: &str, pid: u32, mode: &str) -> Result<usize> {
    let mut bytes = String::new();
    let mut misses = 0;
    let mut count = 0;
    for line in text.lines().filter(|l| l.starts_with("obs-")) {
        let fields: Vec<_> = line.split_whitespace().collect();
        ensure!(
            fields.len() == 7 && fields[0] == format!("obs-{count}"),
            "FP sample sequence gap"
        );
        ensure!(
            fields[1].parse::<u32>()? == pid
                && fields[2] == "(fp)"
                && fields[3] == "R"
                && fields[4].parse::<u32>()? == pid,
            "FP sample identity mismatch"
        );
        misses += usize::from(fields[5].parse::<u8>()? != 0);
        ensure!(
            matches!(fields[6], "pending" | "done")
                && (mode != "held" || fields[6] == "pending")
                && (mode != "done" || fields[6] == "done"),
            "wrong HTTP job phase"
        );
        bytes.push_str(line);
        bytes.push('\n');
        count += 1;
    }
    ensure!(count == 12, "incomplete FP samples");
    ensure!(
        format!("{:x}", Sha256::digest(bytes.as_bytes())) == pin,
        "FP sample checksum mismatch"
    );
    Ok(misses)
}

#[test]
fn distinguish_console_loss_from_signal_disagreement() -> Result<()> {
    let records: String = (0..12)
        .map(|n| format!("obs-{n} 99 (fp) R 99 0 done\n"))
        .collect();
    let hash = |s: &str| format!("{:x}", Sha256::digest(s.as_bytes()));
    let pin = hash(&records);
    assert_eq!(
        samples(&records.replace('\n', "\r\n"), &pin, 99, "done")?,
        0
    );
    let mismatch = records.replacen("99 0 done", "99 1 done", 1);
    assert_eq!(samples(&mismatch, &hash(&mismatch), 99, "race")?, 1);
    assert!(samples(&mismatch, &pin, 99, "race").is_err());
    assert!(samples(&records, &pin, 99, "held").is_err());
    assert!(samples(&records, &pin, 100, "done").is_err());
    for broken in [
        records.replace("obs-1 ", "obs-0 "),
        records.lines().skip(1).collect::<Vec<_>>().join("\n"),
        records.replace(" R ", " Z "),
    ] {
        assert!(samples(&broken, &hash(&broken), 99, "done").is_err());
    }
    Ok(())
}

fn observe(
    run: &Run,
    node: &mut Node,
    cc: &mut CcClient,
    profile: &HostProfilePlan,
    pid: u32,
    mode: &str,
) -> Result<usize> {
    if mode == "exit" {
        let text = node.challenge(cc, profile, &format!(
            "kill -9 {pid}; wait {pid}; rc=$?; if test ! -e /proc/{pid}; then printf '\\nreaped-%s\\n' $rc; fi; printf 'exit-%s\\n' checked"
        ), "exit-checked")?;
        fs::write(run.dir.join("fp-exit.console"), &text)?;
        ensure!(
            text.lines().any(|s| s == "reaped-137"),
            "unconfirmed process death"
        );
        run.event(json!({"phase":"fp-exit","pid":pid,"wait":137}))?;
        bail!("FP process reaped before wake");
    }
    let prepare = match mode {
        "held" => "while ! test -e /tmp/served; do sleep 1; done; ",
        "done" => "while ! test -e /tmp/fetched; do sleep 1; done; ",
        _ => "",
    };
    let send = if mode == "gap" { "sed 4d" } else { "cat" };
    let cmd = format!(
        "{prepare}kill -0 $fpid; rc=$?; i=0; while test $i -lt 12; do \
         if test $i -gt 0; then kill -0 $fpid; rc=$?; fi; \
         read p c s rest </proc/{pid}/stat || break; h=pending; test -e /tmp/fetched && h=done; \
         printf 'obs-%s %s %s %s %s %s %s\\n' $i $p $c $s $fpid $rc $h; i=$((i+1)); \
         done >/tmp/obs; echo; {send} /tmp/obs; printf 'samples-%s\\n' delivered"
    );
    let text = node.challenge(cc, profile, &cmd, "samples-delivered")?;
    fs::write(run.dir.join("fp-samples.console"), &text)?;
    let check = node.challenge(
        cc,
        profile,
        "wc -l /tmp/obs; sha256sum /tmp/obs; printf 'samples-%s\\n' hashed",
        "samples-hashed",
    )?;
    fs::write(run.dir.join("fp-check.console"), &check)?;
    let produced = check
        .lines()
        .find_map(|l| {
            let mut fields = l.split_whitespace();
            let n = fields.next()?.parse::<usize>().ok()?;
            fields.eq(["/tmp/obs"]).then_some(n)
        })
        .context("missing guest sample count")?;
    let pin = check
        .lines()
        .find_map(|l| l.strip_suffix("  /tmp/obs"))
        .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .context("missing sample checksum")?;
    let result = if produced == 12 {
        samples(&text, pin, pid, mode)
    } else {
        Err(anyhow::anyhow!("guest produced {produced} FP samples"))
    };
    run.event(
        json!({"phase":"fp-delivery","pid":pid,"sent_bytes":cmd.len()+1,
        "decoded_bytes":text.len(),"produced":produced,"records":text.lines().filter(|l| l.starts_with("obs-")).count(),
        "sha256":pin,"verified":result.is_ok(),"signal_misses":result.as_ref().ok()}),
    )?;
    result
}

pub(super) fn finish(
    run: &Run,
    node: &mut Node,
    cc: &mut CcClient,
    profile: &HostProfilePlan,
    id: &str,
    damage: bool,
) -> Result<()> {
    let signal = if damage { "X" } else { "G" };
    let (pid, born) = armed_identity(&fs::read_to_string(run.dir.join("fp-start.console"))?)?;
    let mode = observation()?;
    let misses = if let Some(mode) = &mode {
        observe(run, node, cc, profile, pid, mode)?
    } else {
        0
    };
    // Separate the one-shot wakeup from reading its result. Keep the
    // digest away from background HTTP job notifications and dd output.
    let stat = stat_fields();
    let nice = job::nice()?;
    let check = nice
        .map(|n| format!("elif test \"$niceness\" != {n}; then rc=nice; "))
        .unwrap_or_default();
    let timer = guest_clock::live() || std::env::var_os("AOS_RECOVERY_TIMER").is_some();
    if timer {
        let out = node.challenge(cc, profile,
            &format!(r#"printf '\nticks-%s %s %s\n' resumed "$tp" "$(wc -c </tmp/ticks)"; sleep 1; kill -0 $tp && {}printf 'ticks-%s %s %s\n' progress "$tp" "$(wc -c </tmp/ticks)"; printf 'timer-%s\n' checked"#,timer_guard()),
            "timer-checked")?;
        let (child, before) = timer_sample(&out, "resumed")?;
        let (same, after) = timer_sample(&out, "progress")?;
        ensure!(child == same && after > before, "timer workload stalled");
        let mut progress =
            json!({"phase":"timer-progress","pid":child,"before":before,"after":after});
        if guest_clock::workers() {
            progress["nice"] = json!(10);
        }
        run.event(progress)?;
    }
    // BusyBox can discard completed background jobs when it displays
    // the next prompt. Collect both statuses in the signalling command.
    let join_timer = if timer {
        r#"wait "$tp"; printf '\ntimer-exit-%s\n' "$?"; "#
    } else {
        ""
    };
    let wake = node.challenge(
        cc,
        profile,
        &format!(
            "ok=0; for n in 1 2 3; do p= comm= state= born=; \
             if read {stat} </proc/{pid}/stat; then ok=1; break; fi; done; \
             printf '\\nstat-%s %s %s\\n' \"$n\" \"$ok\" \"$born\"; \
             if test \"$ok\" != 1; then rc=unreadable; \
             elif test \"$p:$comm:$state:$fpid:$born\" != '{pid}:(fp):R:{pid}:{born}'; then rc=identity; \
             {check}elif ! printf {signal} | dd of=/tmp/ctrl bs=1 conv=notrunc; then rc=signal; \
             else {join_timer}wait {pid}; rc=$?; fi; printf '\\n%s %s %s %s\\nexit-%s probe-%s\\n' \"$p\" \"$comm\" \"$state\" \"$fpid\" \"$rc\" stopped"
        ),
        "probe-stopped",
    )?;
    fs::write(run.dir.join("fp-stop.console"), &wake)?;
    ensure!(
        wake.lines().any(|l| l.trim() == "exit-0 probe-stopped"),
        "FP process failed, see fp-stop.console"
    );
    if timer {
        ensure!(
            wake.lines().any(|l| l.trim() == "timer-exit-0"),
            "timer worker failed"
        );
        run.event(json!({"phase":"timer-reaped","success":true}))?;
    }
    if guest_clock::enabled() {
        sample_clock(run, node, cc, profile, "clock-finish")?;
    }
    let output = node.challenge(
        cc,
        profile,
        "sha256sum /tmp/out; printf 'probe-%s\\n' captured",
        "probe-captured",
    )?;
    fs::write(run.dir.join("fp-end.console"), &output)?;
    let observed = output
        .lines()
        .find_map(|line| {
            let mut parts = line.split_whitespace();
            let digest = parts.next()?;
            (digest.len() == 64
                && digest.bytes().all(|b| b.is_ascii_hexdigit())
                && parts.next() == Some("/tmp/out"))
            .then_some(digest)
        })
        .context("missing FP digest")?;
    let mut data = expected(id)?;
    let good = format!("{:x}", Sha256::digest(&data));
    data[496..512].fill(0);
    let bad = format!("{:x}", Sha256::digest(&data));
    run.event(json!({"phase":"fp-result","nice":nice,"job_profile":job::profile()?,"expected":good,"observed":observed,"damage":damage,"matched":good==observed}))?;
    if damage {
        ensure!(
            observed == bad && bad != good,
            "incorrect FP damage response"
        );
    } else {
        ensure!(observed == good, "FP/SIMD continuity failed");
    }
    if mode.as_deref() == Some("held") {
        node.challenge(
            cc,
            profile,
            "touch /tmp/release && printf 'job-%s\\n' released",
            "job-released",
        )?;
    }
    ensure!(misses == 0, "signal-zero disagreed with live FP process");
    Ok(())
}

pub(super) fn validate(run: &Run, raw: &[u8], id: &str, stage: &str) -> Result<String> {
    if raw.len() == 4096 && raw[8..16] == 7u64.to_le_bytes() {
        ensure!(eligible(&raw[263 * 8..])?, "invalid EL0 cut");
        let digest = format!("{:x}", Sha256::digest(&raw[439 * 8..505 * 8]));
        run.event(json!({"phase":"fp-bank","stage":stage,"sha256":digest}))?;
        return Ok(digest);
    }
    ensure!(
        raw.len() == 4096 && live(&raw[263 * 8..], id)?,
        "missing register witness"
    );
    let bank = &raw[439 * 8..505 * 8];
    let digest = format!("{:x}", Sha256::digest(bank));
    let matched = bank == expected(id)?;
    run.event(json!({"phase":"fp-bank","stage":stage,"sha256":digest,"matched":matched}))?;
    ensure!(matched, "unexpected FP bank at {stage}");
    Ok(digest)
}

// Convert packed v6 pending IDs back to the original interrupt file layout.
pub(super) fn normalize(
    run: &Run,
    raw: &mut [u8],
    id: &str,
    name: &str,
    dir: &Path,
) -> Result<Option<String>> {
    ensure!(raw.len() == 4096, "short control");
    if raw[8..16] != 6u64.to_le_bytes() && raw[8..16] != 7u64.to_le_bytes() {
        return Ok(None);
    }
    let digest = validate(run, raw, id, name)?;
    fs::write(dir.join("fp.bin"), &raw[439 * 8..505 * 8])?;
    raw.copy_within(438 * 8..439 * 8, 470 * 8);
    for i in (0..64).rev() {
        let pos = 406 * 8 + i * 4;
        let val = u32::from_le_bytes(raw[pos..pos + 4].try_into()?);
        raw[(406 + i) * 8..(407 + i) * 8].copy_from_slice(&u64::from(val).to_le_bytes());
    }
    raw[8..16].copy_from_slice(&5u64.to_le_bytes());
    Ok(Some(digest))
}

#[test]
fn witness_binds_both_tags_mode_and_instruction() -> Result<()> {
    let id = "0123456789abcdef";
    let mut cpu = [0; 64];
    cpu[48..].copy_from_slice(id.as_bytes());
    for offset in [0, 4, 8, 12] {
        cpu[..8].copy_from_slice(&(0x410100u64 + offset).to_le_bytes());
        assert_eq!(live(&cpu, id)?, offset < 12);
    }
    cpu[0] = 0;
    for mode in [4, 5, 16] {
        cpu[16] = mode;
        assert!(!live(&cpu, id)?);
    }
    cpu[16] = 0;
    assert!(live(&cpu, id)?);
    for byte in [48, 63] {
        cpu[byte] ^= 1;
        assert!(!live(&cpu, id)?);
        cpu[byte] ^= 1;
    }
    assert!(live(&cpu[..63], id).is_err());
    let data = expected(id)?;
    assert_eq!(data.len(), 528);
    assert_eq!(
        data[..512]
            .chunks_exact(16)
            .collect::<std::collections::HashSet<_>>()
            .len(),
        32
    );
    Ok(())
}

pub(super) fn require_damage(run: &Run, raw: &[u8], id: &str) -> Result<()> {
    let mut altered = expected(id)?;
    altered[496] ^= 1;
    ensure!(
        raw.len() == 4096 && raw[8..16] == 6u64.to_le_bytes() && raw[439 * 8..505 * 8] == altered,
        "wrong FP damage readback"
    );
    let err = validate(run, raw, id, "damaged-target")
        .err()
        .context("damaged FP readback accepted")?;
    ensure!(
        err.to_string() == "unexpected FP bank at damaged-target",
        "wrong FP rejection"
    );
    Ok(())
}

pub(in super::super) fn el0(s: Suite) -> bool {
    matches!(
        s,
        Suite::CheckpointFpStock
            | Suite::CheckpointFpMismatch
            | Suite::CheckpointFpMove
            | Suite::CheckpointFpPair
            | Suite::CheckpointFpSpare
            | Suite::CheckpointFpExhaust
            | Suite::CheckpointFpFault
    )
}

// Source only. A pending timer can coexist with a clean EL0 PC and empty LRs.
pub(super) fn timer_asserted(ctl: u64, publication: u64) -> Result<bool> {
    let asserted = ctl & 7 == 5;
    ensure!(
        !asserted || publication == 11,
        "asserted source timer accepted"
    );
    Ok(asserted)
}

#[test]
fn source_timer_requires_retry_only_when_asserted() -> Result<()> {
    for ctl in 0..8 {
        assert_eq!(timer_asserted(ctl, 11)?, ctl == 5);
        assert_eq!(timer_asserted(ctl, 1).is_err(), ctl == 5);
    }
    assert!(timer_asserted(0x105, 0).is_err());
    Ok(())
}

pub(super) fn eligible(cpu: &[u8]) -> Result<bool> {
    ensure!(cpu.len() >= 24, "short CPU context");
    Ok(cpu[0] & 3 == 0 && cpu[16] & 31 == 0)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Reader {
    pid: u32,
    born: u64,
}

fn reader_identity(output: &str) -> Result<Reader> {
    let mut rows = output
        .lines()
        .filter_map(|s| s.trim().strip_prefix("reader-"));
    let (pid, born) = rows
        .next()
        .and_then(|s| s.split_once('-'))
        .context("missing FIFO reader")?;
    let reader = Reader {
        pid: pid.parse()?,
        born: born.parse()?,
    };
    ensure!(
        reader.pid > 1 && reader.born > 0 && rows.next().is_none(),
        "ambiguous FIFO reader"
    );
    Ok(reader)
}

#[test]
fn require_one_reader_with_start_time() -> Result<()> {
    let output = "printf '\\nrea%s-%s-%s\\n' der\r\nreader-57-990\r\n";
    assert_eq!(reader_identity(output)?, Reader { pid: 57, born: 990 });
    for bad in [
        "reader-1-990",
        "reader-57-0",
        "reader-57",
        "reader-57-990\nreader-57-991",
    ] {
        assert!(reader_identity(bad).is_err());
    }
    Ok(())
}

// The interactive shell keeps fd 8 open across the cut. Launch the
// reader first so that it cannot inherit its own write end.
pub(super) fn open_stream(
    run: &Run,
    node: &mut Node,
    cc: &mut CcClient,
    profile: &HostProfilePlan,
    id: &str,
    cpu: u32,
) -> Result<Reader> {
    ensure!(
        id.len() == 16 && id.bytes().all(|c| c.is_ascii_hexdigit()),
        "bad stream instance"
    );
    let fields = stat_fields();
    let output = node.challenge(cc, profile, &format!(
        "if mkfifo /tmp/hashpipe; then sha256sum </tmp/hashpipe >/tmp/hashout & reader=$!; \
         exec 8>/tmp/hashpipe; if printf '%s' {id} >&8 && dd if=/dev/zero bs=4096 count=128 >&8; then \
         sleep 1; if read {fields} </proc/$reader/stat && test \"$p:$state\" = \"$reader:S\"; then \
         printf '\\nrea%s-%s-%s\\n' der \"$p\" \"$born\"; fi; fi; fi; printf 'stream-%s\\n' opened"
    ), "stream-opened")?;
    fs::write(run.dir.join("stream-start.console"), &output)?;
    let reader = reader_identity(&output)?;
    ensure!(reader.pid != cpu, "reused CPU process");
    run.event(
        json!({"phase":"stream-open","pid":reader.pid,"start_ticks":reader.born,
        "instance":id,"prefix_bytes":524304}),
    )?;
    Ok(reader)
}

pub(super) fn close_stream(
    run: &Run,
    node: &mut Node,
    cc: &mut CcClient,
    profile: &HostProfilePlan,
    id: &str,
    before: Reader,
    site: &str,
) -> Result<()> {
    let fields = stat_fields();
    let suffix = format!("finish-{id}");
    let output = node.challenge(cc, profile, &format!(
        "if test \"$reader\" = {pid} && read {fields} </proc/$reader/stat && \
         test \"$p:$state:$born\" = '{pid}:S:{born}'; then \
         printf '\\nrea%s-%s-%s\\n' der \"$p\" \"$born\"; \
         if printf '%s' {suffix} >&8; then exec 8>&-; \
         if wait $reader && read digest rest </tmp/hashout; then printf '\\ndige%s-%s\\n' st \"$digest\"; fi; fi; fi; \
         printf 'stream-%s\\n' closed",pid=before.pid,born=before.born
    ), "stream-closed")?;
    fs::write(run.dir.join("stream-finish.console"), &output)?;
    ensure!(reader_identity(&output)? == before, "FIFO process changed");
    let mut lines = output
        .lines()
        .filter_map(|s| s.trim().strip_prefix("digest-"));
    let digest = lines.next().context("missing stream digest")?;
    let mut hash = Sha256::new();
    hash.update(id.as_bytes());
    for _ in 0..128 {
        hash.update([0u8; 4096]);
    }
    hash.update(suffix.as_bytes());
    let expected = format!("{:x}", hash.finalize());
    ensure!(
        digest == expected && lines.next().is_none(),
        "stock stream mismatch"
    );
    run.event(
        json!({"phase":"stream-close","pid":before.pid,"start_ticks":before.born,
        "instance":id,"site":site,"sha256":digest}),
    )
}

// Use the existing BusyBox binary. Observe a single process across the
// cut without using its identity, CPU counters or instructions to admit it.
pub(super) fn stock(
    run: &Run,
    node: &mut Node,
    cc: &mut CcClient,
    profile: &HostProfilePlan,
    before: Option<(u32, u64, u64)>,
) -> Result<(u32, u64, u64)> {
    let (prepare, guard, finish, name) = if let Some((pid, _, born)) = before {
        (
            "",
            format!(" && test \"$p:$born\" = '{pid}:{born}'"),
            "kill $hasher; wait $hasher; ",
            "finish",
        )
    } else {
        (
            "sha256sum /dev/zero >/dev/null & hasher=$!; ",
            String::new(),
            "",
            "start",
        )
    };
    // Fields 14 and 22 are user CPU ticks and process birth ticks.
    let fields = format!(
        "p comm state {}ticks {}born rest",
        "x ".repeat(10),
        "x ".repeat(7)
    );
    let output=node.challenge(cc,profile,&format!(
        "{prepare}sleep 1; if kill -0 $hasher && read {fields} </proc/$hasher/stat && \
         test \"$p:$state\" = \"$hasher:R\"{guard}; then printf '\\nha%s-%s %s %s\\n' sh \"$p\" \"$ticks\" \"$born\"; \
         {finish}fi; printf 'sample-%s\\n' complete"
    ),"sample-complete")?;
    fs::write(run.dir.join(format!("stock-{name}.console")), &output)?;
    let mut samples = output
        .lines()
        .filter_map(|l| l.trim().strip_prefix("hash-"));
    let (pid, counters) = samples
        .next()
        .and_then(|s| s.split_once(' '))
        .context("missing stock workload")?;
    let (ticks, born) = counters.split_once(' ').context("missing start ticks")?;
    let pid = pid.parse::<u32>()?;
    let ticks = ticks.parse::<u64>()?;
    let born = born.parse::<u64>()?;
    let (expected_pid, prior, start) = before.unwrap_or((pid, 0, born));
    ensure!(
        pid > 1
            && expected_pid == pid
            && ticks > prior
            && born > 0
            && start == born
            && samples.next().is_none(),
        "stock process identity or progress lost"
    );
    run.event(
        json!({"phase":"fp-stock","sample":name,"pid":pid,"user_ticks":ticks,"start_ticks":born}),
    )?;
    Ok((pid, ticks, born))
}

#[test]
fn el0_has_no_program_or_register_signature() -> Result<()> {
    let mut cpu = [0xfe; 64];
    cpu[16] = 0x80;
    for pc in [0x400000u64, 0x420100, 0x71efff10] {
        cpu[..8].copy_from_slice(&pc.to_le_bytes());
        assert!(eligible(&cpu)?);
    }
    cpu[0] |= 1;
    assert!(!eligible(&cpu)?);
    cpu[0] = 0;
    for mode in [4, 5, 16] {
        cpu[16] = mode;
        assert!(!eligible(&cpu)?);
    }
    assert!(eligible(&cpu[..23]).is_err());
    Ok(())
}

pub(in super::super) fn version(s: Suite) -> u64 {
    if el0(s) {
        7
    } else if matches!(
        s,
        Suite::CheckpointFpGuest | Suite::CheckpointFpReject | Suite::CheckpointFpAbort
    ) {
        6
    } else {
        5
    }
}

// Only immutable allocation metadata and the publication flag are read.
// No source address or local capability is supplied to the receiver.
fn header(raw: &[u8], ready: u64) -> Result<u64> {
    ensure!(raw.len() == 56, "wrong export header length");
    let word = |n: usize| u64::from_le_bytes(raw[n * 8..n * 8 + 8].try_into().unwrap());
    ensure!(
        word(0) == 0x414f534558503031
            && matches!(word(1), 5..=7)
            && word(2) == 256
            && word(3) == 0x40000000
            && word(6) == ready,
        "invalid allocation or publication state"
    );
    Ok(word(1))
}

pub(super) fn compatible(
    run: &Run,
    dir: &Path,
    src: &mut Node,
    dst: &mut warm::Standby,
    expected: u64,
) -> Result<bool> {
    dst.check_ready()?;
    let addr = control_address(run, "source")?;
    let path = dir.join("abi-header");
    src.monitor
        .call("pmemsave", json!({"val":addr,"size":56,"filename":path}))?;
    let source = header(&fs::read(&path)?, 0)?;
    fs::remove_file(path)?;
    let mut bytes = [0u8; 56];
    dst.mem.read_exact_at(&mut bytes, dst.page)?;
    let receiver = header(&bytes, 2)?;
    ensure!(
        source == expected && src.status()? == "running",
        "unexpected FP source"
    );
    let compatible = source == receiver;
    run.event(
        json!({"phase":"fp-abi","source":source,"receiver":receiver,"compatible":compatible}),
    )?;
    Ok(compatible)
}

#[test]
fn reject_bad_headers() -> Result<()> {
    let mut raw = [0u8; 56];
    for (i, w) in [0x414f534558503031u64, 7, 256, 0x40000000, 0, 0, 2]
        .iter()
        .enumerate()
    {
        raw[8 * i..8 * i + 8].copy_from_slice(&w.to_le_bytes());
    }
    assert_eq!(header(&raw, 2)?, 7);
    assert!(header(&raw[..55], 2).is_err());
    assert!(header(&raw, 0).is_err());
    for byte in [0, 8, 16, 24, 48] {
        raw[byte] ^= 128;
        assert!(header(&raw, 2).is_err());
        raw[byte] ^= 128;
    }
    Ok(())
}

fn second_tag(id: &str) -> Result<String> {
    Ok(format!("{:016x}", !u64::from_str_radix(id, 16)?))
}

pub(super) type Pair = [(u32, u32); 2];

fn progress(output: &str, previous: Option<Pair>) -> Result<Pair> {
    let mut fields = output
        .lines()
        .find_map(|line| line.trim().strip_prefix("owners-"))
        .context("missing process observations")?
        .split_whitespace();
    let mut number = || -> Result<u32> { Ok(fields.next().context("missing counter")?.parse()?) };
    let pair = [(number()?, number()?), (number()?, number()?)];
    ensure!(
        pair[0].0 != pair[1].0 && fields.next().is_none(),
        "invalid owners"
    );
    for (index, (pid, ticks)) in pair.iter().copied().enumerate() {
        let (old, count) = previous.map_or((pid, 0), |p| p[index]);
        ensure!(
            pid > 1 && pid == old && ticks > count,
            "lost CPU progress for {index}"
        );
    }
    Ok(pair)
}

const SAMPLE:&str="sleep 1; printf 'owners-%s %s %s %s\\n' $fpid $(cut -d' ' -f14 /proc/$fpid/stat) $second $(cut -d' ' -f14 /proc/$second/stat)";

pub(super) fn pair_start(
    run: &Run,
    node: &mut Node,
    cc: &mut CcClient,
    profile: &HostProfilePlan,
) -> Result<Pair> {
    let cmd=format!("if dd if=/tmp/fppkg of=/tmp/other bs=4096 skip=3 count=1; then \
        /tmp/fp 3<>/tmp/other >/tmp/second & second=$!; {SAMPLE}; \
        test \"$(dd if=/tmp/other bs=1 count=1 2>/dev/null)\" = R && echo second-$second; fi; printf 'pair-%s\\n' ready");
    let output = node.challenge(cc, profile, &cmd, "pair-ready")?;
    fs::write(run.dir.join("pair-start.console"), &output)?;
    let pair = progress(&output, None)?;
    ensure!(
        output
            .lines()
            .any(|l| l.trim() == format!("second-{}", pair[1].0)),
        "second process did not arm"
    );
    run.event(json!({"phase":"fp-two-owners","start":pair}))?;
    Ok(pair)
}

pub(super) fn pair_finish(
    run: &Run,
    node: &mut Node,
    cc: &mut CcClient,
    profile: &HostProfilePlan,
    id: &str,
    before: Pair,
) -> Result<()> {
    let cmd=format!("{SAMPLE}; printf G | dd of=/tmp/other bs=1 conv=notrunc && wait $second && sha256sum /tmp/second; printf 'pair-%s\\n' done");
    let output = node.challenge(cc, profile, &cmd, "pair-done")?;
    fs::write(run.dir.join("pair-finish.console"), &output)?;
    let after = progress(&output, Some(before))?;
    let pin = format!("{:x}", Sha256::digest(expected(&second_tag(id)?)?));
    ensure!(
        output
            .lines()
            .any(|l| l.split_whitespace().eq([pin.as_str(), "/tmp/second"])),
        "second register bank lost"
    );
    run.event(json!({"phase":"fp-two-owners","finish":after,"second_sha256":pin}))
}

// A post-activation assertion. A cut outside either loop is inconclusive.
pub(super) fn owner(run: &Run, id: &str, cpu: &[u8], digest: &Value) -> Result<()> {
    for (i, tag) in [id.to_owned(), second_tag(id)?].iter().enumerate() {
        if live_at(cpu, tag, 0x420100)? {
            ensure!(
                format!("{:x}", Sha256::digest(expected(tag)?)) == *digest,
                "wrong active bank"
            );
            return run.event(json!({"phase":"fp-owner","active":i,"saved_by_linux":1-i}));
        }
    }
    bail!("neither owner live at suspension")
}

#[test]
fn competing_processes_need_independent_progress() -> Result<()> {
    let pair = progress("owners-103 12 205 7", None)?;
    assert!(progress("owners-103 14 205 8", Some(pair)).is_ok());
    for line in [
        "owners-103 12 205 9",
        "owners-103 13 205 7",
        "owners-205 18 103 13",
        "owners-103 17 103 22",
    ] {
        assert!(progress(line, Some(pair)).is_err());
    }
    let a = "123456789abcdef0";
    let b = second_tag(a)?;
    assert!(expected(a)?[..512]
        .iter()
        .zip(expected(&b)?)
        .all(|(x, y)| *x != y));
    Ok(())
}

#[test]
fn io_delay_preserves_non_storage_backoff() {
    let plan = CutPlan {
        earliest: 2,
        short: false,
        busy_only: true,
        context: None,
    };
    for attempt in 1..=12 {
        assert_eq!(plan.delay_ms(attempt, true, 5), (69 * attempt).min(411));
        assert_eq!(plan.delay_ms(attempt, false, 11), 137 * attempt.min(3));
    }
}

fn sample_clock(
    run: &Run,
    node: &mut Node,
    cc: &mut CcClient,
    profile: &HostProfilePlan,
    phase: &str,
) -> Result<()> {
    let text=node.challenge(cc,profile,
        "printf '\\nclo%s-' ck; dd if=/tmp/ctrl bs=1 skip=1024 count=80 2>/dev/null; printf '\\ntime-%s\\n' sampled",
        "time-sampled")?;
    fs::write(run.dir.join(format!("{phase}.console")), &text)?;
    let stats = guest_clock::parse(&text)?;
    if phase == "clock-start" {
        guest_clock::baseline(&stats)?;
    }
    run.event(json!({"phase":phase,"stats":stats}))?;
    if phase == "clock-finish" {
        let initial =
            guest_clock::parse(&fs::read_to_string(run.dir.join("clock-start.console"))?)?;
        guest_clock::validate(&initial, &stats)?;
    }
    Ok(())
}

#[test]
fn context_backoff_preserves_other_waits() {
    let plan = CutPlan {
        earliest: 2,
        short: false,
        busy_only: false,
        context: Some(ContextWait::Early),
    };
    let paced = CutPlan {
        context: Some(ContextWait::Paced),
        ..plan
    };
    for attempt in 1..=12 {
        let expected = [23, 46, 69, 137, 274, 411][attempt.min(6) as usize - 1];
        assert_eq!(
            paced.delay_ms(attempt, false, 11),
            [23, 46, 69, 69, 69, 69, 69, 69, 137, 274, 411, 411][attempt as usize - 1]
        );
        assert_eq!(plan.delay_ms(attempt, false, 11), expected);
        for (busy, code) in [(true, 5), (false, 12), (false, 0)] {
            assert_eq!(paced.delay_ms(attempt, busy, code), 137 * attempt.min(3));
            assert_eq!(plan.delay_ms(attempt, busy, code), 137 * attempt.min(3));
        }
    }
}

#[test]
fn drain_step_counts_only_context_refusals() {
    let plan = CutPlan {
        earliest: 2,
        short: false,
        busy_only: false,
        context: Some(ContextWait::Drain11),
    };
    let mut refusals = Refusals::default();
    assert!(plan.context.unwrap().polls());
    assert_eq!(refusals.delay(&plan, 1, false, 12), 137);
    for (i, expected) in [11, 22, 33, 44, 55, 66, 77, 88, 137, 274, 411]
        .into_iter()
        .enumerate()
    {
        assert_eq!(refusals.delay(&plan, i as u64 + 2, false, 11), expected);
    }
}

#[test]
fn storage_pressure_does_not_age_cpu_retries() {
    let plan = CutPlan {
        earliest: 2,
        short: false,
        busy_only: false,
        context: Some(ContextWait::Split),
    };
    let mut refused = Refusals::default();
    for (i, (code, expected)) in [
        (5, 69),
        (5, 138),
        (5, 207),
        (5, 276),
        (11, 23),
        (12, 411),
        (11, 46),
        (5, 345),
        (11, 69),
        (5, 411),
        (11, 137),
    ]
    .into_iter()
    .enumerate()
    {
        assert_eq!(
            refused.delay(&plan, i as u64 + 1, code == 5, code),
            expected
        );
    }
}

// A completed EOI does not guarantee an empty list at the next cut.
// Read only the local diagnostic word from the existing source mapping.
pub(super) fn wait_for_timer(
    file: &File,
    page: u64,
    generation: u64,
    start: Instant,
) -> Result<Value> {
    ensure!(
        (1..=11).contains(&generation)
            && (0x40000000..0xc0000000).contains(&page)
            && page % 4096 == 0
            && file.metadata()?.len() == 2 << 30,
        "invalid timer source"
    );
    let begin = start.elapsed().as_micros();
    let mut polls = 0;
    loop {
        let mut buf = [0u8; 8];
        file.read_exact_at(&mut buf, page - 0x40000000 + 509 * 8)?;
        polls += 1;
        let seen = u64::from_le_bytes(buf);
        ensure!(
            seen == generation * 2 - 1 || seen == generation * 2,
            "stale timer generation"
        );
        let end = start.elapsed().as_micros();
        if seen == generation * 2 || end - begin >= 150_000 {
            return Ok(json!({"generation":generation,"seen":seen,"begin_us":begin,
                "end_us":end,"polls":polls,"observed":seen==generation*2}));
        }
        ensure!(polls < 160, "timer poll bound exceeded");
        sleep(Duration::from_millis(1));
    }
}

#[test]
fn timer_observation_rejects_stale_or_foreign_generations() -> Result<()> {
    use std::os::unix::fs::FileExt;
    let file = tempfile::tempfile()?;
    let read = |n| wait_for_timer(&file, 0x40000000, n, Instant::now());
    assert!(read(1).is_err());
    file.set_len(2 << 30)?;
    file.write_all_at(&4u64.to_le_bytes(), 509 * 8)?;
    for n in [0, 1, 3, 12] {
        assert!(read(n).is_err());
    }
    assert_eq!(read(2)?["observed"], true);
    file.write_all_at(&3u64.to_le_bytes(), 509 * 8)?;
    assert_eq!(read(2)?["observed"], false);
    Ok(())
}

// Only a scheduling hint. Even an immediate completion requires a new
// CC suspension and the full VMM export checks. File access stays in
// the existing trusted controller, never a guest or a remote principal.
pub(super) fn wait_for_drain(
    file: &File,
    page: u64,
    blocked: u64,
    initial: u64,
    start: Instant,
) -> Result<Value> {
    ensure!(
        (1..12).contains(&blocked)
            && (0x40000000..0xc0000000).contains(&page)
            && page % 4096 == 0
            && file.metadata()?.len() == 2 << 30,
        "invalid drain source"
    );
    let done = blocked * 2;
    ensure!(
        initial == done - 1 || initial == done,
        "unexpected drain generation"
    );
    let budget = if blocked == 1 { 1500u64 } else { 200 };
    let begin = start.elapsed().as_micros();
    let mut polls = 0;
    loop {
        let mut buf = [0u8; 8];
        file.read_exact_at(&mut buf, page - 0x40000000 + 510 * 8)?;
        polls += 1;
        let seen = u64::from_le_bytes(buf);
        ensure!(seen >= initial && seen <= done, "invalid drain progress");
        let end = start.elapsed().as_micros();
        if seen == done || end - begin >= u128::from(budget) * 1000 {
            return Ok(json!({"initial":initial,"seen":seen,"polls":polls,
                "budget_ms":budget,"begin_us":begin,"end_us":end}));
        }
        ensure!(polls < 800, "drain poll bound exceeded");
        sleep(Duration::from_millis(2));
    }
}

#[test]
fn drain_requires_matching_generation_and_backing() -> Result<()> {
    use std::os::unix::fs::FileExt;
    let file = tempfile::tempfile()?;
    let read = |page, count, initial| wait_for_drain(&file, page, count, initial, Instant::now());
    let page = 0xbffff000;
    assert!(read(page, 1, 1).is_err());
    file.set_len(2 << 30)?;
    let offset = page - 0x40000000 + 510 * 8;
    file.write_all_at(&4u64.to_le_bytes(), offset)?;
    assert!(read(page, 1, 1).is_err());
    assert!(read(page, 2, 2).is_err());
    assert!(read(page, 3, 5).is_err());
    assert!(read(page + 1, 2, 3).is_err());
    assert!(read(page + 4096, 2, 3).is_err());
    assert!(read(page, 12, 23).is_err());
    let completed = read(page, 2, 3)?;
    assert_eq!(completed["seen"], 4);
    assert_eq!(completed["polls"], 1);
    assert_eq!(completed["budget_ms"], 200);
    Ok(())
}

#[test]
fn deferred_drain_only_skips_the_first_busy_generation() {
    let policy = ContextWait::DeferredDrain;
    let plan = CutPlan {
        earliest: 2,
        short: false,
        busy_only: false,
        context: Some(policy),
    };
    let mut counts = Refusals::default();
    assert_eq!(counts.delay(&plan, 1, false, 11), 23);
    assert!(!policy.poll_busy(1));
    assert_eq!(counts.delay(&plan, 2, true, 5), 69);
    assert!(policy.poll_busy(2));
    assert_eq!(counts.delay(&plan, 4, false, 11), 46);
    assert!(ContextWait::Drain.poll_busy(1));
    assert!(!ContextWait::Split.poll_busy(2));
}
