# Recovery under guest page pressure

[Issue 465](https://github.com/jordanhubbard/agentos/issues/465) ·
[Criteria](../../acceptance.md#receiver-vcpu-refill-capacity-465) ·
[Commands](../../volume.md#receiver-refill-experiment) ·
[TCB](../../../TCB.md)

All trials used QEMU 10.2.1 TCG on the same shared i9-14900KF,
virt-10.2 Cortex-A57, 512 MiB Buildroot guest, v7 preboot, three
local mTLS etcd voters, NBD, native IPC and a held TCP download.
The source worker exits after storage transfer. The supervisor
and prepared receiver survive. The two soak services were active
and some builds and diagnostic cases overlapped. This setup cannot
demonstrate recovery from physical host loss.

**[Deadline replay passed](replay.json)** for [A](refA.json) and
[B](refB.json). All ten cuts advanced 4096 unique page indices
and copied 4289–4345 pages in the running refresh. Both receivers
refused each committed timer, RAM byte and frame map mutation before
dispatch. All ten children reported scratch removal and zero remaining
processes. Pairing A with pinB failed the profile check.

## Timing controls

The [serial control and prior priority experiments](../page-scheduling/README.md)
missed the five-second deadline. The next [concurrent placement
pair](pin.json) used the same normal guest scheduling, the host CPU
sampler and disjoint masks on the [host topology](topology.txt).
One direct callback missed at 5165884 µs. Its vCPU spent 421.690 ms
running and 1.494 ms queued across a bracketed interval covering
2298.844 ms from submission to callback. Host run queue delay
accounts for little of the elapsed time in this case.

Two diagnostic runs recorded the guest shell's schedstat deltas
around the digest. [Direct](diagA-direct-cpu.json) recorded 477.042 ms
of guest queue wait and a callback at 5763714 µs. The first file
attempt [stopped before recovery](diagB-file.json) with an
[incomplete replica binding](diagB-block.txt). The [retry](diagC-file-cpu.json)
kept the same timeout and recorded 446.412 ms of guest queue wait
and a callback at 6101171 µs. Both diagnostic callbacks missed.
These observations include extra guest reads. Guest and host
counters have separate time bases. Neither measures seL4 refill
exhaustion directly.

## Receiver experiment

The pinned libsel4 [layout](../../../../vendor/sel4/libsel4/include/sel4/constants.h)
has a 128-byte core scheduling context on this build. The minimum
allocation leaves no extra refill slots. The experiment permits 56
additional entries while retaining the same guest budget, period and
priority. The guest software, download, digest, timer and 16 MiB page
workload are unchanged. The two unpinned matrices ran concurrently.

| Trial | Dispatch µs | Dispatch to callback µs | Callback µs | Refreshed pages | Minimum generation advance | Acknowledged writes |
|---|---:|---:|---:|---:|---:|---:|
| [A direct](refA-direct-cpu.json) | 2775058 | 1533090 | 4308148 | 4313 | 23 | 29 |
| [A file](refA-file-cpu.json) | 2851041 | 1313464 | 4164505 | 4309 | 34 | 28 |
| [B direct](refB-direct-cpu.json) | 2693141 | 1683393 | 4376534 | 4328 | 70 | 29 |
| [B file](refB-file-cpu.json) | 3079287 | 1253773 | 4333060 | 4333 | 116 | 29 |

Dispatch is calculated from the recovery time origin by subtracting
the guest window from callback time. Each intact receiver retained
the TCP connection, advanced all 4096 page indices and completed at
least 1856 native IPC rounds. Guest clock sampling saw no regressions.
The largest sample gap was 953657280 ns. These timings include
scheduling and processing delays and do not bound guest downtime.
The shared-host comparison cannot establish causation or a service
level. This configuration remains opt-in.

## Evidence and checks

The placement pair used 66312131b4. The checkout base for the
[diagnostic](profile.sha256), [refill and gate](refill.sha256) and
[final host test](final470.sha256) overlays was 2827e882fa. The last
overlay adds the Make targets and C host checks for the larger context.
The [test log](checks.txt) includes an initial failed reconstruction
assertion when the new test ran against an older scratch source.
After synchronizing the source and checking its hashes, both profiles
passed the execution and scheduling tests. Commands were make
test-guest-execution-host test-guest-scheduling-host, cargo test
--offline -p xtask, make test-host policy-check and make
qualification-desktop-write for the ignored SATA test.

The default [make gate](gate.txt) exited successfully with 25
AArch64, 10 x86-64 and 10 RISC-V QEMU board passes, including
the two-guest network test. This regression run covered the
production sources before adding the extra host-test targets.
The final host suite covered those additions. The opt-in configuration
was exercised by the two recovery matrices.

For [negative replay](refusals.txt), copy pinA's parent and sibling
evidence as in the [clock experiment](../recovery-clock/README.md)
including receiver-cpu.json for intact children. Pair with pinB.
The untouched copy reproduced the deadline failure byte for byte.
Separately remove the direct sample file, set its third CPU-time
reading to zero, or add one nanosecond to the direct child result's
submit_callback.cpu_ns. Pairing pinA with the earlier unsampled
live-pages A also failed. Replaying the earlier paced clock, default
page, FP-only and both-worker reports produced byte-identical JSON.
The retained CPU samples support interval checks. PID, affinity and
sampler overhead are recorded metadata. JSONL excerpts label separate
worker and supervisor clocks. The per-case CPU and sample files retain
the measurements separately from those excerpts. Run fresh matrices
to produce the full directory structure for replay.
