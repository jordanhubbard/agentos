//! One disposable mTLS identity per volume phase. The controller issues
//! the dispatch. Workers can read it, but cannot create or change it.
use super::*;

#[derive(Clone, Copy, PartialEq)]
pub(in super::super::super) enum Access {
    Checkpoint,
    Initial,
    Replacement,
}

impl Access {
    fn name(self, id: &str) -> String {
        let role = if self == Self::Replacement {
            "next"
        } else {
            "first"
        };
        format!("volume-{role}-{id}")
    }
    fn key(self, id: &str) -> String {
        match self {
            Self::Checkpoint => format!("fence/{id}/source-1"),
            Self::Initial => format!("move/{id}/initial"),
            Self::Replacement => format!("move/{id}/replacement"),
        }
    }
    pub(in super::super::super) fn grant(
        self,
        run: &Run,
        store: &Cluster,
    ) -> Result<tempfile::TempDir> {
        let name = self.name(&store.instance);
        let key = self.key(&store.instance);
        deny(run, store, &name, &["get", &key])?;
        output(store.ctl("root").args(["user", "grant-role", &name, &name]))?;
        run.event(json!({"volume_grant":name,"read":key}))?;
        client_files(store, &name)
    }
    pub(in super::super::super) fn revoke(self, run: &Run, store: &Cluster) -> Result<()> {
        let name = self.name(&store.instance);
        output(
            store
                .ctl("root")
                .args(["user", "revoke-role", &name, &name]),
        )?;
        self.denied(run, store)?;
        run.event(json!({"volume_revoked":name}))
    }
    pub(in super::super::super) fn denied(self, run: &Run, store: &Cluster) -> Result<()> {
        deny(
            run,
            store,
            &self.name(&store.instance),
            &["get", &self.key(&store.instance)],
        )
    }
    pub(in super::super::super) fn verify(
        self,
        run: &Run,
        store: &Cluster,
        pin: &str,
    ) -> Result<()> {
        // The shared supervisor loader uses fixed names. Report the
        // actual certificate identity in every worker probe.
        let id = &store.instance;
        let principal = self.name(id);
        let dir = store.private.path();
        for ext in ["crt", "key"] {
            fs::rename(
                dir.join(format!("controller.{ext}")),
                dir.join(format!("{principal}.{ext}")),
            )?;
        }
        let cert = notifications::cert(dir, &principal)?;
        let mut names = cert
            .subject_name()
            .entries_by_nid(openssl::nid::Nid::COMMONNAME);
        ensure!(
            names
                .next()
                .is_some_and(|e| e.data().as_slice() == principal.as_bytes())
                && names.next().is_none(),
            "worker certificate mismatch"
        );
        let key = self.key(id);
        ensure!(
            get(store, &principal, &key)? == pin,
            "volume authorization digest mismatch"
        );
        run.event(json!({"volume_principal":self.name(id),"read":key,"pin":pin}))?;
        for suffix in ["initial", "replacement", "prefix", "reaped", "ack", "done"] {
            let k = format!("move/{id}/{suffix}");
            deny(run, store, &principal, &["put", &k, "forged"])?;
            if k != key {
                deny(run, store, &principal, &["get", &k])?;
            }
        }
        for k in [
            format!("audit/{id}/released"),
            format!("fence/{id}/source-1"),
            "move/other/initial".into(),
            "owner".into(),
        ] {
            deny(run, store, &principal, &["put", &k, "forged"])?;
        }
        for k in ["owner", "move/other/initial"] {
            deny(run, store, &principal, &["get", k])?;
        }
        deny(run, store, &principal, &["del", "owner"])?;
        ensure!(get(store, &principal, &key)? == pin, "worker grant changed");
        run.event(json!({"volume_denials_verified":self.name(id)}))
    }
}

pub(in super::super::super) fn start(run: &Run, id: &str, first: Access) -> Result<Cluster> {
    let workers = [first, Access::Replacement];
    let names = workers.map(|w| w.name(id));
    let users = ["root", "controller", &names[0], &names[1]];
    let mut store = Cluster::bootstrap(run, id, false, &users)?;
    store.admission(run)?;
    let root = |args: &[&str]| output(store.ctl("root").args(args));
    for name in users {
        root(&["user", "add", name, "--no-password"])?;
    }
    root(&["user", "grant-role", "root", "root"])?;
    for (name, access) in names.iter().zip(workers) {
        root(&["role", "add", name])?;
        root(&["role", "grant-permission", name, "read", &access.key(id)])?;
    }
    root(&["role", "add", "custodian"])?;
    for prefix in ["audit", "fence", "move"] {
        root(&[
            "role",
            "grant-permission",
            "custodian",
            "--prefix",
            "readwrite",
            &format!("{prefix}/{id}/"),
        ])?;
    }
    for key in ["owner", &format!("cooldown/{id}")] {
        root(&["role", "grant-permission", "custodian", "readwrite", key])?;
    }
    root(&["user", "grant-role", "controller", "custodian"])?;
    root(&["auth", "enable"])?;
    deny(
        run,
        &store,
        "controller",
        &["put", "move/other/initial", "forged"],
    )?;
    Ok(store)
}
