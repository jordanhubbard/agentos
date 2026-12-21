//! Only the recovery observer holds bootstrap credentials. Rotate before
//! listening, then delegate each destructive transaction separately.
use super::*;

const RETIRE: &str = "job-retire";
const PUBLISH: &str = "job-publish";

fn prior_clients() -> Vec<&'static str> {
    let mut names = vec!["root", "controller", PC, ARM];
    names.extend(CLIENTS);
    names
}

pub(super) fn rotate(run: &Run, path: &Path) -> Result<()> {
    let dir = run.dir.join("renewal");
    fs::create_dir(&dir)?;
    let renewal = Run {
        root: run.root.clone(),
        dir,
        start: run.start,
    };
    transport::rotate(&renewal, path)?;
    let old = path.join("retired");
    fs::rename(path.join("clients.pem"), old.join("clients.pem"))?;
    let mut clients = prior_clients();
    for name in &clients {
        for ext in ["crt", "key"] {
            let file = format!("{name}.{ext}");
            fs::rename(path.join(&file), old.join(&file))?;
        }
    }
    clients.extend([RETIRE, PUBLISH]);
    credentials(&renewal, path, "controller")?;
    roles::trust_bundle(&renewal, path, &clients)?;

    // Require the precise trust sets and distinct public keys across
    // the two generations, including the new recovery-only credentials.
    let mut seen = BTreeSet::new();
    for (base, names) in [(old.as_path(), prior_clients()), (path, clients)] {
        for (bundle, roles) in [
            (
                "clients.pem",
                names.into_iter().map(String::from).collect::<Vec<_>>(),
            ),
            ("member.crt", (0..3).map(|i| format!("api-{i}")).collect()),
            ("peers.pem", (0..3).map(|i| format!("peer-{i}")).collect()),
        ] {
            let mut expected = Vec::new();
            for role in roles {
                let pem = fs::read(base.join(format!("{role}.crt")))?;
                let cert = openssl::x509::X509::from_pem(&pem)?;
                ensure!(
                    seen.insert(cert.public_key()?.public_key_to_der()?),
                    "reused credential for {role}"
                );
                expected.extend(pem);
            }
            ensure!(
                fs::read(base.join(bundle))? == expected,
                "unexpected trust bundle {bundle}"
            );
        }
    }
    run.event(json!({"renewed_clients":10,"renewed_listeners":6,"distinct_keys":seen.len()}))
}

pub(super) fn verify(run: &Run, store: &Cluster) -> Result<()> {
    use std::net::TcpStream;
    transport::observe(run, store, transport::Phase::Rotated)?;
    for (i, url) in store.endpoints.iter().enumerate() {
        let addr = url
            .strip_prefix("https://")
            .context("missing API")?
            .parse()?;
        for name in prior_clients() {
            let deadline = Duration::from_secs(4);
            let socket = TcpStream::connect_timeout(&addr, deadline)?;
            socket.set_read_timeout(Some(deadline))?;
            socket.set_write_timeout(Some(deadline))?;
            let source = socket.local_addr()?.to_string();
            transport::deny_client(
                &run.dir.join(format!("restart-{i}.log")),
                store.private.path(),
                transport::Listener::Api,
                &format!("retired/{name}"),
                socket,
            )?;
            run.event(json!({"retired_client_denied":name,"voter":i,"source":source}))?;
        }
    }
    fs::remove_dir_all(store.private.path().join("retired"))?;
    Ok(())
}

#[derive(Clone, Copy)]
pub(super) enum Step {
    Retire,
    Publish,
}
impl Step {
    fn name(self) -> &'static str {
        match self {
            Self::Retire => RETIRE,
            Self::Publish => PUBLISH,
        }
    }
    fn grants(self, id: &str) -> Vec<(String, &'static str)> {
        let (retire, publish) = match self {
            Self::Retire => ("readwrite", "read"),
            Self::Publish => ("read", "readwrite"),
        };
        vec![
            ("owner".into(), "read"),
            ("nodes/pc99/state".into(), retire),
            ("nodes/armvirt/state".into(), retire),
            (PERMIT.into(), retire),
            ("nodes/armvirt/model".into(), "read"),
            (SLOT.into(), publish),
            (format!("nodes/issued/{id}"), "read"),
            (format!("nodes/consumed/{id}"), "read"),
            (format!("nodes/cancelled/{id}"), "read"),
            (format!("nodes/quarantine/{id}"), "readwrite"),
            (format!("nodes/released/{id}"), publish),
            (format!("nodes/disk/{id}"), publish),
        ]
    }

    pub(super) fn apply(
        self,
        run: &Run,
        store: &mut Cluster,
        id: &str,
        compare: &str,
        op: &str,
        expected: bool,
    ) -> Result<()> {
        let role = self.name();
        let admin = |args: &[&str]| output(store.ctl("root").args(args));
        admin(&["user", "add", role, "--no-password"])?;
        admin(&["role", "add", role])?;
        let grants = self.grants(id);
        for (key, access) in &grants {
            admin(&["role", "grant-permission", role, access, key])?;
        }
        admin(&["user", "grant-role", role, role])?;
        let action = (|| -> Result<()> {
            run.event(json!({"recovery_grant":role,"job":id,"keys":grants}))?;
            let forbidden = match self {
                Self::Retire => SLOT,
                Self::Publish => PERMIT,
            };
            roles::deny(run, store, role, &["put", forbidden, "escape"])?;
            roles::deny(
                run,
                store,
                role,
                &["put", &format!("nodes/consumed/{id}"), "escape"],
            )?;
            roles::deny(
                run,
                store,
                role,
                &["get", &format!("nodes/quarantine/{id}0")],
            )?;
            let (first, again) = match self {
                Self::Retire => ("quarantine", "repeat-retirement"),
                Self::Publish => ("publish-recovered", "publish-recovered"),
            };
            store.transition_as(run, role, Some(id), Some(first), expected, (compare, op))?;
            if expected {
                store.transition_as(run, role, Some(id), Some(again), false, (compare, op))?;
            }
            Ok(())
        })();
        output(store.ctl("root").args(["user", "revoke-role", role, role]))?;
        roles::deny(run, store, role, &["get", SLOT])?;
        roles::deny(
            run,
            store,
            role,
            &["put", &format!("nodes/quarantine/{id}"), "escape"],
        )?;
        run.event(json!({"recovery_revoked":role,"job":id}))?;
        action
    }
}

#[test]
fn phase_writes_are_exact() {
    for (step, mut expected) in [
        (
            Step::Retire,
            vec![
                "nodes/pc99/state",
                "nodes/armvirt/state",
                PERMIT,
                "nodes/quarantine/id",
            ],
        ),
        (
            Step::Publish,
            vec![
                SLOT,
                "nodes/quarantine/id",
                "nodes/released/id",
                "nodes/disk/id",
            ],
        ),
    ] {
        let mut keys: Vec<_> = step
            .grants("id")
            .into_iter()
            .filter(|(_, access)| *access != "read")
            .map(|(key, _)| key)
            .collect();
        keys.sort();
        expected.sort();
        assert_eq!(keys, expected);
    }
}
