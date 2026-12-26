# Guest memory activity through supervised ARM recovery

[Issue 464](https://github.com/jordanhubbard/agentos/issues/464) ·
[Acceptance](../../acceptance.md#clocked-supervised-recovery-under-guest-page-pressure-464) ·
[Reproduction](../../volume.md#supervised-recovery-with-a-16-mib-page-writer)

Two concurrent local checkouts ran the same [source changes](launch.sha256)
over 2827e882fa. Each used QEMU virt-10.2 Cortex-A57 TCG, AArch64
Buildroot with 512 MiB guest RAM, v7 preboot, native IPC, file-backed
RAM scanning, three local etcd voters, NBD storage and a held TCP
download. The test exercises worker loss and supervised recovery.
It requires a surviving supervisor and a prepared receiver. There was
no physical host failure or cross-architecture migration.

The [guest program](../../../../tests/guest/arm_fp.S) runs the page
writer in the timer process. Each tick counts a complete generation
over 4096 page headers. The FP witness samples CLOCK_MONOTONIC in
a separate process. The observer compares running RAM scans without
trusting the workload for page selection. Before a successful exit
the writer verifies its last generation and the harness checks both
processes, the vector digest and the clock records.

| Trial | Refresh pages | Minimum generation advance | Ticks at start / resumed / later | Largest guest gap ns | Callback µs |
|---|---:|---:|---:|---:|---:|
| [A direct](A-direct.jsonl) | 4353 | 44 | 20 / 282 / 298 | 1704804176 | 4874651 |
| [A file](A-file.jsonl) | 4338 | 107 | 33 / 288 / 305 | 603844016 | 5032187 |
| [B direct](B-direct.jsonl) | 4340 | 40 | 59 / 227 / 242 | 1450472656 | 5280955 |
| [B file](B-file.jsonl) | 4321 | 32 | 2 / 146 / 164 | 2582211536 | 5585376 |

The four intact cases retained the connection and verified storage
identity with 31 acknowledged writes per A case and 29 per B case.
No backward sample was observed. Guest sample gaps include scheduling
and sampling delays. The host callback includes recovery work and
guest processing. Neither measurement establishes a bound on downtime.
Three callbacks exceeded five seconds. The [timing follow-up](https://github.com/jordanhubbard/agentos/issues/465)
keeps the original limit. Concurrent activity is a potential confounder.

[Component checks](checks.txt) include cargo test --offline -p xtask,
make test-host policy-check and make qualification-desktop-write for
the ignored SATA test. The last line is the SHA-256 of the byte-identical
[earlier paced replay](../recovery-clock/replay.json).

## Verdicts

Both [A](A.json) and [B](B.json) passed the integrity matrix. Across
ten cuts, all 4096 indices advanced and the running refresh copied
4317–4353 pages. The six intentionally failed children rejected
changes to timer state, the last RAM byte or the frame map while
paused, before writer activation and dispatch. JSONL excerpts label
worker and supervisor origins with independent elapsed clocks.
The accompanying text files preserve clock lines.

[Deadline replay](replay.json) failed. For the [negative checks](refusals.txt)
copy A's parent and sibling evidence as in the [clock experiment](../recovery-clock/README.md).
The unchanged copy paired with B reproduced the same report. In A
direct worker events, delete the guest-page-pressure row, then separately
change advancing_indices to 4095 from the original. Both fail before
timing evaluation. Pairing the original A with the previous paced B
also fails because their workloads differ.
