//! One exec per temporary recovery RPC. Only the observer holds the
//! credential directory for the store and the authority to grant a role.
use super::*;
use std::os::unix::fs::MetadataExt;
use std::os::unix::process::CommandExt;

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Config {
    endpoint: String,
    other_endpoint: String,
    secret: PathBuf,
    keys: PathBuf,
    role: String,
}

pub(super) struct Client {
    config: Config,
    _keys: tempfile::TempDir,
}

fn allowed(args: &[String]) -> bool {
    let key = |s: &str| {
        s.starts_with("nodes/")
            && s.len() <= 160
            && s.bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"-/".contains(&c))
    };
    match args {
        [op] => op == "txn",
        [op, k] => op == "get" && key(k),
        [op, k, v] => op == "put" && key(k) && v == "escape",
        _ => false,
    }
}

fn endpoint(url: &str) -> Result<std::net::SocketAddr> {
    let addr: std::net::SocketAddr = url
        .strip_prefix("https://")
        .context("missing API scheme")?
        .parse()?;
    ensure!(
        addr.is_ipv4() && transport::is_api(addr.ip()) && addr.port() > 0,
        "invalid voter address"
    );
    Ok(addr)
}

fn check_files(config: &Config) -> Result<()> {
    let mut names = Vec::new();
    for file in fs::read_dir(&config.keys)? {
        let file = file?;
        let meta = file.path().symlink_metadata()?;
        ensure!(meta.is_file() && meta.nlink() == 1, "aliased recovery file");
        names.push(
            file.file_name()
                .into_string()
                .map_err(|_| anyhow::anyhow!("invalid key name"))?,
        );
    }
    names.sort();
    ensure!(
        names == ["controller.crt", "controller.key", "member.crt"],
        "foreign recovery file"
    );
    // The observer copies the single role into the standard client paths.
    for (source, target) in [
        (format!("{}.crt", config.role), "controller.crt"),
        (format!("{}.key", config.role), "controller.key"),
        ("member.crt".into(), "member.crt"),
    ] {
        ensure!(
            fs::read(config.keys.join(target))? == fs::read(config.secret.join(source))?,
            "wrong recovery identity"
        );
    }
    Ok(())
}

fn descriptors() -> Result<()> {
    // Drop read_dir's own descriptor before testing the enumerated set.
    let mut fds = Vec::new();
    for file in fs::read_dir("/proc/self/fd")? {
        fds.push(file?.file_name().to_string_lossy().parse::<i32>()?);
    }
    for fd in fds.into_iter().filter(|fd| *fd > 2) {
        // SAFETY: F_GETFD only checks the current process descriptor table.
        let flags = unsafe { libc::fcntl(fd, libc::F_GETFD) };
        ensure!(
            flags < 0 && std::io::Error::last_os_error().raw_os_error() == Some(libc::EBADF),
            "unexpected recovery descriptor"
        );
    }
    Ok(())
}

const READY: &str = "recovery-client-confined";

pub fn serve(config: String, args: Vec<String>) -> Result<()> {
    let config: Config = serde_json::from_str(&config)?;
    ensure!(
        matches!(config.role.as_str(), "job-retire" | "job-publish") && allowed(&args),
        "invalid recovery RPC"
    );
    let addr = endpoint(&config.endpoint)?;
    let other = endpoint(&config.other_endpoint)?;
    ensure!(other.port() != addr.port(), "shared API port");
    descriptors()?;
    supervisor::gateway_jail(&config.secret, &config.keys, addr.port())?;
    network::install()?;
    for key in [
        "pc99",
        "armvirt",
        "job-retire",
        "job-publish",
        "api-0",
        "api-1",
        "api-2",
        "peer-0",
        "peer-1",
        "peer-2",
    ] {
        ensure!(
            File::open(config.secret.join(format!("{key}.key")))
                .is_err_and(|e| e.kind() == std::io::ErrorKind::PermissionDenied),
            "exposed recovery key"
        );
    }
    ensure!(
        File::options()
            .write(true)
            .open(config.keys.join("controller.key"))
            .is_err_and(|e| e.kind() == std::io::ErrorKind::PermissionDenied),
        "writable recovery key"
    );
    ensure!(
        std::net::TcpStream::connect_timeout(&other, Duration::from_secs(2))
            .is_err_and(|e| e.raw_os_error() == Some(libc::EACCES)),
        "other API reachable"
    );
    eprintln!("{READY} {}", config.role);
    Err(client(&config.endpoint, &config.keys, "controller")
        .args(args)
        .exec())
    .context("exec confined etcdctl")
}

impl Client {
    pub(super) fn new(store: &Cluster, role: &str) -> Result<Self> {
        let keys = roles::client_files(store, role)?;
        let config = Config {
            endpoint: store.endpoints[store.index].clone(),
            other_endpoint: store.endpoints[(store.index + 1) % 3].clone(),
            secret: store.private.path().to_owned(),
            keys: keys.path().to_owned(),
            role: role.into(),
        };
        check_files(&config)?;
        Ok(Self {
            config,
            _keys: keys,
        })
    }

    fn command(&self) -> Result<Command> {
        let mut cmd = command(std::env::current_exe()?.to_str().context("xtask path")?);
        cmd.arg("qualification-recovery-client")
            .arg(serde_json::to_string(&self.config)?);
        Ok(cmd)
    }

    fn confirm(&self, run: &Run, stderr: &str, op: &str) -> Result<()> {
        let marker = format!("{READY} {}", self.config.role);
        ensure!(
            stderr.lines().next() == Some(marker.as_str()),
            "missing recovery confinement evidence: {stderr}"
        );
        run.event(json!({"confined_role":self.config.role,"rpc":op,"key_denials":16,"other_voter_denied":true,"write_denied":true}))
    }

    pub(super) fn deny(&self, run: &Run, args: &[&str]) -> Result<()> {
        let result = self.command()?.args(args).output()?;
        let err = String::from_utf8(result.stderr)?;
        self.confirm(run, &err, args[0])?;
        ensure!(
            !result.status.success()
                && result.stdout.is_empty()
                && err.lines().last() == Some("Error: etcdserver: permission denied"),
            "unexpected recovery probe outcome: {err}"
        );
        run.event(json!({"denied":args,"principal":self.config.role}))
    }

    pub(super) fn transaction(
        &self,
        run: &Run,
        store: &mut Cluster,
        id: &str,
        name: &str,
        expected: bool,
        body: (&str, &str),
    ) -> Result<()> {
        store.transition_as(
            run,
            (&self.config.role, self.command()?),
            Some(id),
            Some(name),
            expected,
            body,
        )?;
        let err = fs::read_to_string(run.dir.join(format!("txn-{}.stderr", store.seq)))?;
        self.confirm(run, &err, "txn")
    }
}

#[test]
fn recovery_client_rejects_cli_overrides() {
    for (args, want) in [
        (vec!["txn"], true),
        (vec!["get", "nodes/armvirt/slot"], true),
        (vec!["put", "nodes/consumed/a", "escape"], true),
        (vec!["txn", "--cert=other"], false),
        (vec!["get", "--prefix"], false),
        (vec!["get", "nodes/a\n"], false),
        (vec!["put", "nodes/a", "grant"], false),
        (vec!["user", "list"], false),
    ] {
        assert_eq!(
            allowed(&args.into_iter().map(String::from).collect::<Vec<_>>()),
            want
        );
    }
}
