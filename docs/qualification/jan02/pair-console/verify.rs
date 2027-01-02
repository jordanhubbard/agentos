// SPDX-License-Identifier: BSD-2-Clause
// Independent check against the harness's binary UART snapshots.
use std::{env, fs};

fn main() {
    let args: Vec<_> = env::args().collect();
    let raw = fs::read(&args[1]).unwrap();
    let text = fs::read_to_string(&args[2]).unwrap();
    let mut lines = text.lines();
    assert_eq!(
        lines.next().unwrap(),
        format!("collector={} first=0 next={} skipped=0", args[3], raw.len())
    );
    let mut decoded = vec![];
    for row in lines {
        let (offset, data) = row.split_once(" | ").unwrap();
        assert_eq!(offset, format!("{:016x}", decoded.len()));
        let start = decoded.len();
        let mut bytes = data.bytes();
        while let Some(byte) = bytes.next() {
            match byte {
                b'\\' => match bytes.next().unwrap() {
                    b'\\' => decoded.push(b'\\'),
                    b'x' => {
                        let digits = [bytes.next().unwrap(), bytes.next().unwrap()];
                        decoded.push(
                            u8::from_str_radix(std::str::from_utf8(&digits).unwrap(), 16).unwrap(),
                        );
                    }
                    _ => panic!("invalid escape"),
                },
                b' '..=b'~' => decoded.push(byte),
                _ => panic!("unsafe terminal byte"),
            }
        }
        assert!((1..=64).contains(&(decoded.len() - start)));
    }
    assert!(raw == decoded);
    println!("{} matched {} bytes", args[3], raw.len());
}
