// SPDX-License-Identifier: BSD-2-Clause
//! One-use starts for cooperating pool coordinators. All voters, clients
//! and job certificates are disposable. No operator endpoints are read.
use super::*;

const JOB: &str = "8fc20638453b146b0dd7a4bbec285eb56c59070cdcba04a22d6f000000000001";
const FIRST: &str = "11111111111111111111111111111111";
const NEXT: &str = "22222222222222222222222222222222";
const LOST: &str = "33333333333333333333333333333333";

fn grant() -> String {
    format!("cm5/{JOB}/grant")
}
fn started(epoch: &str) -> String {
    format!("cm5/{JOB}/start/{epoch}")
}

fn setup(store: &Cluster) -> Result<()> {
    let admin = |args: &[&str]| output(store.ctl("root").args(args));
    for role in ["root", "alpha", "beta", "observer"] {
        admin(&["user", "add", role, "--no-password"])?;
        if role != "root" {
            admin(&["role", "add", role])?;
            admin(&["role", "grant-permission", role, "read", &grant()])?;
            let epochs: &[&str] = match role {
                "alpha" => &[FIRST],
                "beta" => &[FIRST, NEXT, LOST],
                _ => &[],
            };
            for epoch in epochs {
                admin(&[
                    "role",
                    "grant-permission",
                    role,
                    "readwrite",
                    &started(epoch),
                ])?;
            }
        }
        admin(&["user", "grant-role", role, role])?;
    }
    admin(&["auth", "enable"])?;
    Ok(())
}

fn profile(store: &Cluster, role: &str, epoch: &str, voter: usize) -> Result<tempfile::TempDir> {
    let dir = private_dir().tempdir()?;
    for (from, to) in [
        ("member.crt".to_owned(), "member.crt"),
        (format!("{role}.crt"), "client.crt"),
        (format!("{role}.key"), "client.key"),
    ] {
        fs::copy(store.private.path().join(from), dir.path().join(to))?;
    }
    std::os::unix::fs::symlink(
        fs::canonicalize(std::env::var("CM5_TEST_CTL")?)?,
        dir.path().join("etcdctl"),
    )?;
    let addr = store.endpoints[voter]
        .strip_prefix("https://")
        .context("mTLS endpoint")?;
    fs::write(dir.path().join("grant"), format!("{JOB} {epoch} {addr}\n"))?;
    Ok(dir)
}

fn node(role: &str, port: u16) -> Result<Command> {
    let keys = PathBuf::from(std::env::var("CM5_KEYS")?);
    let mut cmd = command("./pool-net");
    cmd.env("VK_DRIVER_FILES", std::env::var("VK_DRIVER_FILES")?)
        .env("LP_NUM_THREADS", "1")
        .env("OMP_DYNAMIC", "FALSE")
        .env("CM5_CRL", keys.join("current.der"))
        .args([
            if port == 0 { "coordinator" } else { "worker" },
            "127.0.0.1",
            &port.to_string(),
        ])
        .arg(keys.join(role))
        .args(["software", "affine.spv"]);
    Ok(cmd)
}

fn contender(
    run: &Run,
    name: &str,
    keys: &Path,
    job: &Path,
    state: &Path,
    resume: bool,
) -> Result<Process> {
    run.launch(
        node("coordinator", 0)?
            .env("CM5_PERMIT_DIR", keys)
            .env("CM5_CHECKPOINT", job)
            .env("CM5_CRL_STATE", state)
            .env("CM5_CHECKPOINT_JOB", if resume { JOB } else { "new" }),
        name,
    )
}

fn log(run: &Run, name: &str) -> Result<String> {
    Ok(fs::read_to_string(run.dir.join(format!("{name}.log")))?)
}
fn rejected(run: &Run, name: &str, mut child: Process) -> Result<()> {
    ensure!(
        child.finish_status(12)?.code() == Some(2),
        "{name}: unexpected exit"
    );
    let text = log(run, name)?;
    ensure!(
        text.contains("checkpoint rejected unconfirmed quorum start")
            && !text.contains("\"port\"")
            && !text.contains("started_epoch"),
        "{name}: {text}"
    );
    Ok(())
}

fn exercise(run: &Run, name: &str, epoch: &str, mut owner: Process) -> Result<()> {
    let start = Instant::now();
    let port = loop {
        let text = log(run, name)?;
        if let Some(port) = text
            .lines()
            .find_map(|l| serde_json::from_str::<Value>(l).ok()?.get("port")?.as_u64())
        {
            ensure!(text.contains(&format!("\"started_epoch\":\"{epoch}\"")));
            break u16::try_from(port)?;
        }
        ensure!(
            start.elapsed() < Duration::from_secs(10) && owner.0.try_wait()?.is_none(),
            "{name}: {text}"
        );
        sleep(Duration::from_millis(10));
    };
    let mut workers = Vec::new();
    for i in 0..6 {
        workers.push(run.launch(
            node(&format!("worker-{i}"), port)?.arg(i.to_string()),
            &format!("{name}-{i}"),
        )?);
    }
    owner.finish(60)?;
    for mut worker in workers {
        worker.finish(10)?;
    }
    let text = log(run, name)?;
    ensure!(
        text.contains(&format!("\"checkpoint_job\":\"{JOB}\""))
            && text.matches("\"verified\":true").count() == 9
    );
    ensure!(text.matches("\"pending\":0").count() == if epoch == FIRST { 0 } else { 9 });
    Ok(())
}

#[test]
#[ignore = "requires make qualification-cm5-quorum"]
fn single_start() -> Result<()> {
    let root = PathBuf::from(std::env::var("CM5_TEST_LAB")?);
    let dir = private_dir().tempdir_in(&root)?.keep();
    println!("evidence {}", dir.display());
    let run = Run {
        root,
        dir,
        start: Instant::now(),
    };
    let mut store = Cluster::bootstrap(
        &run,
        "cm5-permit",
        false,
        &["root", "controller", "alpha", "beta", "observer"],
    )?;
    setup(&store)?;
    let issue = |epoch: &str, mode: &str| -> Result<()> {
        ensure!(
            output(
                store
                    .ctl("root")
                    .args(["put", &grant(), &format!("{mode}-{epoch}")])
            )? == "OK"
        );
        Ok(())
    };
    let read = |epoch: &str| {
        output(
            store
                .ctl("root")
                .args(["get", &started(epoch), "--print-value-only"]),
        )
    };
    let alpha = profile(&store, "alpha", FIRST, 0)?;
    let beta = profile(&store, "beta", FIRST, 1)?;
    let observer = profile(&store, "observer", FIRST, 2)?;
    let next = profile(&store, "beta", NEXT, 1)?;
    let lost = profile(&store, "beta", LOST, 0)?;
    let a = private_dir().tempdir()?;
    let b = private_dir().tempdir()?;
    let sa = private_dir().tempdir()?;
    let sb = private_dir().tempdir()?;
    let fresh = |name: &str, profile: &tempfile::TempDir| {
        contender(&run, name, profile.path(), a.path(), sa.path(), false)
    };
    issue(FIRST, "new")?;
    roles::deny(&run, &store, "alpha", &["put", &grant(), "forged"])?;
    rejected(&run, "observer", fresh("observer", &observer)?)?;
    ensure!(log(&run, "observer")?.contains("permission denied"));
    ensure!(read(FIRST)?.is_empty());
    let left = fresh("left", &alpha)?;
    let right = contender(&run, "right", beta.path(), b.path(), sb.path(), false)?;
    let start = Instant::now();
    let (job, state, winner) = loop {
        if log(&run, "left")?.contains("\"port\"") {
            rejected(&run, "right", right)?;
            exercise(&run, "left", FIRST, left)?;
            break (a, sa, "left");
        }
        if log(&run, "right")?.contains("\"port\"") {
            rejected(&run, "left", left)?;
            exercise(&run, "right", FIRST, right)?;
            break (b, sb, "right");
        }
        ensure!(
            start.elapsed() < Duration::from_secs(12),
            "both contenders failed"
        );
        sleep(Duration::from_millis(10));
    };
    let mut omitted = run.launch(
        node("coordinator", 0)?
            .env_remove("CM5_PERMIT_DIR")
            .env("CM5_CHECKPOINT", job.path())
            .env("CM5_CRL_STATE", state.path())
            .env("CM5_CHECKPOINT_JOB", JOB),
        "omitted",
    )?;
    ensure!(omitted.finish_status(10)?.code() == Some(2));
    let denial = log(&run, "omitted")?;
    ensure!(denial.contains("absent(dir, formats[i])") && !denial.contains("\"port\""));
    let nonce = read(FIRST)?;
    ensure!(nonce.len() == 32);
    let resume = |name: &str, p: &tempfile::TempDir| {
        contender(&run, name, p.path(), job.path(), state.path(), true)
    };
    rejected(&run, "wrong-mode", resume("wrong-mode", &beta)?)?;
    rejected(&run, "future", resume("future", &next)?)?;
    ensure!(read(NEXT)?.is_empty());
    // All original processes have exited and been reaped before regrant.
    issue(NEXT, "resume")?;
    rejected(&run, "stale", resume("stale", &alpha)?)?;
    exercise(&run, "resume", NEXT, resume("resume", &next)?)?;
    rejected(&run, "reuse", resume("reuse", &next)?)?;
    ensure!(read(FIRST)? == nonce && read(NEXT)?.len() == 32 && read(NEXT)? != nonce);
    issue(LOST, "resume")?;
    for i in [1, 2] {
        store.members[i].0.kill()?;
        store.members[i].0.wait()?;
    }
    rejected(&run, "minority", resume("minority", &lost)?)?;
    let failure = log(&run, "minority")?;
    ensure!(
        ["timed out", "deadline exceeded", "no leader"]
            .iter()
            .any(|s| failure.contains(s)),
        "{failure}"
    );
    println!(
        "{}",
        json!({"winner":winner,"verified_maps":9,"restored_maps":9,"minority_denied":true})
    );
    Ok(())
}
