# Fenced coordinator restart with six mixed Linux workers

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Base](base) · [Versions](versions) ·
[Trust boundary](../../../TCB.md) · [Harness](../../../../xtask/src/qualification/quorum/cm5/fleet_restart.rs)

## Reproduce

Follow the [mixed Vulkan setup](../../dec28/cm5-fleet-vulkan/#run).
Use a private Linux lab with KVM, CPUs 0 through 23, local storage
supporting anonymous temporary files, and the cross compiler, Mesa,
kernels and etcd clients in that setup. Keep credentials and initramfs
images private. Use a fresh directory for each run. Run the cases
sequentially because the fixture job uses a fixed ID within a Linux
network namespace.

```sh
set -eu
umask 077
export TMPDIR=/var/tmp
for case_name in restart-vulkan restart-cpu restart-damage vulkan; do
  timeout -k 10 360 taskset -c 0-23 make GUEST_OS=none \
    "qualification-cm5-fleet-$case_name" CM5_LAB="$(mktemp -d)"
done
make GUEST_OS=none test-cm5-jobs CM5_LAB="$(mktemp -d)"
make test-host BUILD_TMP_DIR="$(mktemp -d)"
cargo test --locked --offline -p xtask --lib
cargo fmt -p xtask -- --check
```

For a fast consistency check run
`cargo test --locked --offline -p xtask --lib archived_fleet_restart`.
It compares successful restart manifests and worker dispatches with
coordinator results and challenges the verifier with a missing offset
and a changed credit count. Live admission, process death and
checkpoint recomputation require the full test.

## Method and boundaries

One host ran three etcd voters and six QEMU Linux guests per epoch.
Slots 0, 2 and 4 ran Arm virt TCG. Slots 1, 3 and 5 ran x86 q35 KVM.
All workers used software Vulkan. The coordinator alone used the
existing CM5_NATIVE_RESTART_TEST hook. It raised SIGKILL after
syncing tile 12 in completion order, before credit. The supervisor
observed that signal and reaped every original VM before issuing
replacement grants. The old coordinator grant failed on restart.
The replacement used another etcd client principal, the same job
certificate, roster, signed revision 17, host storage and executable.
All six workers booted again with fresh grants and the same identities.
The harness compared 12 distinct boot IDs, verified seven single-write
start records per epoch, checked the original records again, and
tested refusal of the replacement grant after use.

The fixture holds the policy revision fixed. It cannot recover
worker-local changes made only inside lost RAM. It trusts the host
to fence processes, the local issuer, storage and signed policy
delivery. Real hosts require independent fencing and durable policy
history. Active work at the cut may have to execute again. This
test makes no exactly-once, shared-memory, live migration, physical
VideoCore, DMA or seL4 enforcement claim.

## Results

| Crash point | Saved CPU / GPU | Replacement CPU / GPU work | Observed crash to coordinator exit |
| --- | ---: | ---: | ---: |
| [CPU](cpu/) | 12 / 0 | 12 / 24 | 9.123 s |
| [Software Vulkan](vulkan/) | 24 / 12 | 0 / 12 | 8.094 s |
| [Corrupted Vulkan tile](damage/) | 24 / 12 | 0 / 0 | 8.540 s to refusal |

These single observations include fencing, admission checks, replacement
image preparation, boot and execution through observed coordinator exit.
They exclude the subsequent guest shutdown checks. Both successful
restarts preserved the roster and all earlier tile digests, verified
both 196,608-pixel maps and had zero retries. The replacement GPU
dispatch set exactly matched the missing offsets and each worker's
dispatch count matched its credits. CPU recovery checks the restored
and completed counts and final output. There is no per-offset CPU
dispatch trace.

The damage case changed one payload byte at offset 106496 in the saved
second map. The coordinator reverified the CPU map and refused the
named digest before dispatching any compute work. All six new workers
and the coordinator exited 2. The damaged files remained unchanged.

Each phase includes a checkpoint manifest, start revisions, coordinator
and worker logs with CR removed, and the rejected restart. Compressed
logs have matching command statuses. The first [attempt](vulkan.gz)
opened the coordinator connection on QEMU forwarding setup. All three
Arm handshakes timed out. The [initial patch](early.patch.gz) and
early logs preserve that failure. The shared worker relay now waits
for TLS traffic before opening the coordinator connection. The
three-second handshake limit stayed fixed. The [retry](retry.gz)
passed. The final runs added per-worker credit matching, manifests
and explicit timing through coordinator exit.

The normal mixed run, job tests and host suite passed. The final library
run passed 653 tests with 119 ignored. The three restart cases and
normal mixed control ran individually. Formatting passed.
