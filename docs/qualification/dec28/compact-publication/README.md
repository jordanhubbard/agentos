# Cold guest recovery at the release boundary

[Issue 717](https://github.com/jordanhubbard/agentos/issues/717)
covers guest disk corruption just before and after the release transaction.
[Issue 718](https://github.com/jordanhubbard/agentos/issues/718)
covers a concurrent rebuild of the Linux runner. The
[runbook](../../runbook.md#supervisor-death-during-release) describes
the private inputs and reproduction commands. The single-command gate is
`make GUEST_OS=none qualification-compact-publication`.

## What runs

One Linux x86_64 host runs PC99 and ARM virt QEMU 10.2.1 with TCG,
three loopback mTLS etcd 3.5.16 voters, Linux gateways and the supervisor.
The reviewed [compact kit](../compact-quorum/README.md) provides the
desktop survivor. The separately pinned NBWfvm managed ARM virt disk
boots the Buildroot workload. The Pi 5B archive participates in the
manifest check only. This is a private lab with a Linux authority and
a fresh store per trial. It establishes no physical fence, Pi execution,
power-loss durability, live migration or distributed storage guarantee.

The [test](../../../../xtask/tests/compact_publication.rs) runs the two
boundaries in parallel. At each boundary it runs the damaged case first,
then the intact control. It copies the actual built xtask to a private
directory and renames a copy of /usr/bin/false over that path after the
launcher reports its evidence directory. Every trial uses a 660 s timeout.
The [observer](../../../../xtask/src/qualification/quorum/membership/gateway/guest/loss.rs)
checks the exact descendants reaped after SIGKILL and compares the
durable release state against the recorded intent. The two clocks in
the event log belong to separate processes. Correlate by job ID.

## Results

On 4b47a5c56, both direct controls recovered with the runner path intact
([before](original-before.json), [after](original-after.json)).
Both [before damage](original-before-damage.json) and
[after damage](original-after-damage.json) produced the required record
mismatch. The corresponding JSONL files retain selected events without
commands or credentials.

With the runner replaced, the [before fault](before-release-damage.jsonl)
changed byte 8,388,608 in the private disk after the original writer
exited. The controller confirmed the quarantine, held slot, absent
attachment and absent release. In the [after fault](after-release-damage.jsonl)
the same change left the existing release and disk at revision 17 with
no attachment. Both inner runs failed with `disk record 0 differs`
and neither started a second gateway pair. The error alone is insufficient.
The outer test also requires the post-error transaction to succeed and
the guardian to clean up. A committed release may still point at corrupt
storage. The operator must investigate before reuse.

The intact controls require one reconciliation, retention of any existing
release revision, an unchanged source digest and three verified records
across the entire 64 MiB replacement disk. The replacement guest reads
the prior sector and writes two new records derived from an HTTP response
split across suspension. These are cold starts. No guest RAM or open
connection passes through supervisor death.

## Rebuild failure and correction

During the expanded disk [restore attempt](initial.json) on 3e4f4259f,
a concurrent build unlinked xtask. Linux returned [the deleted name](failed-launch.json)
and the second PC gateway could not start. The guardian still cleaned up.
The Linux guardian, nested supervisor, guest capacity check, gateway and
recovery RPC launches now use /proc/self/exe. This resolves to the
original executable in the forked child before exec. Other qualification
suites may still depend on pathnames.

For the [repeat](restore.json) on the code in 6d10f908f, I used the
expanded PC99 digest from the compact rehearsal, the managed archive,
AOS_CLUSTER_GUEST_LOSS=restore, AOS_PC99_IPC=survive and
AOS_PC99_DISPLAY=1080p. I ran a private copy of
`xtask qualify cluster-guest-io` and replaced that copy with /usr/bin/false
after verified_arm_archive at 208,634 microseconds. The
[launches](restore-launches.jsonl) included both second gateways.
The [observer](restore.jsonl) reaped seven descendants, recovered the
original record and checked all three records. Total scenario time was
136.597 s. This includes setup and teardown and cannot estimate downtime.

[Host tests](host717.log.gz) ran via `make GUEST_OS=none test-host`.
The [qualification filter](qtests.log.gz) used
`cargo test --offline -p xtask qualification::` with 420 passed and
90 ignored in its main test result. The private integration gate runs
separately. Logs abbreviate local paths. Rust was 1.98.0.

[Membership](membership.json) passed all five boots and two restarts
with the empty ARM virt profile in 86.942 s using
`make GUEST_OS=none qualification-installed-compact`.
[Selector checks](selectors.log) set each listed environment variable
separately for the publication target. Each failed before launch.
The final check invoked the Rust guest I/O qualifier directly with
portable and compact modes both selected. The source runner refused it.

## Automated acceptance

The [matrix](matrix.log) on the sources committed in 962c7445a passed
both test functions in 210.63 s. Each function exercised two real
supervisor crashes. Every guardian reported zero children remaining
and removed its scratch directory.

| SIGKILL boundary | Guest disk | Scenario seconds | Observed outcome |
| --- | --- | ---: | --- |
| Before commit | [Damaged](before-release-damage.json) | 80.082 | Reservation retained and quarantined |
| After commit | [Damaged](after-release-damage.json) | 80.721 | Revision 17 retained, no replacement |
| Before commit | [Intact](before-release.json) | 129.721 | [Published at revision 18](before-release.jsonl), three records verified |
| After commit | [Intact](after-release.json) | 129.701 | [Kept revision 17](after-release.jsonl), three records verified |

These timings include preflight, boot, injection and cleanup. The two
independent stores have unrelated revision sequences.
