// SPDX-License-Identifier: BSD-2-Clause
//! A fresh managed ARM board per owner. No writable local backing file.
use super::*;
use crate::cmd_test::qualification::{
    arm, provision, quorum::membership::gateway::guest as managed, RunningBoard,
};
use crate::cmd_test::{
    cc_send_console_line, destroy_guest_via_cc, try_create_guest_via_cc, CcClient, HostProfilePlan,
    VIBEOS_ARCH_AARCH64,
};
const JOURNAL: usize = 8192 * 512;
const CAPACITY: usize = 64 << 20;

pub(super) struct Board {
    vm: RunningBoard,
    cc: CcClient,
    plan: HostProfilePlan,
    handle: u32,
    epoch: u32,
}

impl Board {
    pub(super) fn pid(&self) -> i32 {
        self.vm.0 .0.id() as i32
    }
    fn command(&mut self, run: &Run, cmd: &str, marker: &str) -> Result<()> {
        ensure!(!cmd.contains(marker), "echoable receipt");
        cc_send_console_line(&mut self.cc, self.handle, cmd.as_bytes())?;
        let result = managed::expect(&mut self.cc, &self.plan, self.handle, " end\r\n")?;
        let mut log = File::options()
            .append(true)
            .create(true)
            .open(run.dir.join(format!("guest-{}.txt", self.epoch)))?;
        log.write_all(result.as_bytes())?;
        ensure!(
            result.contains(&format!("{marker} end\r\n")),
            "guest {} missing {marker}",
            self.epoch
        );
        run.event(json!({"phase":"guest-receipt","epoch":self.epoch,"receipt":marker}))
    }

    pub(super) fn boot(run: &Run, links: &Links, epoch: u32) -> Result<Self> {
        let input =
            PathBuf::from(std::env::var_os("AOS_MANAGED_DIR").context("missing managed image")?);
        let role = if epoch == 1 { "alpha" } else { "beta" };
        let dir = run.dir.join(format!("arm-{role}"));
        fs::create_dir(&dir)?;
        let pins = provision::installed::managed_pins();
        for ((file, len), pin) in [("loader.elf", 89456), ("agentos.img", 81453520)]
            .into_iter()
            .zip(&pins)
        {
            provision::snapshot(&input.join(file), &dir.join(file), len, pin)?;
        }
        let board = Run {
            root: run.root.clone(),
            dir,
            start: run.start,
        };
        let vm = arm::launch_board(
            &board,
            "native",
            None,
            true,
            false,
            None,
            None,
            Some(&links.dir.join(role)),
        )?;
        let mut cc = CcClient::connect_until(
            &vm.2.path().join("cc"),
            Instant::now() + Duration::from_secs(15),
        )?;
        let plan = managed::profile()?;
        let handle = try_create_guest_via_cc(&mut cc, 1, VIBEOS_ARCH_AARCH64, 512)?
            .map_err(|e| anyhow::anyhow!("create refused {e:?}"))?;
        let login = managed::expect(&mut cc, &plan, handle, "login:")?;
        ensure!(
            handle != 0 && login.contains("Welcome to Buildroot"),
            "missing guest login"
        );
        fs::write(board.dir.join("login.txt"), login)?;
        cc_send_console_line(&mut cc, handle, b"root")?;
        managed::expect(&mut cc, &plan, handle, "# ")?;
        run.event(json!({"phase":"guest-login","epoch":epoch,"handle":handle,"pins":pins}))?;
        let mut this = Self {
            vm,
            cc,
            plan,
            handle,
            epoch,
        };
        this.command(run,"test \"$(cat /sys/block/vda/size)\" = 131072 && ifconfig eth0 10.0.2.15 up && printf 'devices-%s end\\n' ready || echo failed end;","devices-ready")?;
        if epoch == 2 {
            this.read(run, &links.id, 1)?;
        }
        this.command(run,"wget -q -O /tmp/body http://10.0.2.100/proof && printf 'fetch-%s end\\n' \"$(cat /tmp/body)\" || echo failed end;",&format!("fetch-aos-{}-{epoch}",links.id))?;
        this.command(run,&format!("dd if=/tmp/body of=/dev/vda bs=512 seek={} 2>/dev/null && sync && echo 3 >/proc/sys/vm/drop_caches && printf 'sync-%s end\\n' done || echo failed end;",16384+epoch*8),"sync-done")?;
        this.read(run, &links.id, epoch)?;
        Ok(this)
    }

    fn read(&mut self, run: &Run, id: &str, epoch: u32) -> Result<()> {
        self.command(run,&format!("v=$(dd if=/dev/vda bs=512 skip={} count=1 2>/dev/null | head -n 1); printf 'disk-%s end\\n' \"$v\"",16384+epoch*8),&format!("disk-aos-{id}-{epoch}"))
    }

    fn stop(&mut self) -> Result<()> {
        destroy_guest_via_cc(&mut self.cc, self.handle, Some(&self.plan))?;
        self.vm.1.quit(&mut self.vm.0)
    }
}

pub(super) fn sample(
    run: &Run,
    links: &Links,
    role: &str,
    port: u16,
    label: &str,
) -> Result<[u32; 6]> {
    let name = format!("guest-{role}-{label}");
    let home = links.dir.join(role);
    let mut ssh =
        crate::cmd_test::seeded_ssh_command(&home.join("admin"), port, &home.join("known"), "root");
    ssh.env_remove("SSH_AUTH_SOCK");
    let mut child = run.launch_query(ssh.arg("/bin/aos-custody 4"), &name)?;
    child.finish(10)?;
    let row = fs::read_to_string(run.dir.join(format!("{name}.log")))?;
    let values: [u32; 6] = row
        .split_whitespace()
        .map(str::parse)
        .collect::<Result<Vec<_>, _>>()?
        .try_into()
        .ok()
        .context("guest counters")?;
    run.event(json!({"phase":"guest-counters","role":role,"stage":label,"accepted":[values[0],values[1]],"blocked":[values[2],values[3]],"blocked_writes":[values[4],values[5]]}))?;
    Ok(values)
}

pub(super) fn exercise(run: &Run, links: &Links, alpha: &mut Board, admin: [u16; 2]) -> Result<()> {
    let mut beta = Board::boot(run, links, 2)?;
    let s = sample(run, links, "storage", admin[0], "before")?;
    let n = sample(run, links, "network", admin[1], "before")?;
    alpha.command(run,"if wget -O /tmp/stale http://10.0.2.100/proof; then echo failed end; else printf 'network-%s end\\n' refused; fi","network-refused")?;
    alpha.command(run,"echo 3 >/proc/sys/vm/drop_caches; if dd if=/dev/vda of=/tmp/stale bs=512 skip=16400 count=1; then echo failed end; else printf 'disk-%s end\\n' refused; fi","disk-refused")?;
    alpha.command(run,"if dd if=/dev/zero of=/dev/vda bs=4096 seek=2050 count=1 conv=fsync; then echo failed end; else printf 'write-%s end\\n' refused; fi","write-refused")?;
    for (i, (role, prior)) in [("storage", s), ("network", n)].into_iter().enumerate() {
        let now = sample(run, links, role, admin[i], "after")?;
        if role == "storage" {
            ensure!(
                now[4] > prior[4] && now[2].saturating_sub(prior[2]) > now[4] - prior[4],
                "missing separate read and write denials"
            );
        }
        ensure!(
            prior[0] > 0 && prior[1] > 0 && now[0] == prior[0] && now[2] > prior[2] && now[3] == 0,
            "missing guest fencing"
        );
    }
    beta.command(
        run,
        "echo 3 >/proc/sys/vm/drop_caches && printf 'drop-%s end\\n' ok",
        "drop-ok",
    )?;
    beta.read(run, &links.id, 2)?;
    beta.stop()?;
    alpha.stop()
}

pub(super) fn verify(run: &Run, data: &[u8], id: &str) -> Result<()> {
    ensure!(data.len() == JOURNAL + CAPACITY, "volume size");
    let mut expected = vec![0u8; CAPACITY];
    for epoch in [1, 2] {
        let offset = (16384 + epoch * 8) * 512;
        let bytes = format!("aos-{id}-{epoch}\n");
        expected[offset..offset + bytes.len()].copy_from_slice(bytes.as_bytes());
    }
    ensure!(data[JOURNAL..] == expected, "guest volume differs");
    run.event(json!({"phase":"guest-volume","bytes":CAPACITY,"verified":true}))
}

#[test]
fn validate_guest_payload_and_unused_bytes() -> Result<()> {
    let dir = private_dir().tempdir()?;
    let run = Run {
        root: dir.path().into(),
        dir: dir.path().into(),
        start: Instant::now(),
    };
    let id = "000000000000abcd";
    let mut data = vec![0u8; JOURNAL + CAPACITY];
    for (sector, text) in [
        (16392, "aos-000000000000abcd-1\n"),
        (16400, "aos-000000000000abcd-2\n"),
    ] {
        let offset = JOURNAL + 512 * sector;
        data[offset..offset + text.len()].copy_from_slice(text.as_bytes());
    }
    verify(&run, &data, id)?;
    assert!(verify(&run, &data[1..], id).is_err());
    assert!(verify(&run, &data, "000000000000abce").is_err());
    for offset in [
        JOURNAL,
        JOURNAL + 16392 * 512,
        JOURNAL + 16400 * 512,
        data.len() - 1,
    ] {
        data[offset] ^= 1;
        assert!(verify(&run, &data, id).is_err());
        data[offset] ^= 1;
    }
    Ok(())
}
