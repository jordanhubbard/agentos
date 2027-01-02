// SPDX-License-Identifier: BSD-2-Clause
//! Six UART replies for one Arm progress job, independent of SSH and placement.
use anyhow::{ensure, Result};

pub(super) const FLOOD_MIN: u64 = 4096;

// Return the four counters at each reply. The two evidence paths differ
// only after a structurally valid exchange has stopped the worker.
pub(super) fn decode(wire: &[u8]) -> Result<[[u64; 4]; 6]> {
    ensure!(wire.len() == 6 * 39, "expected six Arm progress frames");
    let mut rows = [[0; 4]; 6];
    for (i, frame) in wire.chunks_exact(39).enumerate() {
        let done = u8::from(i >= 4);
        let active = u8::from((1..=3).contains(&i));
        ensure!(
            frame[..6] == [1, i as u8 + 1, 4, active, 1 + done, done]
                && frame.iter().fold(0, |a, b| a ^ b) == 0,
            "bad progress frame {i}"
        );
        let words = std::array::from_fn(|j| {
            u64::from_le_bytes(frame[6 + 8 * j..14 + 8 * j].try_into().unwrap())
        });
        ensure!(
            words[1] == 0 && words[3] == 0,
            "foreign counters in frame {i}"
        );
        if i == 0 {
            ensure!(words == [0; 4], "nonzero initial counters");
        } else {
            ensure!(
                words[0] >= rows[i - 1][0] && words[2] >= rows[i - 1][2],
                "counter regression in frame {i}"
            );
        }
        rows[i] = words;
    }
    ensure!(rows[4] == rows[5], "unstable stopped counters");
    ensure!(rows[3][0] > rows[2][0], "flat progress interval");
    Ok(rows)
}

#[test]
fn challenge_frames_with_valid_checksums() -> Result<()> {
    let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/qualification/jan01/arm-uart-period/live");
    for name in ["1-stock", "5-uart"] {
        let wire = std::fs::read(base.join(name).join("control.tx"))?;
        let rows = decode(&wire)?;
        for i in 0..6 {
            for field in [0, 1, 2, 3, 4, 5, 14, 30] {
                let mut data = wire.clone();
                data[i * 39 + field] ^= 1;
                data[i * 39 + 38] ^= 1;
                ensure!(decode(&data).is_err(), "accepted frame {i} field {field}");
            }
        }
        for (index, counter, value) in [
            (0, 0, 1),
            (0, 2, 1),
            (4, 0, rows[3][0] - 1),
            (3, 0, rows[2][0]),
            (3, 2, 0),
            (5, 0, rows[4][0] + 1),
            (5, 2, rows[4][2] + 1),
        ] {
            let mut data = wire.clone();
            let frame = &mut data[index * 39..][..39];
            let offset = 6 + counter * 8;
            frame[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
            frame[38] = frame[..38].iter().fold(0, |a, b| a ^ b);
            ensure!(
                decode(&data).is_err(),
                "accepted row {index} counter {counter}"
            );
        }
    }
    Ok(())
}
