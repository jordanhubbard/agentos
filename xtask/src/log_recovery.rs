use anyhow::ensure;

const TAG: &str = "\x1b[36m[operator_session]\x1b[0m ";
const LOSS: &str = "producer reports incomplete writes=0x00000001";
const CLEAN: &str = "clean record after loss";

/// Only current lab images exercise virtual ports before raw collector startup.
pub(super) fn verify_ports(serial: &str) -> anyhow::Result<()> {
    let startup = "[log_drain] starting — agentOS log drain";
    let mut lines = serial
        .lines()
        .filter(|line| line.contains("port probe") || line.contains(startup));
    for port in [1, 9, 10, 99, 100, 110, u32::MAX] {
        let expected = format!("[port{port}] port probe");
        ensure!(
            lines.next() == Some(expected.as_str()),
            "incorrect serial label for port {port}"
        );
    }
    ensure!(
        lines.next() == Some(startup) && lines.next().is_none(),
        "missing raw startup or repeated port probe"
    );
    Ok(())
}

/// Apply after QEMU exits so a duplicate after the readiness marker also fails.
pub(super) fn verify(serial: &str) -> anyhow::Result<()> {
    const NOTICE: &str = "[log_drain] unconfirmed serial messages=0x00000001";
    const RECOVERED: &str = "[log_drain] five malformed receipts rejected and output recovered";
    for (marker, expected) in [
        ("[log_drain] unconfirmed serial messages=", 7),
        (RECOVERED, 1),
        ("[log_drain] partial TX receipt", 1),
        ("[cc_pd] legacy log status and registration denied", 1),
    ] {
        ensure!(
            serial.matches(marker).count() == expected,
            "unexpected receipt count for {marker}"
        );
    }
    let mut lines = serial
        .lines()
        .skip_while(|line| *line != "[log_drain] partial TX receipt verified and output recovered");
    ensure!(lines.next().is_some(), "missing partial TX recovery");
    for probe in ["ACK1", "ACK2", "ACK3", "ACK4", "ACK5"] {
        ensure!(
            serial.matches(probe).count() == 1
                && lines.next() == Some(probe)
                && lines.next() == Some(NOTICE),
            "missing, replayed or unreported serial probe {probe}"
        );
    }
    ensure!(lines.next() == Some(RECOVERED), "missing receipt recovery");
    ensure!(
        serial
            .lines()
            .any(|line| line == "[cc_pd] legacy log status and registration denied"),
        "invalid legacy denial"
    );
    let payload = "x".repeat(255);
    // The 4080-byte ring reserves one byte. Even with both short
    // records pending, 15 complete lines fit. Discard the torn suffix.
    let mut expected = [
        "native log proof: first fragment + second",
        "control probe: A?B?[2KC?D",
    ]
    .into_iter()
    .chain(std::iter::repeat_n(payload.as_str(), 15))
    .chain([CLEAN]);
    let mut count = 0;
    let mut reported = false;
    for line in serial.split_inclusive('\n') {
        if !line.contains("[operator_session]") {
            continue;
        }
        let body = line.strip_prefix(TAG).and_then(|s| s.strip_suffix('\n'));
        // drain_ring samples the loss counter before the head. A scan
        // can announce loss before either pending short line, or on
        // the next scan after the entire oversized append was drained.
        if body == Some(LOSS) {
            ensure!(
                !reported && matches!(count, 0..=2 | 17),
                "duplicate or misplaced loss notice"
            );
            reported = true;
            continue;
        }
        count += 1;
        ensure!(
            body.is_some() && body == expected.next(),
            "invalid operator record {count}"
        );
    }
    ensure!(
        reported && expected.next().is_none(),
        "incomplete operator recovery after {count} records"
    );
    Ok(())
}

const PEER: &str = "\x1b[36m[cc_pd]\x1b[0m quiet peer under pressure";

// The test barrier keeps both rings pending for the first scan.
// verify() independently checks the entire operator stream and recovery.
pub(super) fn verify_fairness(serial: &str) -> anyhow::Result<()> {
    ensure!(
        serial.matches("quiet peer under pressure").count() == 1,
        "missing or duplicate peer"
    );
    let mut count = 0;
    for line in serial.lines() {
        if line == PEER {
            ensure!(
                count == 4,
                "peer after {count} operator records, expected four"
            );
            return Ok(());
        }
        if let Some(payload) = line.strip_prefix(TAG) {
            ensure!(count != 0 || payload == LOSS, "missing initial loss");
            count += 1;
        }
    }
    anyhow::bail!("no attributed peer")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn port_labels() {
        let raw = "[log_drain] starting — agentOS log drain";
        let mut serial = String::new();
        for n in ["1", "9", "10", "99", "100", "110", "4294967295"] {
            serial.push_str(&format!("[port{n}] port probe\r\n"));
        }
        serial.push_str(raw);
        verify_ports(&serial).unwrap();
        for bad in [
            serial.replace("[port1]", "[port10]"),
            serial.replace("[port110]", "t10]"),
            serial.replace("4294967295", "95"),
            serial.replace(raw, &format!("[port0] {raw}")),
            format!("{serial}\n[port1] port probe"),
        ] {
            assert!(verify_ports(&bad).is_err());
        }
    }

    #[test]
    fn peer_turn() {
        let burst = format!("{TAG}{LOSS}\n{TAG}first\n{TAG}second\n{TAG}third\n");
        verify_fairness(&format!("{burst}{PEER}\n")).unwrap();
        for invalid in [
            format!("{PEER}\n{burst}"),
            format!("{burst}{TAG}fourth\n{PEER}\n"),
            format!("{burst}{PEER}\n{PEER}\n"),
            format!("{burst}{}\n", PEER.replace("cc_pd", "other")),
            format!("{}{PEER}\n", burst.replace(LOSS, "loss")),
        ] {
            assert!(verify_fairness(&invalid).is_err());
        }
    }

    #[test]
    fn log_recovery() {
        use std::io::Read;
        let archived = include_str!("../../docs/qualification/dec24/trace-uart/rings.txt");
        assert!(verify(archived).is_err());
        let mut captured = String::new();
        let bytes = include_bytes!("../../docs/qualification/dec25/trace-write/fixed.serial.gz");
        flate2::read::GzDecoder::new(&bytes[..])
            .read_to_string(&mut captured)
            .unwrap();
        let serial = captured.as_str();
        verify(serial).unwrap();
        for bad in [
            serial.replace("ACK2", "ACK1"),
            serial.replace("ACK3", "ACK3\nACK3"),
            serial
                .replace("ACK4", "TEMP")
                .replace("ACK5", "ACK4")
                .replace("TEMP", "ACK5"),
            serial.replace("ACK5", ""),
            serial.replace("five malformed", "four malformed"),
        ] {
            assert!(verify(&bad).is_err());
        }
        let full = format!("{TAG}{}\n", "x".repeat(255));
        let clean = format!("{TAG}{CLEAN}\n");
        let notice = format!("{TAG}{LOSS}\n");
        let without = serial.replace(&notice, "");
        assert!(verify(&without).is_err());
        for before in ["native log proof", "control probe", CLEAN] {
            let start = format!("{TAG}{before}");
            verify(&without.replacen(&start, &format!("{notice}{start}"), 1)).unwrap();
        }
        assert!(verify(&without.replacen(&full, &format!("{full}{notice}"), 1)).is_err());
        for (from, to) in [
            (full.as_str(), String::new()),
            (&full, full.repeat(2)),
            (&full, full.replacen('x', "", 1)),
            (&full, full.replace(TAG, "[other] ")),
            (&full, format!("echo {full}")),
            (&clean, clean.repeat(2)),
            (&clean, clean.trim_end().to_owned()),
            (LOSS, CLEAN.to_owned()),
            ("unconfirmed serial messages=", "unexpected=".to_owned()),
        ] {
            assert!(
                verify(&serial.replacen(from, &to, 1)).is_err(),
                "accepted mutation of {from}"
            );
        }
    }
}
