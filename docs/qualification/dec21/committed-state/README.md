# Post-commit readback of the recovered VMM

[Issue 456](https://github.com/jordanhubbard/agentos/issues/456) ·
[Acceptance](../../acceptance.md#recovery-register-readback-after-ownership-commit) ·
[Reproduction](../../volume.md#recovery-state-integrity)

## Why sample again?

After the original import, guest state lives in seL4 and in the VMM's
device models. Comparing the old export page alone misses later changes
to this state. The [execution VMM](../../../../platform/guest-vmm/guest_vmm.c)
now accepts one optional request while waiting for activation after the
timer rebase. The [local contract](../../../../kernel/agentos-root-task/include/contracts/guest_export.h)
reserves 12 for readback and 13 for corruption of the real virtual
timer register followed by the same readback. Only trusted host software
can issue these diagnostic requests. No new PD, IRQ or device grant.

The [receiver](../../../../xtask/src/qualification/handoff/checkpoint/import.rs)
retains the verified v7 page and accounts for the translated timer
offset and the three clock receipt words. After epoch 3 ownership
confirmation it keeps the private NIC disconnected while the board
runs the VMM. The TCB is suspended, except for the trusted FP capture
stub. The VMM reads the TCB and vCPU through seL4, samples the virtual
devices and GIC model, and saves the vector bank again. Completion
returns to state 7. The host pauses QEMU and checks all 505 words and
the distributor against the export. The existing ordered RAM scan runs
after the stub has restored its temporary guest memory. Writer admission
still requires provider readback. State mismatch leaves the committed
decision intact with no authority to restart.

This measures a single vCPU at an eligible EL0 cut, empty hardware
interrupt list registers and the existing v7 emulated devices. Some
fields, such as identity, frame addresses and clock receipts, are
retained metadata. The distributor and list shadows are VMM data.
The comparison does not establish physical IRQ state, cover unmodeled
devices, protect against a malicious host or prevent subsequent writes.
No additional verification or physical platform support follows.

## Setup and raw observations

Linux x86-64, QEMU virt-10.2 Cortex-A57 TCG, separate 2 GiB seL4
boards, 512 MiB Buildroot guest, local NBD providers and three etcd
voters on loopback. Use the direct pre-copy prerequisites in the
reproduction link. The [source overlay](verified.sha256) was checked
over local scratch base 286709131b with repository parent 0f242d6638.
The [initial delta](first-delta.sha256) excludes the suite module,
uses the earlier Make interface and predates the runbook additions.
The [matrix delta](matrix-delta.sha256) precedes the verifier unit
test and runbook additions. The VMM and recovery path match across
all three. The [host checks](checks.txt) used the verified overlay
with `cargo test --offline -p xtask`, `make qualification-desktop-write`
and `make test-host policy-check`.

The [first direct attempt](direct456.jsonl) found an occupied interrupt
slot at every one of 12 attempts. It [failed](direct456.json) before
a usable cut. The worker reported source resumption, a matching FP
result and storage revocation. No attempt bound changed on rerun.

| Initial overlay | VMM readback µs | RAM scan µs | Application µs | Acknowledged records |
|---|---:|---:|---:|---:|
| [Direct](intact456.jsonl) | 201879 | 247886 | 6344024 | 25 |
| [File](file456.jsonl) | 202639 | 412924 | 12245650 | 25 |

[Direct](intact456.json) and [file](file456.json) both preserved the
original TCP flow and journal. Application time runs from controller
loss to receipt of the guest digest. It includes recovery and misses
the strict five-second target in both trials. It is not a guest pause
measurement. The [timer injection](timer456.jsonl) returned a real
CNTV_CVAL difference at word 320. The provider denied the probe and
[cleanup](timer456.json) left zero children. No guest payload or
register contents are needed in the rejection report.

## Matrix and scheduling observations

The [automated matrix](matrix456-parent.json) passed in 464692 ms
across five distinct cuts. The [verifier](../../../../xtask/src/qualification/recovery_integrity.rs)
requires ordered evidence for the same cut and receiver, the expected
child outcome and clean teardown. The two successful transfers retained
the connection and all acknowledged records. In all three injected cases
the provider denied writes before refusal, with no recovered writer,
dispatch intent, link or dispatch. The failed child results are intentional.

| Trial | Result | Readback µs | Application µs | Records |
|---|---|---:|---:|---:|
| [Direct](directmatrix.jsonl) | [Resumed](directmatrix.json) | 200528 | 7987103 | 25 |
| [File](filematrix.jsonl) | [Resumed](filematrix.json) | 200376 | 11575470 | 24 |
| [Timer](timermatrix.jsonl) | [Word 320 rejected](timermatrix.json) | — | — | — |
| [RAM](damagematrix.jsonl) | [Digest rejected](damagematrix.json) | 205401 | — | — |
| [Map](mapmatrix.jsonl) | [Frame order rejected](mapmatrix.json) | 201304 | — | — |

Two additional single-case runs on the verified overlay exercised
the existing seven-service schedule with native IPC load. Reproduce
separately with the environment from the runbook.

```sh
export AOS_INTEGRITY_CASE=direct AOS_RECEIVER_PERIOD=seven AOS_RECEIVER_IPC=1 TMPDIR=/var/tmp
make qualification-recovery-integrity
make qualification-recovery-integrity AOS_FP_JOB=background-plain
```

| Profile | Result | Readback µs | Application µs | Records | Minimum IPC rounds |
|---|---|---:|---:|---:|---:|
| [Seven](seven456-profile.jsonl) | [Resumed](seven.json) | 177597 | 5924559 | 23 | [1952](seven456-ipc.json) |
| [Background](background456-profile.jsonl) | [Resumed](background.json) | 201809 | 5814430 | 21 | [1840](background456-ipc.json) |

All recorded callback intervals missed the target. The [seven](seven456-parent.json)
and [background](background456-parent.json) samples are single observations
with other work on the host. They cannot establish a scheduling improvement.
[Issue 457](https://github.com/jordanhubbard/agentos/issues/457) tracks latency.

The [default file run](file456.jsonl) reached the retained gateway
well before it populated the destination. The direct trials use a
prebooted receiver and a different controller fault. Comparing those
times alone cannot isolate the cost of RAM staging. For a matched
comparison use the same granted fault, retained connection and spare
reservation. Run each profile on a fresh workload.

```sh
export TMPDIR=/var/tmp AOS_RECEIVER_PERIOD=seven AOS_RECEIVER_IPC=1
export AOS_FP_RECOVER=granted AOS_FP_GATEWAY=hold AOS_FP_SOURCE_RAM=file AOS_FP_PRECOPY=copy
timeout -k 20 480 make qualification-fp-recovery AOS_FP_PREBOOT=1
timeout -k 20 480 make qualification-fp-recovery AOS_FP_PREBOOT=direct
```

| Prebooted receiver | Dispatch ms | Application µs | Records | Minimum IPC rounds |
|---|---:|---:|---:|---:|
| [File](preboot456.jsonl) | 3651 | 5587329 | [21](preboot456.json) | [1856](preboot456-ipc.json) |
| [Direct](preloaddirect456.jsonl) | 3481 | 5125662 | [21](preloaddirect456.json) | [1984](preloaddirect456-ipc.json) |

Both [file](preboot456-profile.jsonl) and [direct](preloaddirect456-profile.jsonl)
used the same seven-service profile on independent QEMU workloads run
concurrently. The direct trial spent about 1.64 seconds between dispatch
and the guest callback, compared with about 1.94 seconds for file staging.
That difference alone accounts for most of the gap. Neither dispatch
under five seconds nor a single matched pair demonstrates the callback
target. Keep the defaults unchanged.

## Platform regressions

On the initial overlay, `timeout -k 30 1800 make gate` exited zero.
The [45 board markers](gate.txt) include 25 AArch64, ten x86-64 and
ten RISC-V observations, including the dual Buildroot VNET scenario.
Scratch paths are omitted. This is platform regression evidence.
The dedicated recovery trials above exercise the diagnostic VMM path.
