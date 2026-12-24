// SPDX-License-Identifier: BSD-2-Clause
//! Replay the extra timestamps from the diagnostic image only.
use std::{fs, path::Path};

#[test]
fn collector_delay_is_bounded_by_the_charged_batch() {
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/qualification/dec24/trace-phases");
    for (i, expected) in [
        [99, 2, 3, 5, 11, 470539860, 9547533, 12953764],
        [99, 4, 2, 2, 14, 363308948, 13637626, 5852933],
        [96, 3, 1, 4, 12, 382484173, 11432286, 3398414],
    ]
    .into_iter()
    .enumerate()
    {
        let text = fs::read_to_string(root.join(format!("{}.txt", i + 1))).unwrap();
        let mut lines = text.lines().filter(|l| !l.starts_with("[xtask:test]"));
        let mut stats = [0u64; 8];
        for generation in 1..=100 {
            let mut row = |name: &str| {
                let mut fields = lines.next().unwrap().split_whitespace();
                assert_eq!(fields.next(), Some(name));
                assert_eq!(fields.next().unwrap().parse::<u64>().unwrap(), generation);
                fields
                    .map(|v| v.parse::<u64>().unwrap())
                    .collect::<Vec<_>>()
            };
            let [peer, published]: [u64; 2] = row("peer-ticks").try_into().unwrap();
            let [plain, charged]: [u64; 2] = row("batch-ticks").try_into().unwrap();
            let [delay]: [u64; 1] = row("peer-drain").try_into().unwrap();
            let [work, signal, wait, yields]: [u64; 4] = row("batch-phases").try_into().unwrap();
            assert!(peer > 0 && plain > 0 && peer + plain < 62_500_000);
            assert!(work > 0 && signal > 0 && work + signal + wait <= charged);
            assert!(published > 0 && published + charged <= delay && delay < 62_500_000);
            for (j, ticks) in [work, signal, wait].into_iter().enumerate() {
                stats[j] += u64::from(ticks >= 1_562_500);
                stats[j + 5] += ticks;
            }
            stats[3] += u64::from(yields > 0);
            stats[4] += yields;
        }
        assert_eq!(stats, expected);
        assert!(lines
            .next()
            .unwrap()
            .starts_with("PASS [board=qemu_virt_aarch64]"));
        assert!(lines.next().is_none());
    }
}
