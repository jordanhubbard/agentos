# Recovery sync for a fenced CM5 checkpoint

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Base](base) · [Versions](versions) ·
[Operator instructions](../../../../tools/cm5-pool/README.md#sync-after-an-interrupted-checkpoint-publication) ·
[Trust boundary](../../../TCB.md)

## Contract

A sender can lose its connection after rename and before parent sync.
[Readback](../cm5-reconcile/) verifies current contents. The new
[Linux receiver](../../../../xtask/src/bin/agentos-checkpoint.rs)
accepts a separate sync-only forced command. The operator pins the
profile, job, digest and destination independently. The SSH request
must be exactly `cm5-sync-v1` with no terminal and empty stdin.

The receiver retains the opened roster and tile descriptors while
reconstructing the canonical export under the exclusive job lock.
After digest validation it syncs those descriptors in stream order,
then the job directory and its private parent. Only success permits
`cm5-synced-v1 JOB SHA256` and a zero exit. The number of descriptors
is bounded by the profile. Ordinary export and readback still stream
one file at a time. Neither forced command can invoke the other's role.

## Observations

- [Real loopback SSH](ssh.gz) used two independent sets of disposable
  keys on one host. After a discarded import receipt the recovery
  session synced the checkpoint in tmpfs. The lab refused cross-role
  commands, absent and locked destinations, an extra file, a changed
  tile and nonempty input. It succeeded again after fixture repair.
- [Fault injection](fault-fixed.gz) used a separate local process
  under strace in /var/tmp with the forced-command environment.
  The native v4 fixture contains one roster and 143 tiles (59,788
  stream bytes). Injected EIO at import sync 146 left the renamed
  directory present without a receipt. Fresh sync attempts failed
  without receipts at calls 1, 144, 145 and 146. An uninjected run
  made 146 calls with both directory paths checked in order. The
  exact receipt matched and the re-export was byte-identical.
  Injection prevents the selected syscall. This cannot simulate
  actual writeback loss or a power cut. Never clear a real storage
  incident on the strength of a later successful sync.
- The [first injection run](fault.gz) failed before publication.
  The host timeout wrapper discarded redirected stdin. Using
  /usr/bin/timeout preserved the input.
- [Four unit tests](unit.gz) passed, including v3 and v4 profile,
  lock and digest checks. [Archived native transfers](native-replay.gz)
  replayed with fresh SSH sessions. The [host suite](host.gz) passed
  including 657 xtask tests and 135 ignored. These tests cover the
  Linux recovery utility. They do not qualify physical CM5 hardware,
  grant ownership, or demonstrate live VM migration.

## Reproduction

Use Linux with strace injection permitted for a child process and
the [SSH lab prerequisites](../cm5-ssh/). Run sequentially.

```sh
set -eu
umask 077
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
make GUEST_OS=none qualification-cm5-ssh-replay
make GUEST_OS=none qualification-cm5-sync-faults
make GUEST_OS=none qualification-cm5-native-ssh-replay
cargo test -p xtask --bin agentos-checkpoint --locked --offline
make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
```
