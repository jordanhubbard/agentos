// SPDX-License-Identifier: BSD-2-Clause
//! Kill only the direct QEMU child of this disposable Linux test.
use std::fs::{self, File};
use std::io::Read;
use std::os::unix::process::ExitStatusExt;
use std::process::{Child, Command};
use std::time::{Duration, Instant};

struct Guest(Child);
impl Drop for Guest {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn main() {
    let mut args = std::env::args_os().skip(1);
    let dir = std::path::PathBuf::from(args.next().unwrap());
    let log = dir.join("6.log");
    assert_eq!(fs::symlink_metadata(&log).unwrap().len(), 0);
    let exe = args.next().unwrap();
    assert_eq!(exe, "qemu-system-x86_64");
    let mut guest = Guest(Command::new(exe).args(args).spawn().unwrap());
    let start = Instant::now();
    let mut serial = File::open(log).unwrap().take(1 << 20);
    let mut data = Vec::new();
    loop {
        assert!(guest.0.try_wait().unwrap().is_none(), "early QEMU exit");
        serial.read_to_end(&mut data).unwrap();
        assert_ne!(serial.limit(), 0);
        if data.ends_with(b"\nCM5_CRASH saved 5/3\n") {
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(105), "missing save");
        std::thread::sleep(Duration::from_millis(5));
    }
    guest.0.kill().unwrap();
    assert_eq!(guest.0.wait().unwrap().signal(), Some(9));
    fs::write(
        dir.join("cut.json"),
        "{\"slot\":6,\"signal\":9,\"after_save\":\"5/3\"}\n",
    )
    .unwrap();
}
