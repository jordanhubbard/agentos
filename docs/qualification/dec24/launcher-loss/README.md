# Death of the resource launcher before promotion

[Issue 495](https://github.com/jordanhubbard/agentos/issues/495) ·
[Criteria](../../acceptance.md#launcher-death-before-resource-promotion-495) ·
[Harness](../../../../xtask/src/qualification/quorum/remote/resources/loss.rs) ·
[Trust](../../../TCB.md#resource-launcher-death-lab)

## What the failure tests

The [stopped-launcher trial](../resource-fence/README.md) left the
original process available to resume. This trial injects SIGKILL into
the process that spawned the VMs, etcd voters and pending SSH clients.
The outer test process has no open QMP connection and executes no
quorum transaction. Linux reparents the orphans to that subreaper.
Only this nested experiment omits the normal parent death signal for
these services. The test guardian remains responsible for cleanup on
errors. Killing processes by name or by a PID taken from a log is unsafe.

Both trials use the same two-proof protocol. After withdrawal the
storage and publication servers have no active grant. Both controllers
and one elected voter are gone. Alpha still sends requests over both
private links. After verifying its direct child's signal exit, the
subreaper compares the adopted processes to the pre-crash list, checks
executables, probes the disk and port locks and releases the arbiter
through a private socket. It requires exact SSH exit codes and replies,
then samples service counters around a second interval of network
progress. It reaps the survivors and scans the disk offline.

The outer test process supplies the release signal. The experiment
does not elect a new operator, repair failed resource servers, transfer
a guest VM or survive loss of the shared host. Public reads are separate
connections. The disk contains deterministic test records. Guest block
and network integration need separate evidence.

## Reproduce

Use the [same dependencies and topology](../resource-fence/README.md#reproduce)
on a Linux host with KVM. Keep the printed evidence paths private.
Each invocation needs its own new scratch directory, created by the
guardian. The outer deadline also bounds an unresponsive launcher.

```sh
set -eu
cargo test --locked --offline -p xtask
make test-host policy-check
for first in storage network; do
  export AOS_FENCE_FIRST=$first
  timeout -k 10 500 make qualification-resource-loss
  timeout -k 10 500 make qualification-resource-fence
  timeout -k 10 500 make qualification-remote-fence
done
```

On failure retain the private cut record, stderr, serial and transaction
logs. Inspect result.json for cleanup before attempting another run.
Never reattach this volume to a new quorum or replay the grant.

## Results on madmax, December 24

The [inputs](inputs.sha256) here changed the harness on bc44f1a337.
The [host run](host.txt) passed including the policy check, 397 unit
tests and the new descendant comparisons. One unit test and some
integration tests remained ignored. No seL4 image was changed by this
fault injection.

|Withdrawal order|Wall seconds|Disk records from Alpha and Beta|Beta public sequence|Evidence|
|---|---:|---:|---:|---|
|Storage first|84.348|61 and 9|62–68|[Result](storage.json) · [Events](storage.jsonl)|
|Network first|82.168|69 and 9|70–76|[Result](network.json) · [Events](network.jsonl)|

Each server rejected eight additional Alpha requests between samples
in each run. The SSH clients reported pending then success and exited
cleanly. The outer process reaped all seven remaining services. The
guardian found no leftover children. The wall times include provisioning
and teardown. Event times use each emitting process's own start. Read
the filtered events in append order across the launcher boundary.

### Negative controls

* An [invalid order](early495.json) with AOS_FENCE_FIRST=invalid caused
  an early launcher exit that the outer process rejected.
* In a separate disposable checkout apply [this mutation](no-release.patch)
  and run the storage-first loss case. The subreaper closes the private
  socket without releasing the request. [The run failed](cutAbort495.json)
  with an invalid arbiter response. Its log contained only “armed”.
  [The events](no-release.jsonl) end after launcher death. The guardian
  reaped ten remaining descendants after the arbiter client was collected.
  This checks failure reporting and cleanup. The interrupted disk was
  discarded without a scan, so the control establishes no disk claim.

Both failed controls reported zero remaining processes and removed
scratch. The two positive runs used the unmodified release path.

[Four regressions](regressions.jsonl) passed on the same harness inputs.
The storage and network rows use the stopped supervisor. The crash
rows use the earlier five-VM direct-disk protocol.
