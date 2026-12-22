# Recovery receiver integrity after ownership commit

[Issue 455](https://github.com/jordanhubbard/agentos/issues/455) ·
[Acceptance](../../acceptance.md#recovered-ram-at-the-ownership-boundary) ·
[Reproduction](../../volume.md#recovered-ram-before-writer-admission)

## Why check twice?

The [importer](../../../../xtask/src/qualification/handoff/checkpoint/import.rs)
reads back the vCPU, interrupt, device, RAM and vector state before
checking timer translation and confirming ownership. The disk had
a further check after commit. RAM could change between the earlier
scan and storage admission. The new recovery check requires ABI v7,
clock-checked state 7, the original distributor address and the
same ordered, disjoint 256-frame map. It then reads all 512 MiB
from the paused QEMU backing in guest order. A new writer request
can proceed only if the hash equals the original export. Both sides
of the scan check QMP pause and private network isolation.

Failure leaves the owner committed. Before reporting a mismatch,
the harness probes the actual NBD provider for the expected disk
digest and denied writes. The guardian removes disposable resources.
Rejection grants no authority to restart or roll back. This is an
additional observation under trusted host custody. It cannot prevent
a privileged writer from changing memory after observation. It does
not revalidate all control registers or claim DMA containment.

## Source and setup

Linux x86-64, three loopback etcd voters, separate QEMU virt-10.2
Cortex-A57 TCG boards and the Buildroot v7 FP workload. The gateway
holds the original connection. Use the direct pre-copy setup linked
above. The dual-reply case interrupts two controllers. The granted
case loses the first controller after storage grant.

The [guarded overlay](guarded.sha256) used source parent aabbe71a02 and
a local scratch base of 286709131b. Deltas list substitutions relative
to this overlay. The [baseline](base-delta.sha256) preceded the change.
The [first build](trial-delta.sha256) hit a [borrow error](compile-error.txt)
and Make also reported an alias failure because xtask did not build.
The [corrected version](fixed-delta.sha256) exercised the new map and
RAM checks. The final version also pins ABI 7 in state 7 and adds a
map unit test. The [documentation delta](documented-delta.sha256)
adds the procedure. The [component checks](checks.txt) ran cargo test
--offline -p xtask, make qualification-desktop-write and make test-host
policy-check. The separately selected SATA test passed.

## Outcome

| Receipt | Recovery | RAM check µs | Application µs | Acknowledged records |
|---|---|---:|---:|---:|
| [Baseline](base455.json) | dual-reply direct | absent | 5757522 | 24 |
| [Corrected](dualfix455.json) | dual-reply direct | 257599 | 6030053 | 25 |
| [Guarded](guard455.json) | dual-reply direct | 247361 | 6407694 | 26 |
| [Guarded](file455.json) | granted file staging | 253995 | 12237819 | 25 |

All four completed the original guest download without an HTTP retry,
matched the exported RAM and verified the acknowledged journal.
Application time spans first controller loss through receipt of the
guest digest request. It includes recovery and guest work. These are
single observations under overlapping host load. Use the timed scan,
rather than differences between trials, to estimate its local cost.
The timings do not measure a production outage or live migration.

The paired JSONL files are selected outer events in original order.
Compare the [baseline](base455.jsonl), [corrected](dualfix455.jsonl),
[direct](guard455.jsonl) and [file](file455.jsonl) traces. Both final
successes checked the committed disk, revalidated RAM, obtained
writer admission, recorded dispatch intent and then linked the NIC.

The first [byte](damagefix455.jsonl) and [order](mapfix455.jsonl)
faults failed as intended on the corrected build. During restaging,
the edited procedure caused an overlay checksum failure. The
[extra map run](mapguard455.jsonl) used the prior corrected build
and is excluded from the final results. After verification against
the documented overlay the [last byte](damageguard455.jsonl) failed
the digest after 255573 µs and the [swapped frames](mapfinal455.jsonl)
failed map comparison after 103 µs. The corresponding
[byte](damageguard455.json) and [map](mapfinal455.json) commands
returned Make status 2. Both recorded paused state, NIC isolation and
write refusal without a replacement writer or dispatch. Each guardian
reported scratch removal and zero remaining children.
