// SPDX-License-Identifier: BSD-2-Clause
//! The independently protected ledger is trusted. Neither the volume
//! contents nor a digest found in the event stream authorizes admission.
use super::*;
use std::os::unix::fs::DirBuilderExt;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Decision {
    format: String,
    instance: String,
    root: (u64, u64),
    marker: (u64, u64),
    start: u64,
    stop: u64,
    manifest_sha256: String,
}

const FORMAT: &str = "agentos-cold-stop-v1";
const RECORD: &str = "stop.json";

fn identity(file: &File) -> Result<(u64, u64)> {
    let m = file.metadata()?;
    Ok((m.dev(), m.ino()))
}

fn ledger(store: &Store, path: &Path) -> Result<Store> {
    let ledger = Store::exclusive(path)?;
    let a = store.path().canonicalize()?;
    let b = ledger.path().canonicalize()?;
    ensure!(
        !a.starts_with(&b) && !b.starts_with(&a),
        "independent ledger directory required"
    );
    Ok(ledger)
}

// A directory marker cannot be consumed as the regular file used for
// interrupted inter-store moves. Both locks span stop and revocation.
pub(in crate::cmd_test::qualification) struct ColdVolume {
    store: Store,
    ledger: Option<Store>,
}

impl ColdVolume {
    pub(in crate::cmd_test::qualification) fn reserve() -> Result<Self> {
        let store = Store::open()?;
        ensure!(store.latest()? == 0, "volume already initialized");
        let ledger = std::env::var_os("AOS_COLD_LEDGER")
            .map(|p| ledger(&store, Path::new(&p)))
            .transpose()?;
        if let Some(l) = &ledger {
            ensure!(
                fs::read_dir(l.path())?.next().is_none(),
                "cold ledger already used"
            );
        }
        fs::DirBuilder::new()
            .mode(0o700)
            .create(store.path().join(".incoming"))?;
        store.0.sync_all()?;
        Ok(Self { store, ledger })
    }

    pub(in crate::cmd_test::qualification) fn file(&self) -> &File {
        &self.store.0
    }

    // Called only after checking both the exact stop value and the denied
    // credential. A partially written temporary file has no authority.
    pub(in crate::cmd_test::qualification) fn record_stop(
        &self,
        id: &str,
        start: u64,
        stop: u64,
        pin: &str,
    ) -> Result<()> {
        let Some(dest) = &self.ledger else {
            return Ok(());
        };
        let decision = Decision {
            format: FORMAT.into(),
            instance: id.into(),
            root: identity(self.file())?,
            marker: identity(&directory(&self.store.path().join(".incoming"))?)?,
            start,
            stop,
            manifest_sha256: pin.into(),
        };
        let mut tmp = tempfile::NamedTempFile::new_in(dest.path())?;
        serde_json::to_writer(tmp.as_file_mut(), &decision)?;
        tmp.as_file().sync_all()?;
        tmp.persist_noclobber(dest.path().join(RECORD))?;
        dest.0.sync_all()?;
        Ok(())
    }

    pub(in crate::cmd_test::qualification) fn admit(self, pin: &str) -> Result<()> {
        let tmp = private_dir().tempdir()?;
        let m = self.store.stage(pin, tmp.path())?;
        ensure!(m.generation == 1, "unexpected cold generation");
        fs::remove_dir(self.store.path().join(".incoming"))?;
        self.file().sync_all()?;
        Ok(())
    }
}

pub(super) fn reconcile(run: &Run, path: &Path, interrupt: bool) -> Result<Value> {
    let root = std::env::var_os("AOS_VOLUME_ROOT").context("set AOS_VOLUME_ROOT")?;
    let store = Store::exclusive(Path::new(&root))?;
    let authority = ledger(&store, path)?;
    let file = import::input_file(&authority.0, RECORD, 4096)
        .context("missing or unsafe cold decision")?;
    let decision: Decision =
        serde_json::from_reader(file.take(4097)).context("invalid cold decision")?;
    ensure!(
        decision.format == FORMAT
            && decision.start > 0
            && decision.stop > decision.start
            && decision.root == identity(&store.0)?,
        "cold decision does not match volume"
    );
    ensure!(store.latest()? == 1, "cold generation already advanced");
    let marker = store.path().join(".incoming");
    let pending = match fs::symlink_metadata(&marker) {
        Ok(_) => {
            ensure!(
                identity(&directory(&marker)?)? == decision.marker,
                "cold marker changed"
            );
            true
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
        Err(e) => return Err(e.into()),
    };
    ensure!(!interrupt || pending, "cold admission already completed");
    let tmp = private_dir().tempdir()?;
    let m = store.stage(&decision.manifest_sha256, tmp.path())?;
    ensure!(m.instance == decision.instance, "cold instance changed");
    if pending {
        fs::remove_dir(marker)?;
    }
    store.0.sync_all()?;
    if interrupt {
        run.event(json!({"cold_admission_interrupted":decision.stop}))?;
        unsafe {
            libc::raise(libc::SIGKILL);
        }
        bail!("cold admission kill failed");
    }
    let result = json!({"cold_reconciled":true,"opened_pending":pending,"guest_launched":false,
        "cold_revision":decision.start,"stop_revision":decision.stop,
        "volume":{"generation":m.generation,"manifest_sha256":decision.manifest_sha256,
            "instance":m.instance,"disk_sha256":m.disk_sha256,"records":m.records,"parent":m.parent}});
    run.event(result.clone())?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn separate_authority_and_exclusive_locks() -> Result<()> {
        let outer = private_dir().tempdir()?;
        let inner = private_dir().tempdir_in(outer.path())?;
        let other = private_dir().tempdir()?;
        let store = Store::exclusive(outer.path())?;
        ensure!(
            ledger(&store, inner.path()).is_err(),
            "accepted nested ledger"
        );
        let held = ledger(&store, other.path())?;
        ensure!(
            Store::exclusive(other.path()).is_err(),
            "duplicated authority lock"
        );
        ensure!(
            identity(&held.0)? != identity(&store.0)?,
            "shared store identity"
        );
        Ok(())
    }

    #[test]
    fn cold_decision_refuses_unknown_and_duplicate_fields() {
        let bytes = r#"{"format":"agentos-cold-stop-v1","instance":"1234567890abcdef","root":[2,4],"marker":[2,5],"start":9,"stop":10,"manifest_sha256":"hash"}"#;
        assert!(serde_json::from_str::<Decision>(bytes).is_ok());
        for key in ["stop", "dispatch"] {
            let invalid = format!(r#"{{"{key}":11,{}"#, &bytes[1..]);
            assert!(serde_json::from_str::<Decision>(&invalid).is_err());
        }
    }
}
