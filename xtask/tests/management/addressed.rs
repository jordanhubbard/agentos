// SPDX-License-Identifier: BSD-2-Clause
//! The operator test must run in a private Linux network namespace.
//! Only the test forwards TCP. The QEMU managers still bind loopback.
use super::*;
use anyhow::Context;
use serde_json::Value;
use std::net::TcpStream;

struct Endpoint {
    port: u16,
    address: &'static str,
    pin: PathBuf,
    proxy: Vm,
}
pub(super) struct Pair {
    arm: Endpoint,
    pc: Endpoint,
}

impl Endpoint {
    fn start(client: &Client, peer: &Client, address: &'static str, out: &Path) -> Result<Self> {
        let pin = client.pin.with_file_name("address.pin");
        for (path, owner) in [
            (&pin, client),
            (&client.pin.with_file_name("address-peer.pin"), peer),
        ] {
            let key = fs::read_to_string(owner.pin.with_file_name("host.pub"))?;
            fs::write(path, format!("{address} {key}"))?;
        }
        let dest = format!("{address}:22");
        let mut proxy = vm(
            Command::new("/usr/bin/systemd-socket-activate")
                .arg("--listen")
                .arg(&dest)
                .arg("/usr/lib/systemd/systemd-socket-proxyd")
                .arg(format!("127.0.0.1:{}", client.port)),
            &out.join(format!("{address}.proxy")),
        )?;
        let end = Instant::now() + Duration::from_secs(4);
        while TcpStream::connect_timeout(&dest.parse()?, Duration::from_millis(100)).is_err() {
            ensure!(
                Instant::now() < end && proxy.0.try_wait()?.is_none(),
                "private listener unavailable"
            );
            sleep(Duration::from_millis(50));
        }
        Ok(Self {
            port: client.port,
            address,
            pin,
            proxy,
        })
    }

    fn capture(&mut self, client: &Client, boot: &str, out: &Path) -> Result<Value> {
        ensure!(self.proxy.0.try_wait()?.is_none());
        let frame = out.join(format!("{}.frame", self.address));
        let fetch = |pin: &Path| {
            reader(client, None, &frame)
                .env("MGMT_ADDRESS", self.address)
                .env("MGMT_PORT", "22")
                .env("MGMT_KNOWN_HOSTS", pin)
                .output()
        };
        let bad = fetch(&client.pin.with_file_name("address-peer.pin"))?;
        ensure!(
            bad.status.code() == Some(1)
                && bad.stdout.is_empty()
                && !frame.try_exists()?
                && String::from_utf8_lossy(&bad.stderr).contains("management SSH failed")
        );
        let info: Value = serde_json::from_str(&ok(fetch(&self.pin)?)?)?;
        let bytes = fs::read(&frame)?;
        let (header, body) = bytes.split_at(
            bytes
                .iter()
                .position(|&b| b == b'\n')
                .context("missing frame")?
                + 1,
        );
        let header: Value = serde_json::from_slice(header)?;
        ensure!(
            info["boot_id"] == boot
                && header["boot_id"] == boot
                && !body.is_empty()
                && info["length"] == body.len()
                && header["length"] == body.len()
                && body == console_snapshot(client, &capture_status(client)?)?
        );
        Ok(json!({"address":self.address,"port":22,"wrong_host_denied":true,"frame":info}))
    }
}

impl Pair {
    pub(super) fn start(pc: &Client, arm: &Client, out: &Path) -> Result<Option<Self>> {
        if env::var_os("AOS_TEST_ADDRESS").is_none() {
            return Ok(None);
        }
        let interfaces = fs::read_to_string("/proc/net/dev")?;
        let names: Vec<_> = interfaces
            .lines()
            .skip(2)
            .map(|line| line.split(':').next().unwrap().trim())
            .collect();
        ensure!(
            names == ["lo"],
            "use a private loopback-only network namespace"
        );
        let arm_ep = Endpoint::start(arm, pc, "10.77.0.11", out)?;
        let pc_ep = Endpoint::start(pc, arm, "10.77.0.12", out)?;
        Ok(Some(Self {
            arm: arm_ep,
            pc: pc_ep,
        }))
    }

    pub(super) fn capture(
        &mut self,
        pc: &Client,
        arm: &Client,
        boot: &str,
        other: &str,
        out: &Path,
    ) -> Result<()> {
        let rows = [
            self.pc.capture(pc, boot, out)?,
            self.arm.capture(arm, other, out)?,
        ];
        fs::write(
            out.join("addresses.json"),
            serde_json::to_vec_pretty(&rows)?,
        )?;
        Ok(())
    }
}

pub(super) fn member(pair: Option<&Pair>, c: &Client, boot: &str) -> Value {
    if let Some(p) = pair {
        let ep = if p.arm.port == c.port { &p.arm } else { &p.pc };
        assert_eq!(ep.port, c.port);
        json!({"address":ep.address,"boot":boot,"port":22,"identity":c.key,"known_hosts":ep.pin})
    } else {
        json!({"boot":boot,"port":c.port,"identity":c.key,"known_hosts":c.pin})
    }
}
