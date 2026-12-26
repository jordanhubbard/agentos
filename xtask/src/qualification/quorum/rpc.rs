//! Metrics from a private voter using the lab's authenticated client.
use super::*;
pub(super) fn counts(metrics: &str, method: &str) -> Result<(u64, u64)> {
    service_counts(metrics, "KV", method)
}
pub(super) fn service_counts(metrics: &str, service: &str, method: &str) -> Result<(u64, u64)> {
    let label = format!("grpc_method=\"{method}\"");
    let api = format!("grpc_service=\"etcdserverpb.{service}\"");
    let mut started = None;
    let mut handled = 0u64;
    for line in metrics.lines() {
        if !line.contains(&label) || !line.contains(&api) {
            continue;
        }
        let (name, value) = line.rsplit_once(' ').context("counter format")?;
        if name.starts_with("grpc_server_started_total{") {
            ensure!(
                started.replace(value.parse()?).is_none(),
                "duplicate started counter"
            );
        } else if name.starts_with("grpc_server_handled_total{") {
            handled = handled
                .checked_add(value.parse()?)
                .context("counter overflow")?;
        }
    }
    Ok((
        started.with_context(|| format!("missing {service}.{method} counters"))?,
        handled,
    ))
}
pub(super) fn metrics(store: &Cluster, index: usize) -> Result<String> {
    let dir = store.private.path();
    output(
        command("/usr/bin/curl")
            .args([
                "-q",
                "--silent",
                "--show-error",
                "--fail",
                "--noproxy",
                "*",
                "--max-time",
                "1",
                "--cacert",
            ])
            .arg(dir.join("member.crt"))
            .arg("--cert")
            .arg(dir.join("root.crt"))
            .arg("--key")
            .arg(dir.join("root.key"))
            .arg(format!("{}/metrics", store.endpoints[index])),
    )
}
