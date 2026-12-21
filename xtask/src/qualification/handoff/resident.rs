// The fixed resident is local to this experiment. Only the other board
// may be migrated by the cluster controller.
use super::*;
use placement::Load;
use quorum::PairRecovery;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Mode {
    Source,
    Target,
    Loss,
    StaleReserve,
    StaleCommit,
    StaleRelease,
    Reconcile(PairRecovery),
}

pub(super) fn mode(suite: Suite) -> Result<Option<Mode>> {
    let Some(s) = std::env::var_os("AOS_CLUSTER_RESIDENT") else {
        return Ok(None);
    };
    ensure!(matches!(suite, Suite::Cluster), "resident requires cluster");
    ensure!(
        cfg!(target_os = "linux"),
        "resident capacity requires Linux"
    );
    Ok(Some(match s.to_str() {
        Some("source") => Mode::Source,
        Some("target") => Mode::Target,
        Some("loss") => Mode::Loss,
        Some("stale-reserve") => Mode::StaleReserve,
        Some("stale-commit") => Mode::StaleCommit,
        Some("stale-release") => Mode::StaleRelease,
        Some("reconcile") => Mode::Reconcile(PairRecovery::Normal),
        Some("reconcile-race") => Mode::Reconcile(PairRecovery::InventoryRace),
        Some("reconcile-live") => Mode::Reconcile(PairRecovery::ExpireLive),
        Some("reconcile-late") => Mode::Reconcile(PairRecovery::ExpireRestored),
        Some("reconcile-replaced") => Mode::Reconcile(PairRecovery::ReplaceCooldown),
        _ => bail!("unknown resident assignment"),
    }))
}

pub(super) struct Resident {
    vm: Node,
    cc: CcClient,
    _network: (Process, UnixStream),
    _dir: tempfile::TempDir,
    mode: Mode,
    shell: u32,
    start: f64,
}

impl Resident {
    pub(super) fn start(
        run: &Run,
        profile: &HostProfilePlan,
        id: &str,
        mode: Mode,
    ) -> Result<Self> {
        let child = run.child("resident")?;
        let dir = private_dir().tempdir()?;
        let switch = network(&child, dir.path())?;
        let mut vm = Node::start(&child, dir.path(), Boot::Source, None)?;
        let mut cc = vm.connect()?;
        wait_for_guest_console_login_on_cc(
            &vm.cc,
            &mut cc,
            0,
            "buildroot",
            Some(profile),
            Duration::from_secs(150),
            &mut vm.vm.0,
            None,
        )?;
        let text = vm.challenge(&mut cc,profile,&format!("r=resident-{id}; echo $r >/tmp/resident && read t x </proc/uptime && printf 'start-%s %s %s END-%s\\n' $r $$ $t resident"),"END-resident")?;
        fs::write(child.dir.join("before.console"), &text)?;
        let (shell, start) = witness(&text, &format!("start-resident-{id}"))?;
        run.event(json!({"phase":"resident-ready","instance":format!("resident-{id}"),"shell":shell,"uptime":start,"pid":vm.vm.0.id()}))?;
        Ok(Self {
            vm,
            cc,
            _network: switch,
            _dir: dir,
            mode,
            shell,
            start,
        })
    }

    fn load(&mut self, mover: &mut Node, reverse: bool) -> Result<Load> {
        ensure!(
            self.vm.vm.0.try_wait()?.is_none(),
            "resident disappeared before admission"
        );
        ensure!(
            self.vm.status()? == "running" && mover.status()? == "running",
            "inactive board"
        );
        let mut other = [0; 2];
        other[usize::from((self.mode == Mode::Target) ^ reverse)] = self.vm.capacity()?;
        Ok(Load {
            moving: mover.capacity()?,
            other,
        })
    }

    pub(super) fn decide(
        &mut self,
        run: &Run,
        policy: &mut placement::Policy,
        mover: &mut Node,
        reverse: bool,
    ) -> Result<Load> {
        let mut last = None;
        for _ in 0..3 {
            sleep(Duration::from_millis(250));
            let load = self.load(mover, reverse)?;
            let recommend = policy.balance(Instant::now(), load);
            run.event(json!({"phase":"resident-placement","reverse":reverse,"moving_mib":load.moving,"other_mib":load.other,"budgets_mib":[4096,4096],"peaks_mib":load.peaks(),"recommend":recommend}))?;
            if reverse {
                ensure!(
                    !recommend && load.peaks() == Some([2048, 4096]),
                    "unexpected reverse allocation"
                );
            }
            last = Some((load, recommend));
        }
        let (observed, ok) = last.context("no load samples")?;
        if !reverse {
            ensure!(ok, "resident placement would not reduce peak");
            if self.mode == Mode::Loss {
                self.vm.crash()?;
                run.event(json!({"phase":"resident-reaped"}))?;
            }
            ensure!(self.load(mover, false)? == observed, "stale load sample");
        }
        Ok(observed)
    }

    pub(super) fn finish(mut self, run: &Run, profile: &HostProfilePlan, id: &str) -> Result<u32> {
        let text=self.vm.challenge(&mut self.cc,profile,"test \"$r\" = \"$(cat /tmp/resident)\" && test ! -e /tmp/w && ping -c 2 -W 5 10.0.2.2 && read t x </proc/uptime && printf 'end-%s %s %s END-%s\\n' $r $$ $t intact","END-intact")?;
        fs::write(run.dir.join("resident/after.console"), &text)?;
        let (shell, t) = witness(&text, &format!("end-resident-{id}"))?;
        ensure!(
            shell == self.shell && t > self.start,
            "resident discontinuity"
        );
        self.vm.quit()?;
        let pid = self.vm.vm.0.id();
        run.event(json!({"phase":"resident-intact","shell":shell,"uptime":t,"reaped":pid}))?;
        Ok(pid)
    }
}
