# Full-width Arm serial replies

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria before testing](criteria.txt) · [Replay](../../../../xtask/src/qualification/trace_syscalls.rs)

## Question

Two individual p99 samples in the [direct-slot trial](../trace-slot/README.md)
spent almost all their time waiting for the status reply. The
[earlier register test](../trace-frame/README.md) changed the requester.
This time the [service experiment](service.patch) uses the release
SDK v0.8.0 Arm RecvWithMRs and ReplyRecvWithMRs interfaces. The
[second trial](requester.patch) also uses CallWithMRs in the requester.

All eight words still cross the kernel. Only the first four use the
syscall register arguments. The remaining four are overwritten in the
IPC buffer on every response. The service retains the active scheduling
context, owner and header checks, bound notification badge, IRQ handling,
reply object and normal dispatch. There is no new endpoint or page grant.
The combined pilot compares all 48 reply data bytes, status and length
against the ordinary requester on both a successful and denied call after
the timed work. This checks equivalence between requesters on the same
service build. It cannot establish service correctness by itself.

## Cost results

Each cell gives median rate loss / p99 increase in percent on one
100-generation boot. The guest clock is 62.5 MHz. See the raw
[service](data.jsonl) and [combined](both.jsonl) rows for unrounded
values and phases. Both builds ran sequentially on CPUs 8–11. Other
work, including independent QEMU checks on separate CPUs, could run
on the host. No inference about physical timing follows.

|Boot|Individual|Batch|Combined|
|---|---:|---:|---:|
|[service-1](service-1.log.gz)|9.77 / 4372.23|1.65 / -1.46|1.94 / -1.49|
|[service-2](service-2.log.gz)|5.37 / 11.36|3.00 / 26.18|5.09 / 26.21|
|[service-3](service-3.log.gz)|3.83 / -96.28|47.92 / -0.33|47.92 / -31.75|
|[both-1](both-1.log.gz)|-2.04 / 677.90|55.29 / 66.07|58.73 / 66.11|
|[both-2](both-2.log.gz)|-6.92 / 9.17|-10.33 / -37.71|-8.83 / -21.64|
|[both-3](both-3.log.gz)|4.35 / -67.79|-3.53 / 1.41|-40.87 / 1.51|

All six met the protocol deadlines. Only both-2 and both-3 met all six
cost limits. Neither candidate advances to 30 boots. In service-1 and
both-1 the traced individual p99 was respectively 2,836,424 and 2,693,908
ticks. Only 317 and 279 ticks respectively followed the IPC return.
In both-2, 3,000,555 ticks followed return even though the direct ratio
passed. A passing ratio does not imply a short absolute pause. Preserve
the ordinary service and requester.

## Serial reply regression

The [parent](../../../../tests/child-spawn/parent_pd.c) now sends
nonzero ignored words in the syscall registers and IPC buffer following
the timed work in ordinary child-spawn and serial RX tests. The previous
three header probes (wide opcode, wide size and mismatched label) are
joined by CLOSE messages of 0, 3, 7 and 9 words. The test requires
exactly eight reply words, matching BAD_ARG label and opcode, no
capability metadata and zero words 1 through 7. It then checks the slot
through STATUS, filling the unused request bytes with 0xa5 and requiring
the unused reply bytes to be zero. The pre-existing success marker on
older revisions does not prove these added checks. The paired timing
profile excludes this code.

|Service|Seven rejections and slot survival|UART input, overflow, recovery and frame checks|
|---|---|---|
|Ordinary|[Pass](normal-test-child-spawn.log.gz)|[Pass](normal-test-serial-rx.log.gz)|
|Register replies|[Pass](register-test-child-spawn.log.gz)|[Pass](register-test-serial-rx.log.gz)|

The [collector write fault](register-test-log-collector-fault.log.gz)
on the register service also retained the full ring after 32 drops
and returned root boot observations. These tests exercise QEMU Arm
virt with the release SDK, no physical UART.

### Negative controls

In two disposable register service builds, skipping the write of MR7
leaves requester data in the buffer. Omitting it [on rejection](rejection.patch)
produced [serial rejection residue](rejection.log.gz). Omitting it for
[a successful status](status.patch) produced [serial status residue](status.log.gz).
Both Make commands exited 2 at the intended failure, with no success
receipt for the malformed-header probe. These builds are intentionally
faulty. Neither belongs on a deployed system.

## Status dispatch experiment

The register build still constructs a full request and calls through the
handler table. The [owner check experiment](owner.patch) directly calls
a typed status function after validating the full header. The function
checks slot bounds, open state and the entire owner badge before reading
counters. All other operations retain the existing dispatch. The
[component test](owner-test.patch) compared 320 complete replies from
the baseline dispatcher with the new function, including closed and
out-of-range slots and owner IDs sharing their low 32 bits. The
[byte comparison and sanitizer run](owners.log) matched.

The [third series](owner.jsonl) used CPUs 8–11 and overlapped a gate
on CPUs 4–11. These are additional functional and timing observations
under load. Do not rank candidates by comparing these runs with
uncontended profiles.

|Boot|Individual|Batch|Combined|
|---|---:|---:|---:|
|[owner-1](owner-1.log.gz)|8.79 / -97.26|41.57 / 96.51|38.50 / 36.43|
|[owner-2](owner-2.log.gz)|-1.42 / -3.72|91.72 / 4.27|45.09 / 3.60|
|[owner-3](owner-3.log.gz)|-1.89 / -46.47|2.63 / 91.46|2.36 / 91.41|

All three boots passed protocol checks. None met all cost requirements.
For owner-2 the control median was 237,769 ticks and the traced median
2,872,789 ticks. The [replayed counts](occupancy.txt) list control,
traced and both crossing 1,562,500 ticks, first for even generations
and then odd. In owner-2, 48 of 100 controls and 53 of 100 traced
batches reached this half-period threshold. Only 13 pairs both reached
it. This split around the median makes the ratio sensitive to scheduling.
These totals do not attribute any particular stall to the release queue.

## Reproduction

Use disposable private checkouts of 49220b769c, the [paired setup](../trace-paired/README.md#procedures),
SDK v0.8.0, Cortex-A57 QEMU 10.2.1 TCG, and [qualification lock](../trace-capacity/qualification.lock)
as Cargo.lock. Set PROOF to this absolute evidence directory and use
one fresh tree per variant. [Base](base.gz) records the tracked build
sources before applying the pilot patches. Each .rc records the Make
exit status. The .sha256 companions identify the board image. The
paired verifier also checks the loader identity in each serial log.

```sh
set -eu
ulimit -c 0
unset AOS_TRACE_ICOUNT AOS_TRACE_REPLAY AOS_TRACE_BATCH AOS_SCHED_OUT AOS_SCHED_PROBE AOS_TRACE_PAIRED
git apply "$PROOF/service.patch"
case "$VARIANT" in
    service) ;;
    both) git apply "$PROOF/requester.patch" ;;
    owner) git apply "$PROOF/requester.patch"
           git apply "$PROOF/owner.patch" ;;
    *) exit 2 ;;
esac
for n in 1 2 3; do
    timeout -k 20 540 taskset -c 8-11 make test-trace-paired QEMU_TEST_TIMEOUT=300 >"$VARIANT-$n.log" 2>&1
done
```

For the component comparison apply owner-test.patch in both the base
and owner trees. Compile in each with the command below, adding
-DDIRECT in the owner tree. Redirect each binary's stdout to a file
and compare the two with cmp.

```sh
gcc -O1 -fsanitize=address,undefined -fno-sanitize-recover=all -DAGENTOS_TEST_HOST \
    -I . -idirafter kernel/agentos-root-task/include owner.c -o owner-test
```

For the [ordinary probes](probes.gz) use the base tree with only
tests/child-spawn/parent_pd.c copied from this revision. Run
`make test-child-spawn test-serial-rx QEMU_TEST_TIMEOUT=300` on CPUs
20–23. For the register variant apply just the service hunk with
`git apply --include=services/serial-mux/serial_pd.c "$PROOF/service.patch"`.
Repeat on CPUs 8–11 and run `make test-log-collector-fault QEMU_TEST_TIMEOUT=300`.
From that same register build, apply rejection.patch or status.patch
individually before `make test-child-spawn QEMU_TEST_TIMEOUT=300`
to reproduce the expected failures. Bound each invocation with
`timeout -k 20 650`.

## Regression evidence

[make test-host](host.log.gz) and [full xtask](xtask.log.gz) passed
on the [gate sources](gate-sources.gz), 499 Rust tests passed and
10 were ignored. To reconstruct that tree from 49220b769c, use the
new parent source, apply [gate-replay.patch](gate-replay.patch) to
xtask and include these fixtures. The [final sources](final-host.gz)
differ only in the test-only Rust replay module. The additional owner
and half-period checks passed in [make test-host](final-host.log.gz)
and [full xtask](final-xtask.log.gz), 500 Rust tests passed with
10 ignored. Run `cargo test --locked --offline -p xtask` or select
`--lib trace_series::calls::syscalls` for the recorded pilots.
The replay checks separate images, markers, all 27 reported timing
objects and rejection by the ordinary release parser.

[make gate QEMU_TEST_TIMEOUT=300](gate.log.gz) on the gate sources
exited 0 with 47 QEMU board passes. All three child-spawn variants
reported malformed-header denial and slot survival. The final two-guest
network check verified routing and durable reconciliation. The optional
RemoteOS SDL check skipped because remoteos-sdl was unavailable.
This gate covered the ordinary service with the strengthened child probe.
It did not run the experimental register handlers or establish cost
qualification. No physical hardware was exercised.
