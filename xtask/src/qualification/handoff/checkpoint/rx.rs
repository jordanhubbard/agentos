// Snapshot an immutable prefix after the HTTP job. The receiver may still
// append entries, so copy the count first and ignore later publications.
use super::*;

pub(super) fn snapshot(mem: &File, offset: u64, hz: u64) -> Result<Value> {
    let mut header = [0u8; 16];
    mem.read_exact_at(&mut header, offset)?;
    let mut data = [0u8; 4080];
    mem.read_exact_at(&mut data, offset + 16)?;
    let mut result = decode(&header, &data, hz)?;
    if matches!(
        std::env::var("AOS_RECEIVER_PERIOD").as_deref(),
        Ok("seven-path"
            | "seven-net20"
            | "seven-net20-guest36"
            | "seven-net20-guest56"
            | "seven-net20-guest56-blk2"
            | "seven-net20-guest36-blk50"
            | "seven-net10-guest36")
    ) {
        result["origin_ticks"] = json!(u64::from_le_bytes(data[..8].try_into()?));
    }
    Ok(result)
}

fn decode(header: &[u8; 16], data: &[u8; 4080], hz: u64) -> Result<Value> {
    let magic = u64::from_le_bytes(header[..8].try_into()?);
    let count = u32::from_le_bytes(header[8..12].try_into()?) as usize;
    let lost = u32::from_le_bytes(header[12..].try_into()?);
    ensure!(
        magic == 0x414f535258303031
            && hz > 0
            && (1..=255).contains(&count)
            && (lost == 0 || count == 255),
        "invalid receiver trace header"
    );
    let mut events = Vec::with_capacity(count);
    let mut previous = 0;
    let mut origin = 0;
    let (mut wake, mut eoi, mut duplicates) = (0, 0, 0);
    for (i, b) in data.chunks_exact(16).take(count).enumerate() {
        let ticks = u64::from_le_bytes(b[..8].try_into()?);
        let rx = u16::from_le_bytes(b[8..10].try_into()?);
        let tx = u16::from_le_bytes(b[10..12].try_into()?);
        let (status, slots, pending, reason) = (b[12], b[13], b[14], b[15]);
        ensure!(
            ticks >= previous
                && status <= 3
                && slots < 16
                && pending <= 1
                && reason <= 3
                && (reason == 1) == (i == 0),
            "invalid receiver sample {i}"
        );
        if i == 0 {
            origin = ticks;
        }
        previous = ticks;
        let us = u128::from(ticks - origin) * 1_000_000 / u128::from(hz);
        if reason == 2 {
            wake += 1;
        }
        if reason == 3 {
            eoi += 1;
        }
        if slots.count_ones() > 1 {
            duplicates += 1;
        }
        events.push(json!([us, rx, tx, status, slots, pending, reason]));
    }
    // last_idx is VMM-owned. The short transaction cannot wrap an entire
    // 16-bit counter. Compare for change without assuming numerical order.
    let moved = |i: usize| events.iter().any(|s| s[i] != events[0][i]);
    Ok(json!({"hz":hz,"lost":lost,"wake":wake,"maintenance":eoi,
              "multi_slot_samples":duplicates,"rx_progress":moved(1),
              "tx_progress":moved(2),"events":events}))
}

pub(super) fn require_progress(trace: &Value) -> Result<()> {
    ensure!(
        trace["lost"] == 0 && trace["multi_slot_samples"] == 0,
        "incomplete trace or duplicated guest network IRQ"
    );
    ensure!(
        trace["rx_progress"] == true
            && trace["tx_progress"] == true
            && trace["wake"].as_u64().unwrap_or_default() > 0
            && trace["maintenance"].as_u64().unwrap_or_default() > 0,
        "missing bidirectional queue, wake or maintenance evidence"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reject_bad_prefix_and_ignore_unpublished_tail() {
        let mut h = [0; 16];
        h[..8].copy_from_slice(&0x414f535258303031u64.to_le_bytes());
        let mut d = [0; 4080];
        d[0] = 42;
        d[15] = 1;
        for count in [0u32, 256, u32::MAX] {
            h[8..12].copy_from_slice(&count.to_le_bytes());
            assert!(decode(&h, &d, 1000).is_err());
        }
        h[8..12].copy_from_slice(&1u32.to_le_bytes());
        assert!(decode(&h, &d, 0).is_err());
        assert_eq!(
            decode(&h, &d, 1000).unwrap()["events"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        h[8] = 2;
        assert!(decode(&h, &d, 1000).is_err());
        d[16] = 43;
        for (index, value) in [(28, 4), (29, 16), (30, 2), (31, 1), (31, 4)] {
            d[index] = value;
            assert!(decode(&h, &d, 1000).is_err());
            d[index] = 0;
        }
        h[0] ^= 1;
        assert!(decode(&h, &d, 1000).is_err());
    }

    #[test]
    fn require_both_cursors_and_irq_lifecycle() {
        let mut h = [0; 16];
        h[..8].copy_from_slice(&0x414f535258303031u64.to_le_bytes());
        h[8] = 3;
        let mut d = [0; 4080];
        d[8..10].copy_from_slice(&u16::MAX.to_le_bytes());
        d[15] = 1;
        d[31] = 2;
        d[42] = 1;
        d[47] = 3;
        require_progress(&decode(&h, &d, 1).unwrap()).unwrap();
        for (index, value) in [(31, 0), (47, 0), (42, 0), (29, 3)] {
            let mut bad = d;
            bad[index] = value;
            assert!(require_progress(&decode(&h, &bad, 1).unwrap()).is_err());
        }
        d[8..10].fill(0);
        assert!(require_progress(&decode(&h, &d, 1).unwrap()).is_err());
    }

    #[test]
    fn count_duplicate_slots_wakes_maintenance_and_loss() {
        let mut h = [0; 16];
        h[..8].copy_from_slice(&0x414f535258303031u64.to_le_bytes());
        h[8] = 255;
        h[12] = 5;
        let mut d = [0; 4080];
        d[15] = 1;
        d[29] = 5;
        d[31] = 2;
        d[47] = 3;
        for i in 0..255 {
            d[i * 16] = i as u8;
        }
        let trace = decode(&h, &d, 100000).unwrap();
        assert_eq!(trace["lost"], 5);
        assert!(require_progress(&trace).is_err());
        assert_eq!(trace["multi_slot_samples"], 1);
        assert_eq!(trace["wake"], 1);
        assert_eq!(trace["maintenance"], 1);
        assert_eq!(trace["events"][254][0], 2540);
    }
}
