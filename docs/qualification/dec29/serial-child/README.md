# Bounded completion under serial pool pressure

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Base](base) · [Versions and CPU topology](versions) ·
[Parent](../../../../tests/child-spawn/parent_pd.c) ·
[Evidence reader](../../../../xtask/src/qualification/trace_rx_space.rs)

## Change

Only the [retained-context](../../dec28/trace-child-timeout/) and linked
tile paths previously polled for a missing completion. The test parent
now uses that same loop for every nonzero generation. It never relies
on the child to cooperate with cleanup. The final generation-zero
fault oracle retains its blocking wait.

The two-second clock begins after service probes and covers waiting
for a badged signal. The parent checks time even if the poll returned
a badge. On expiry it suspends the child before withdrawing its gift
mapping and deleting the child's frame cap. It skips normal result
acceptance, checks missing service caps, revokes the pool and checks
that the TCB, gift, notification and pressure allocation are gone.
The ordinary profile then reports failure. The fault profile alone
requires generation 50 to time out with no badge and the expected
poison in the withdrawn frame. Only after teardown does it report
elapsed ticks and continue.

These are trusted-parent checks. Scheduling delay can postpone the
next check. The deadline cannot interrupt a blocked serial call and
does not cap total lifecycle time. Every ordinary generation still
gets a fresh scheduling context. A series of fresh bursts can exceed
one retained context's allowance. No authority, priority, CPU budget
or service contract changed.

## Measurements

Single Cortex-A57 TCG vCPU under QEMU Arm virt with the seL4 release
kernel. The host was shared. Each run has 100 pairs of direct calls
and 100 pairs of 64-call batches at 62.5 MHz. Each batch contains
four slot denials. Both retain interleaved order, pool exhaustion,
input IRQs, overflow recovery and collector stall checks. Measurements
include guest descheduling. Each cost cell shows median throughput
loss and p99 latency increase in percent. Negative values mean less
measured latency. Costs must be strictly below 5% and 10%.

| Boot | Direct | Batch | Combined | Longest drain |
|---|---:|---:|---:|---:|
| [Ordinary](ordinary.gz) | 2.52 / −62.40 | 6.32 / 1.54 | 5.90 / 1.48 | 403.55 ms |
| [Silent 50](silent.gz) | 13.99 / 3.46 | 3.27 / −0.54 | 3.21 / −0.45 | 352.41 ms |

Both met the one-second drain requirement. Neither cleared all cost
limits. Neither is a campaign sample. These two boots do not establish
that the [earlier deadline failures](../trace-yield-window/) are fixed.
The silent child's timeout including teardown took 125,210,152 ticks
or 2.003362432 seconds. All 50 subsequent generations completed.
The separate host summary matches the guest record.

[Replay](replay.gz) pins both images, verifies the ordinary run with
the existing interleaved reader, and excludes the fault profile from
ordinary trace evidence. It checks the timeout between batches 50
and 51, the ordered RX and decision records, authority checks,
scheduling and live timing summaries. Seven altered timeout rows or
positions must fail. [Previous evidence](previous.gz) covers the
retained timeout and three earlier RX replay targets.

## Reproduce

Set MICROKIT_SDK to the release SDK listed in versions. Adapt CPU
affinity to available cores. Use the same checkout and run QEMU
commands sequentially because they share build output.

```sh
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true SEL4_SDK="$MICROKIT_SDK"
unset AOS_TRACE_BATCH AOS_SCHED_OUT AOS_SCHED_PROBE SCHED_WORK
timeout -k 10 550 taskset -c 8,10,12,14 make -j4 test-serial-rx QEMU_TEST_TIMEOUT=300
timeout -k 10 550 taskset -c 8,10,12,14 make -j4 test-serial-rx-timeout QEMU_TEST_TIMEOUT=300
make GUEST_OS=none qualification-serial-child-replay
make -k GUEST_OS=none qualification-child-timeout-replay qualification-trace-yield-window-replay \
    qualification-trace-rx-space-replay qualification-trace-rx-adjacent-replay
timeout -k 10 2250 taskset -c 8,10,12,14 make -k gate
```

## Regression gate

[Full gate](gate.gz) returned zero with 47 QEMU pass records. The host
suite included 657 passing xtask tests and 133 ignored. The silent
diagnostic and its replay ran separately. The four earlier offline
replays used CPUs 16–23 during the early part of the gate.

The gate verified child creation, withheld access, a write fault after
frame withdrawal, image refusal, capability revocation, guest network,
disk and console traffic and durable two-guest VNET reconciliation.
Its ordinary child and late-write runs lost 78.41% and 78.35% median
throughput. The gate's interleaved RX image matched the standalone
control. Its longest drain was 30,590,130 ticks (489.44 ms) and its
rate losses were 8.30%, −67.01% and −68.19% for direct, batch and
combined measurements. The p99 changes were −0.80%, −16.31% and
−15.43%. The sign change between the two runs' batch results
underscores the sensitivity to scheduling. A passing protocol gate
does not qualify the overhead target.

The [standalone native workload](native.gz) shares the newly bounded
wait. It passed four refusals and all 96 tiles across six stencil steps,
ending at checksum 944590. Reproduce with
`timeout -k 10 550 taskset -c 8,10,12,14 make -j4 qualification-cm5-native QEMU_TEST_TIMEOUT=300`.
