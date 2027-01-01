# Sporadic serial replenishment with grouped trace writes

[Issue #492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Boot order](order) · [UTC launches](launches) ·
[Lab revision](base) · [Environment](versions) · [Receipts](paired/)

## Intervention

The [previous diagnostic](../trace-status-edges/) found 405 of 415
traced 15–25 ms batch calls dominated by intervals outside the STATUS
handler. The [older sporadic trial](../../dec24/trace-calls/) used a
50 ms serial period and missed all three screens. Here we test whether
changing how the service handles an unblock helps with the shorter
period and paired collector writes. There is no observer plugin in
these boots.

The [control](../trace-serial20/trial.patch.gz) and [trial](trial.patch.gz)
both use three independent active MCS contexts. Requester, serial and
collector respectively have 4000/100000, 800/20000 and 2000/50000 µs,
nominally 4% each. Each has 56 extra refills. Priorities stay 150/225/235.
The trial sets seL4_SchedContext_Sporadic on serial only. The root checks
configuration arguments after binding before reporting flags 0/1/0.
The control reports 0/0/0. These are configuration receipts.

In pinned seL4 e60776ac, [endpoint delivery](https://github.com/seL4/seL4/blob/e60776acc31097ca063806c257f07a3ec05eacf8/src/object/endpoint.c#L110)
can invoke [refill_unblock_check](https://github.com/seL4/seL4/blob/e60776acc31097ca063806c257f07a3ec05eacf8/src/kernel/sporadic.c#L357)
for a separate sporadic destination. When ready it moves the head time
to now, requests timer reprogramming and merges overlapping head refills.
The flag also affects other unblock paths. We did not measure actual
refill queues or infer that any specific latency came from this code.

One Arm virt TCG vCPU runs both arms under exhausted private memory
pools, alternating order over 100 generations. Each arm has one direct
call and 64 batch decisions including four denials. A single wake
covers two records. The one-second deadline includes intervening plain
work through drain. Guest counter time includes scheduling and host delay.

## Reproduction

Use the [private setup](../trace-asymmetric/#reproduction) with the lab
at base and e set to the absolute path of this directory. Build in the
lab only. Use a new directory d with an empty paired subdirectory.
The launch records are an ordered operator log, without attestation.

```sh
set -eu
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true SEL4_SDK="$MICROKIT_SDK"
cp "$e/order" "$d/order"
(
    cd "$lab"
    test "$(git rev-parse HEAD)" = "$(cat "$e/base")"
    test -z "$(git status --porcelain)"
    for n in $(cat "$d/order"); do
        f="$d/paired/$n"
        patch="$e/trial.patch.gz"
        target=test-trace-paired
        case "$n" in
            serial20-*) patch="$e/../trace-serial20/trial.patch.gz" ;;
            rx) target=test-serial-rx-pressure ;;
            restored) patch="" ;;
        esac
        if test -n "$patch"; then gzip -dc "$patch" | git apply -; fi
        date -u +"$n %FT%TZ" >>"$d/launches"
        rc=0
        timeout -k 10 580 taskset -c 8,10,12,14 make -j4 "$target" QEMU_TEST_TIMEOUT=300 >"$f.log" 2>&1 || rc=$?
        echo "$rc" >"$f.rc"
        gzip -n "$f.log"
        if test "$rc" = 0; then
            sha256sum _build/qemu_virt_aarch64/agentos.img >"$f.sha256"
            sha256sum _build/qemu_virt_aarch64/{child_spawn_parent,log_drain,serial_pd}.elf >"$f.elf"
        fi
        if test -n "$patch"; then gzip -dc "$patch" | git apply -R -; fi
        test -z "$(git status --porcelain)"
    done
)
make GUEST_OS=none qualification-trace-unblock-replay SCHED_WORK="$d"
make GUEST_OS=none qualification-trace-unblock-screen SCHED_WORK="$d"
```

If interrupted, reverse the current patch before reusing the lab.
For archived tests omit SCHED_WORK. Screen evaluates the original
unrounded six limits separately from archive validity.

## Ordinary results

Median rate loss / p99 latency increase in percent versus each boot's
own plain arm. Each must be strictly below 5 / 10. Drain maxima use
62.5 MHz guest ticks and include descheduling.

| Profile | Direct | Batch | Combined | Max drain ms |
|---|---:|---:|---:|---:|
| serial20-1 | −1.89 / 12.41 | 7.73 / 55.95 | 6.21 / 55.80 | 483.94 |
| serial20-2 | 14.04 / 4.39 | 1.93 / 19.55 | 4.08 / 19.48 | 459.42 |
| serial20-3 | 6.72 / 5.88 | 42.20 / −31.73 | 42.50 / −35.84 | 483.27 |
| unblock-1 | 1.77 / 4.01 | 3.12 / 43.72 | 3.01 / 43.67 | 622.87 |
| unblock-2 | 6.93 / 9.45 | 3.56 / 38.97 | 3.93 / 38.93 | 399.76 |
| unblock-3 | 14.17 / 7.79 | 9.02 / 29.95 | 10.16 / 29.43 | 478.65 |

All six passed the protocol. The requester, serial service and collector
ELFs match across all six. The new policy passed direct p99 in each
trial. It missed batch and combined p99 every time. The first trial's
direct and batch medians alone would have given a misleading verdict.

## Repeatability and validation

As a secondary diagnostic after the first miss, the reader compares
the plain arms of every pair of boots in both directions within each
profile. It uses the same rank calculations, including generation-wise
sums before sorting. Across those six directed comparisons, serial20
plain versus plain was inside all limits 0/6 times, unblock 3/6 times.
Plain batch p99 changes range from −31.61% to +46.21% on the control
and −27.67% to +38.25% on the trial. The directions are dependent.
These are cross-boot comparisons of the untraced arm within a paired
workload, so they include prior trace activity and scheduling variation.
They cannot establish causation or excuse any within-boot miss.

[Replay](replay.gz) passed, including RX checkpoints and stock
restoration. [Screen](screen.gz) returned Make status 2 with 0/3
in both profiles. Keep stock. To distinguish blocking from vCPU
preemption, correlate scheduler release events with individual IPC
boundaries before trying another period. Do not promote this patch
or count these boots toward the 30-boot gate.

The [unit tests](units.gz) cover role-specific refill flags, directional
comparisons, exact p99 boundary and exclusion of traced samples from
the secondary metric. Both private images are excluded after relabelling
([ordinary](guard.gz), [RX](aux.gz)). The [host suite](host.gz) passed
694 focused tests with 183 ignored. The separate replay explicitly ran
the ignored reader. [Regressions](regress.gz) covered serial20,
status-edges and deep-group before final RX pin registration.

Four separate changes to copies of the archive returned Make status 2.
The [first launch label](order-fault.gz) was replaced by serial20-1.
The [serial ELF](elf-fault.gz) digest in unblock-1.elf had its first
digit changed. The [older serial20-1 log](prior-fault.gz) retained
the correct image but duplicated a prior series. Moving the [sporadic
flag](flags-fault.gz) to the requester violated the schedule check.

```sh
unset SCHED_WORK
cargo test --locked --offline -p xtask --lib unblock::
cargo test --locked --offline -p xtask --lib exchanged_endpoint_periods
cargo test --locked --offline -p xtask --lib private_period_image
make GUEST_OS=none qualification-trace-serial20-replay qualification-trace-status-edges-replay qualification-trace-deep-group-replay
make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
```

No production OS change, fresh OS gate, physical test or formal
assurance claim.
