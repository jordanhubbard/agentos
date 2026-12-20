//! Host-paced load on a verified PCI media console, after the login test.
use super::*;
use anyhow::ensure;
use std::io::Read;

const DISK: &str = "1a94a5d3b650d22459829c93c961b1caaa94b8413d75add31b3a316358b1a262";
const RAM: &str = "080acf35a507ac9849cfcba47dc2ad83e01b75663a516279c8b9d243b719643e";
const ROCKY: &str = "d295310b61c638ca0c81915847d8c358c141a8d1b6b462862c61564c4764b46d";

// Anaconda redraws partial shell input. Do not echo a proof prefix.
// Define a shell-local workload once, then send short invocations.
fn rocky_command(seq: u32) -> String {
    if seq != 1 {
        return format!("aos_cycle {seq}\r");
    }
    concat!(
        "aos_cycle() { ",
        "set -o pipefail && d=$(dd if=/dev/vda iflag=direct bs=1M count=1 status=none | sha256sum) && ",
        "head -c 16777216 /dev/zero >/tmp/payload && r=$(sha256sum /tmp/payload) && ",
        "ping -n -c 1 -W 5 10.0.2.2 >/dev/null && read up idle </proc/uptime && ",
        "printf '%s-%s:%s:%s:%s:end\\n' proof \"$1\" \"${d%% *}\" \"${r%% *}\" \"$up\"; }; aos_cycle 1\r"
    ).into()
}

fn rocky_sample(reply: &str, seq: u32, previous: f64) -> Result<Option<f64>> {
    let text = super::super::visible_console_text(reply);
    if let Some((_, proof)) = text.split_once("proof-") {
        let proof = proof.replace(['\r', '\n'], "");
        let Some((body, _)) = proof.split_once(":end") else {
            return Ok(None);
        };
        let fields: Vec<_> = body.split(':').collect();
        ensure!(
            fields.len() == 4
                && fields[0] == seq.to_string()
                && fields[1] == ROCKY
                && fields[2] == RAM,
            "bad Rocky load proof"
        );
        let up: f64 = fields[3].parse()?;
        ensure!(
            up.is_finite() && up > previous,
            "Rocky guest time stalled or regressed"
        );
        return Ok(Some(up));
    }
    Ok(None)
}

fn command(seq: u32) -> String {
    // No expected output token or digest appears literally in the input.
    format!(
        concat!(
            "sudo -n dd if=/dev/vda iflag=direct bs=1M count=1 status=none | sha256sum && ",
            "head -c 16777216 /dev/zero >/tmp/payload && sha256sum /tmp/payload && ",
            "ping -n -c 1 -W 5 10.0.2.2 && cat /proc/uptime && ",
            "printf 'cycle-%s-ok\\n' {}\r"
        ),
        seq
    )
}

fn sample(reply: &str, seq: u32, previous: f64) -> Result<Option<f64>> {
    let text = super::super::visible_console_text(reply);
    let mut lines = text.lines().map(str::trim);
    let mut uptime = None;
    let mut disk = false;
    let mut ram = false;
    let mut ping = false;
    for line in &mut lines {
        if line.starts_with("cycle-") {
            ensure!(line == format!("cycle-{seq}-ok"), "unexpected cycle reply");
            ensure!(
                disk && ram && ping,
                "media load evidence missing or corrupted"
            );
            let value: f64 = uptime.context("no guest uptime")?;
            ensure!(
                value.is_finite() && value > previous,
                "guest time stalled or regressed"
            );
            return Ok(Some(value));
        }
        if line == format!("{DISK}  -") {
            disk = true;
        }
        if line == format!("{RAM}  /tmp/payload") {
            ram = true;
        }
        if line.starts_with("1 packets transmitted, 1 received, 0% packet loss,") {
            ping = true;
        }
        if ping {
            if let Some((a, b)) = line.split_once(' ') {
                if b.parse::<f64>().is_ok() {
                    uptime = a.parse::<f64>().ok();
                }
            }
        }
    }
    Ok(None)
}

pub(in crate::cmd_test) fn exercise(
    stream: &mut UnixStream,
    log: &Path,
    deadline: Instant,
    seconds: u64,
    rocky: bool,
) -> Result<()> {
    ensure!(matches!(seconds, 60 | 3600), "invalid media load duration");
    let mut out = File::options()
        .append(true)
        .open(log.with_extension("console.log"))?;
    let mut times = File::create(log.with_extension("load.jsonl"))?;
    let start = Instant::now();
    let mut previous = 0.0;
    let mut total = 0;
    for seq in 1..=20000 {
        let begin = Instant::now();
        let until = deadline.min(begin + Duration::from_secs(60));
        let mut reply = Vec::new();
        let request = if rocky {
            rocky_command(seq)
        } else {
            command(seq)
        };
        stream.write_all(request.as_bytes())?;
        loop {
            ensure!(Instant::now() < until, "media load cycle {seq} timed out");
            let mut buf = [0; 4096];
            let n = match stream.read(&mut buf) {
                Ok(0) => bail!("media load console closed"),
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
            total += n;
            ensure!(
                total <= 32 * 1024 * 1024 && reply.len() + n <= 16384,
                "media load console exceeded bound"
            );
            out.write_all(&buf[..n])?;
            reply.extend_from_slice(&buf[..n]);
            let text = String::from_utf8_lossy(&reply);
            ensure!(
                ![
                    "Kernel panic",
                    "Oops:",
                    "emergency shell",
                    "emergency mode",
                    "I/O error"
                ]
                .iter()
                .any(|m| text.contains(m)),
                "media load guest error"
            );
            // A token may be split across reads, including immediately before LF.
            let Some(end) = text.rfind('\n') else {
                continue;
            };
            let parse = if rocky { rocky_sample } else { sample };
            if let Some(uptime) = parse(&text[..=end], seq, previous)? {
                previous = uptime;
                break;
            }
        }
        let elapsed = start.elapsed();
        writeln!(
            times,
            "{}",
            json!({"seq":seq,"elapsed_ms":elapsed.as_millis(),"cycle_ms":begin.elapsed().as_millis(),"guest_uptime_s":previous})
        )?;
        if elapsed >= Duration::from_secs(seconds) {
            ensure!(seq >= 2, "insufficient load cycles");
            return Ok(());
        }
    }
    bail!("load cycle bound reached before requested duration")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rocky_requires_profile_and_fresh_response() {
        let proof = format!("proof-7:{ROCKY}:{RAM}:17.2:end\r\n");
        assert_eq!(rocky_sample(&proof, 7, 17.).unwrap(), Some(17.2));
        assert!(!rocky_command(1).contains("proof-"));
        assert!(rocky_sample("proof-\x1b[K\r\n", 7, 17.).unwrap().is_none());
        assert_eq!(
            rocky_sample(&proof.replace("proof-", "proof-\x1b[K\r\n"), 7, 17.).unwrap(),
            Some(17.2)
        );
        assert!(rocky_sample(&rocky_command(7), 7, 17.).unwrap().is_none());
        assert!(rocky_sample(&proof.replace(ROCKY, DISK), 7, 17.).is_err());
        assert!(rocky_sample(&proof, 8, 17.).is_err());
        assert!(rocky_sample(&proof, 7, 17.2).is_err());
    }
    #[test]
    fn load_requires_ordered_fresh_complete_evidence() {
        let good=format!("{DISK}  -\r\n{RAM}  /tmp/payload\r\n1 packets transmitted, 1 received, 0% packet loss, time 0ms\r\n67.20 5.12\r\ncycle-5-ok\r\n");
        assert_eq!(sample(&good, 5, 65.).unwrap(), Some(67.2));
        assert!(sample(&command(5), 5, 0.).unwrap().is_none());
        assert!(sample(&good, 6, 0.).is_err());
        assert!(sample(&good, 5, 67.2).is_err());
        for part in [DISK, RAM, "1 received", "67.20"] {
            assert!(sample(&good.replace(part, "bad"), 5, 0.).is_err());
        }
    }
}
