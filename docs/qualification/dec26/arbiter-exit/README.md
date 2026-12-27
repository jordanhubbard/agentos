# Detect local arbiter exit before guest release

[Issue 563](https://github.com/jordanhubbard/agentos/issues/563) ·
[Criteria](criteria.txt) · [Base and versions](versions.txt) ·
[Trust model](../../../TCB.md#remote-resources-during-arm-migration)

## Release boundary

The previous [retirement exercise](../grant-retirement/) selected
recovery and killed the arbiter after receiving both grant replies.
Now the [ordinary live transfer](../../../../xtask/src/qualification/quorum/remote/resources/live.rs)
checks its own arbiter QEMU child after those replies, immediately
before creating the guest release file. A successful process exit
and a signal death both count as loss. An observation error fails
the transfer without publishing release. A running child satisfies
only this check. All existing ownership and service checks still apply.

The test injector sends SIGKILL to the dedicated arbiter QEMU child
after submitting the destination start request. It does not wait for
the process or call recovery. The destination and the two services
use the durable quorum state and can still acknowledge the start and
the grants. If the arbiter has exited when the supervisor checks,
the supervisor records the actual exit status and runs the normal
[retirement path](../../../../xtask/src/qualification/quorum/remote/resources.rs).
Both services must close, flush storage or clear publication and
persist terminal grants before the test can pass. An unplanned exit
still fails the migration after successful containment. Only the
explicit fault test expects this outcome. It fails without release
if the child has not exited at the observation point.

This is one local check, with a race between observing the process
and creating the release file. It does not detect a hung VM, network
partition or dead service inside a running VM. It cannot protect
against supervisor loss, missing grant replies, or an exit after
the check. The two services retire sequentially. Treat either missing
confirmation as uncertain and follow the [containment procedure](../grant-retirement/#operator-response).
No ownership is granted by a signal or elapsed deadline. No physical
fencing, automatic replacement or successful migration timing follows.

## Reproduce

Use the [isolated lab prerequisites](../grant-retirement/#reproduce)
with pinned management dependencies, Buildroot inputs, extracted
NBD packages, the four-board SDK and etcd tools. Use a private Linux
x86-64 KVM host. Clear other AOS overrides.

    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
    export AOS_LIVE_PERIOD=seven-net20-guest36 AOS_RESERVED_EVENTS=1
    export AOS_FP_SOURCE_PERIOD=live-100 AOS_LIVE_BACKOFF=drain
    export AOS_LIVE_HOLD=1 AOS_RECEIVER_CPU=1
    cargo xtask fetch-guest --profile buildroot.toml
    taskset -c 0-15 make qualification-live-arbiter-exit BUILD_TMP_DIR="$(mktemp -d)"
    cargo test --locked --offline -p xtask --lib arbiter_release_requires_a_running_child
    cargo test --locked --offline -p xtask --test live_fence

The paired target selects each withdrawal order. For separate captures
run the command below with first set to storage and then network, using
a fresh output directory each time.

    AOS_RESOURCE_INTERRUPT=observe AOS_FENCE_FIRST="$first" \
      timeout -k 20 1050 taskset -c 0-15 make qualification-live-fence BUILD_TMP_DIR="$(mktemp -d)"

Require a successful outer result with fault observed and a failed
inner transfer reporting remote release interruption. Both guardians
must remove scratch and leave zero children. The archive excludes
command lines and credentials. Its local logs are trusted inputs.

## Fault results

The supervisor saw the same child PID in each VM startup, signal and
exit event. Both orders used the same runner and resource hashes but
different instance IDs. Each trial ran seven KVM management VMs and
two QEMU virt Cortex-A57 boards with a 512 MiB Buildroot workload and
two private etcd clusters on one Linux host.

| First withdrawal | Child PID | Signal record to exit observation | Exit observation to second closure reply | Service sequences during refusal probes |
| --- | ---: | ---: | ---: | ---: |
| [Storage](storage/events.jsonl) | 3380152 | 53.812 ms | 385.401 ms | 491 |
| [Network](network/events.jsonl) | 3768925 | 67.598 ms | 392.628 ms | 481 |

Times use the outer supervisor's event timestamps. They include other
work between observations and exclude subsequent verification. They
are neither bounds nor migration downtime. The guest release indication
remained absent. Each service refused repeated closure and both epochs.
The sequence numbers stayed fixed while refusals increased. Public TCP
returned EOF. The two grant records ended in -retired while ownership
and start retained epoch two. Each run rejected 12 old guest writes,
accepted zero destination guest operations and matched the frozen disk
digest after shutdown. Both [storage-first](storage/guest/result.json)
and [network-first](network/guest/result.json) guest transfers aborted
before dispatch, with complete cleanup at both layers.

The [component test](unit.log.gz) used live and exited child processes,
checked refusal on a missing expected exit and rejected duplicate file
creation. [Seven replay tests](replay.log.gz) passed, including checks
against altered PID, signal, observation flag, exit code and release.
The [full xtask regression](all.log.gz) passed 620 tests with 33 ignored
using cargo test --locked --offline -p xtask. The [host suite](host.log.gz)
used make test-host with the [pinned client](../cm5-join/remoteos-sdl.digest).
Formatting and [policy checks](policy.log.gz) passed. No new OS gate,
hardware acceptance or formal assurance is claimed.

## Control with the arbiter running at release

The [control](control/result.json) used the same storage-first command
with AOS_RESOURCE_INTERRUPT unset. The supervisor released the receiver
and [guest checks](control/guest.json) passed. The [transfer](control/transfer.json)
verified atomic disk readback and replayed ownership. It **failed** the
five-second application deadline at 5.802963 s. Dispatch occurred at
3.830 s and the final stop through dispatch upper bound was 2.692721 s.
The transfer took 30.014380 s excluding setup. The longest disk record
gap was 6.518 s. Guest clock samples had a maximum gap of 2.085 s with
no backward readings in 22,767 samples. Both guardians cleaned up.
This is one functional control with a timing failure, insufficient
for the [repeatability requirement](https://github.com/jordanhubbard/agentos/issues/556).
