//! Each step goes through a new launcher, guardian and controller. The
//! series owns only the lab copy and consumes external guardian receipts.
use super::*;
use std::os::unix::fs::DirBuilderExt;

struct Lab<'a> {
    run: &'a Run,
    root: PathBuf,
}

fn pin_field<'a>(object: &'a Value, key: &str) -> Result<&'a str> {
    let digest = object[key]
        .as_str()
        .with_context(|| format!("missing {key}"))?;
    ensure!(
        digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit()),
        "invalid {key}"
    );
    Ok(digest)
}

fn matches_voters(cleanup: &Value, proof: &Value) -> Result<bool> {
    let mut ids: Vec<u32> = serde_json::from_value(cleanup["reaped"].clone())?;
    ids.sort();
    Ok(ids.len() == 3
        && ids[0] > 1
        && ids[0] < ids[1]
        && ids[1] < ids[2]
        && proof["reaped_voters"] == json!(ids))
}

enum Outcome<'a> {
    Success,
    Stop,
    Deny(&'a str),
}

impl Lab<'_> {
    fn step(
        &self,
        label: &str,
        mode: &str,
        volume: &str,
        options: &[(&str, &str)],
        expected: Outcome,
    ) -> Result<Value> {
        let direct = matches!(mode, "source" | "target");
        let suite = if direct {
            "checkpoint-volume"
        } else {
            "checkpoint-volume-move"
        };
        let mut cmd = Command::new(std::env::current_exe()?);
        cmd.args(["qualify", suite])
            .env(
                "AOS_VOLUME_ROOT",
                self.root
                    .join(if mode == "target" { "target" } else { "source" }),
            )
            .env("AOS_VOLUME_PIN", volume);
        if !direct {
            cmd.env("AOS_VOLUME_DEST", self.root.join("target"))
                .env("AOS_VOTER_MODE", mode);
        }
        cmd.envs(options.iter().copied());
        let mut process = self.run.launch(&mut cmd, label)?;
        let result = process.finish(360);
        let status = process.0.try_wait()?.context("series step deadline")?;
        let success = matches!(expected, Outcome::Success);
        ensure!(
            result.is_ok() == success && status.code() == Some(if success { 0 } else { 1 }),
            "{label}: unexpected exit {status}"
        );
        let log = fs::read_to_string(self.run.dir.join(format!("{label}.log")))?;
        let path = Path::new(
            log.lines()
                .find_map(|s| s.strip_prefix("Qualification evidence: "))
                .context("no child evidence")?,
        )
        .canonicalize()?;
        let id = path
            .file_name()
            .and_then(|s| s.to_str())
            .context("invalid child path")?;
        ensure!(
            path.parent() == self.run.dir.canonicalize()?.parent()
                && id.starts_with(&format!("{suite}-")),
            "foreign child evidence"
        );
        let report: Value = serde_json::from_reader(File::open(path.join("result.json"))?)?;
        let cleanup = &report["cleanup"];
        ensure!(
            report["passed"] == success
                && report["suite"] == suite
                && cleanup["owner_lost"] == false
                && cleanup["guardian_lost"].is_null()
                && cleanup["children_remaining"] == 0
                && cleanup["scratch_removed"] == true,
            "{label}: invalid guardian result"
        );
        if !matches!(expected, Outcome::Stop) {
            ensure!(
                cleanup["reaped"] == json!([]) && report["witness"].is_null(),
                "{label}: unexpected orphans or witness"
            );
        }
        match expected {
            Outcome::Stop => {
                let w = &report["witness"];
                let guardian: Value =
                    serde_json::from_reader(File::open(path.join("guardian.json"))?)?;
                ensure!(
                    matches_voters(cleanup, w)?
                        && guardian["worker"].is_u64()
                        && guardian["worker"] == w["worker"]
                        && w["phase"] == "opened"
                        && w["head"] == volume
                        && cleanup["worker_status"] == "signal: 9 (SIGKILL)"
                        && report["error"] == "scenario terminated without receipt"
                        && !path.join("replacement-volume").try_exists()?,
                    "unwitnessed loss"
                );
            }
            Outcome::Deny(reason) => {
                ensure!(
                    report["error"] == reason
                        && !path.join("restart-0.log").try_exists()?
                        && !path.join("replacement-volume").try_exists()?
                        && !path.join("source.log").try_exists()?,
                    "{label}: wrong refusal {}",
                    report["error"]
                );
            }
            Outcome::Success => ensure!(report["evidence"].is_object(), "missing evidence"),
        }
        self.run.event(json!({"validated":label,"child":id,"elapsed_ms":report["elapsed_ms"],"denial":report["error"],"result_sha256":sha256_file(&path.join("result.json"))?}))?;
        Ok(report)
    }

    fn exercise(&self, input: &str) -> Result<Value> {
        use Outcome::*;
        let park = self.step(
            "park",
            "park",
            input,
            &[("AOS_MOVE_RESUME", "durable")],
            Success,
        )?;
        let p = &park["evidence"]["parked"];
        let id = p["instance"].as_str().context("no instance")?;
        ensure!(
            p["generation"] == 4
                && p["voters_running"] == 0
                && park["evidence"]["released"] == false
                && park["evidence"]["running_writers"] == 0,
            "park not stopped"
        );
        let vp = pin_field(p, "voter_pin")?;
        let dp = pin_field(p, "volume_pin")?;
        let voter = ("AOS_VOTER_PIN", vp);
        let stopped = self.step(
            "stop",
            "open",
            dp,
            &[voter, ("AOS_MOVE_LOSS", "witness")],
            Stop,
        )?;
        let w = &stopped["witness"];
        ensure!(w["park"] == vp, "wrong park witness");
        let opts = [voter, ("AOS_WITNESS_PIN", pin_field(w, "pin")?)];
        self.step(
            "missing",
            "recover",
            dp,
            &[voter],
            Deny("recover requires a separate witness pin"),
        )?;
        self.step(
            "stale",
            "recover",
            dp,
            &[voter, ("AOS_WITNESS_PIN", vp)],
            Deny("untrusted guardian witness"),
        )?;
        let disk = self.root.join("target/gen-4/disk.raw");
        let saved = self.root.join("saved");
        fs::rename(&disk, &saved)?;
        fs::copy(self.root.join("target/gen-3/disk.raw"), &disk)?;
        let check = self.step(
            "disk",
            "recover",
            dp,
            &opts,
            Deny("invalid volume component disk.raw"),
        );
        fs::rename(&saved, disk)?;
        check?;
        let db = self.root.join("voters/data/n2/member/snap/db");
        fs::rename(&db, &saved)?;
        let check = self.step(
            "database",
            "recover",
            dp,
            &opts,
            Deny("incomplete voter data"),
        );
        fs::rename(saved, db)?;
        check?;
        ensure!(
            !self.root.join("voters/recovered").try_exists()?,
            "denial consumed claim"
        );
        let recovered = self.step("recover", "recover", dp, &opts, Success)?;
        let result = &recovered["evidence"];
        let dest = &result["destination"];
        let manifest = &dest["volume"];
        ensure!(
            result["released"] == true
                && result["running_writers"] == 0
                && result["voters_running"] == 0
                && result["parked_head"] == dp
                && manifest["instance"] == id
                && manifest["generation"] == 5
                && manifest["parent"] == dp
                && dest["read_generation"] == 4,
            "wrong successor"
        );
        self.step(
            "replay",
            "recover",
            dp,
            &opts,
            Deny("voter receipt consumed"),
        )?;
        let latest = pin_field(manifest, "manifest_sha256")?;
        let audit = self.step(
            "audit",
            "audit",
            latest,
            &[("AOS_VOTER_PIN", pin_field(result, "release_pin")?)],
            Success,
        )?;
        let proof = &audit["evidence"];
        ensure!(
            proof["board_started"] == false
                && proof["released"] == true
                && proof["manifest"] == latest
                && proof["instance"] == id
                && proof["generation"] == 5,
            "wrong audit"
        );
        self.step(
            "retired",
            "source",
            input,
            &[],
            Deny("volume source is retired"),
        )?;
        let reboot = self.step("reboot", "target", latest, &[], Success)?;
        let next = &reboot["evidence"];
        ensure!(
            next["volume"]["instance"] == id
                && next["volume"]["parent"] == latest
                && next["volume"]["generation"] == 6
                && next["read_generation"] == 5
                && next["running_writers"] == 0,
            "wrong reboot"
        );
        Ok(
            json!({"instance":id,"input":input,"generation":6,"audited":latest,"cold":true,"released":true,"rebooted":true}),
        )
    }
}

pub(in super::super::super::super::super) fn test(run: &Run) -> Result<Value> {
    for key in [
        "AOS_MOVE_RESUME",
        "AOS_VOTER_MODE",
        "AOS_VOTER_PIN",
        "AOS_WITNESS_PIN",
        "AOS_VOLUME_DEST",
        "AOS_MOVE_LOSS",
        "AOS_UNUSED_FAULT",
        "AOS_RELAY_FAULT",
        "AOS_VOLUME_FAULT",
        "AOS_JOURNAL_FAULT",
    ] {
        ensure!(
            std::env::var_os(key).is_none(),
            "unset {key} for witness series"
        );
    }
    let input = Store::open()?;
    let pin = std::env::var("AOS_VOLUME_PIN")?;
    ensure!(input.latest()? == 2, "requires generation two");
    verify_chain(&input, 2, &pin)?;
    let work = private_dir().prefix("aos-series-").tempdir()?.keep();
    let lab = Lab {
        run,
        root: work.canonicalize()?,
    };
    run.event(json!({"private_series":lab.root}))?;
    for name in ["source", "voters"] {
        fs::DirBuilder::new()
            .mode(0o700)
            .create(lab.root.join(name))?;
    }
    {
        let source = Store::lock(&lab.root.join("source"))?;
        let keys = private_dir().tempdir()?;
        for role in ["sender", "sink"] {
            quorum::credentials(run, keys.path(), role)?;
        }
        transfer(keys.path(), &input, &source, 2, &pin, false)?;
    }
    let result = lab.exercise(&pin)?;
    ensure!(input.latest()? == 2, "input advanced");
    verify_chain(&input, 2, &pin)?;
    fs::remove_dir_all(work)?;
    run.event(json!({"input_verified":pin,"private_series_removed":true}))?;
    Ok(result)
}

#[test]
fn voter_cleanup_is_an_exact_set() -> Result<()> {
    let proof = json!({"reaped_voters":[7,8,10]});
    assert!(matches_voters(&json!({"reaped":[10,7,8]}), &proof)?);
    for bad in [
        json!([7, 8]),
        json!([7, 7, 8, 10]),
        json!([7, 8, 9]),
        json!([7, 8, 10, 11]),
    ] {
        assert!(!matches_voters(&json!({"reaped":bad}), &proof)?);
    }
    assert!(matches_voters(&json!({"reaped":[1,null,3]}), &proof).is_err());
    Ok(())
}
