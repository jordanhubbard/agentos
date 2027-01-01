// SPDX-License-Identifier: BSD-2-Clause
fn main() {
    let b = std::fs::read(std::env::args().nth(1).unwrap()).unwrap();
    let p = b.strip_prefix(b"P6\n1920 1080\n255\n").unwrap();
    assert_eq!(p.len(), 1920 * 1080 * 3);
    let mut other = 0;
    for (i, rgb) in p.chunks_exact(3).enumerate() {
        let (x, y) = (i % 1920, i / 1920);
        if x < 512 && y < 16 {
            assert_eq!(
                rgb,
                if x & 8 == 0 {
                    [0, 255, 0]
                } else {
                    [255, 255, 255]
                }
            );
        } else if rgb != [0, 0, 0] {
            other += 1;
        }
    }
    println!("8192 pixels match; outside nonblack {other}");
}
