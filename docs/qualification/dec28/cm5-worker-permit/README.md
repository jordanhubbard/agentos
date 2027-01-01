# One-use starts for six persistent workers

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Base and versions](versions.txt) ·
[Enrollment and recovery](../../../../tools/cm5-pool/README.md#one-worker-start-per-certificate-and-issuer-epoch)

The [local claim](../cm5-worker-claim/) ends when the last descriptor
closes and is scoped to one Linux network namespace. For cooperating
supervisors sharing an issuer, the new profile records each start under
a worker certificate and an issuer epoch in a three-voter etcd store.
It retains the local claim and directory lock.

## Admission

The [worker](../../../../tools/cm5-pool/network.c) checks the signed
state and operator list. Before device probing or connecting, it
[checks enrollment](../../../../tools/cm5-pool/checkpoint.c) against
the SHA-256 fingerprint of its TLS certificate and the subject in the
grant file. The [transaction](../../../../tools/cm5-pool/permit.h)
requires the issuer's current value and a missing start record, then
writes a fresh nonce atomically. The worker and coordinator key spaces
are disjoint. Only a clean client exit with an exact success response
observed within ten seconds allows startup.

The [lab](../../../../xtask/src/qualification/quorum/cm5.rs) uses
real loopback mutual TLS, six Linux processes, software Vulkan and
three local etcd voters. All clients and issuers are disposable.
The trusted test issuer changes epochs only after reaping the original
processes. This tests the admission protocol on one host. The environment
denied unprivileged network namespace creation. No simultaneous
multi-host worker race, physical fence, native seL4 authority, DMA
containment or VideoCore workload was tested. See [TCB](../../../TCB.md)
for trusted-client and storage assumptions.

## Evidence

* The [bounded run](bounded-qualification-cm5-quorum.gz) exercised
  ordinary coordinator admission and the synchronized worker profile.
  Two competing coordinators produced one [winner](sync/left.log)
  and one [denial](sync/right.log). Six workers verified nine maps,
  then [restored nine](sync/resume.log) after regrant. Each round
  included 54 policy acknowledgements. The reader checked all twelve
  worker start records and retained the six original values.
* The [permission checks](sync/denied.jsonl) rejected a worker writing
  its grant or another worker's start. A private TCP listener observed
  no connection on [permit omission](sync/worker-omitted.log),
  [marker mismatch](sync/worker-wrong-marker.log), [substitution](sync/worker-substituted.log),
  [future grant](sync/worker-future.log) or [replay](sync/worker-replay.log).
  Replay ran after exit, when the local claim could no longer deny it.
* Two trials using the original child alarm exceeded the unchanged
  12-second test deadline after loss of two voters. Both clients logged
  a deadline error without a supervisor verdict
  ([pilot](pilot-qualification-cm5-quorum.gz), [retry](qualification-cm5-quorum.gz),
  [worker log](before-minority.log)). The parent now times the client,
  sends SIGKILL if overdue, reaps it and rejects the attempt. The
  [minority](sync/worker-minority.log) and [stopped client](sync/worker-stopped.log)
  tests both observed rejection before connection. The harness pinned
  the worker's direct etcdctl child with a pidfd and confirmed its
  stopped state through procfs. An uncertain transaction may have
  committed. Never automatically reissue a grant.
* [89 revocation](bounded-test-cm5-revoke.gz) and [18 job cases](bounded-test-cm5-jobs.gz)
  passed. An [initial formatting check](format-before.gz) failed after
  using the wrong Rust edition. Formatting with the project's 2021
  edition and rerunning [format, policy, host and xtask tests](bounded-host.gz)
  passed. Ignored tests are outside that result. The [Arm build](cross.gz)
  checks compilation only. The worker permit test runs on x86-64 Linux.

## Reproduce

Use the [combined prerequisites](../../dec27/cm5-combined/), etcd and
etcdctl 3.5.16 on PATH, Linux with pidfd support and procfs, a software
Vulkan ICD and the [Arm compiler setup](../../dec26/cm5-input/#arm-guest-regression).
Adjust CPU masks to the host. Each Make run uses a fresh private lab.

```sh
umask 077
export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
timeout -k 10 350 taskset -c 16-25 make GUEST_OS=none qualification-cm5-quorum CM5_LAB="$(mktemp -d)"
for target in test-cm5-revoke test-cm5-jobs
do
    timeout -k 10 350 taskset -c 26-31 make GUEST_OS=none "$target" CM5_LAB="$(mktemp -d)" || exit 1
done
cargo fmt -p xtask -- --check
make GUEST_OS=none policy-check
taskset -c 0-11 make test-host BUILD_TMP_DIR="$(mktemp -d)"
taskset -c 0-11 cargo test --locked --offline -p xtask
timeout -k 5 90 make GUEST_OS=none build-cm5-arm CM5_ARM_CASE=six-disk CM5_LAB="$(mktemp -d)"
```
