# Bounded service between log producers

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Collector](../../../../services/log-drain/log_drain.c)

## Result and scope

On Arm QEMU, the quiet command console's record appeared after 18
operator records in the [synchronized control](control.serial.gz).
With four records per turn it appeared after the loss notice, two short
records and one maximum-length record in [boot 1](fair1.serial.gz),
[boot 2](fair2.serial.gz) and [boot 3](fair3.serial.gz). All three
images had [the same SHA-256](fair1.sha256). Four is an initial service
quantum. It accommodates a loss notice and three lines while bounding
work before visiting other ready slots. There is no optimality claim.

Both PDs wrote their own mapped rings. The test-only barrier delays
the first scan until the operator reports overflow and CC has data.
Each producer signals normally. The collector uses the same scan
as production after that barrier. The reader requires the exact
attributed peer position and checks all 15 bulk records, the clean
line after the ambiguous suffix, recovery from serial failure and
legacy IPC denial. See [reader](../../../../xtask/src/log_recovery.rs).
The control used the same tests with the collector from c680a1c6
plus only [the barrier](control.patch.gz). Its Make failure is expected.

The first exploratory test withheld the operator's final signal, but
earlier signals could run the collector before CC wrote. Both versions
served all 15 bulk lines first ([old](before.serial.gz), [new](after.serial.gz)).
That experiment could not distinguish a late arrival from waiting behind
a flood. The [first synchronized run](sync.serial.gz) motivated checking
the exact position including both short lines in the final reader.

Per scan the collector holds one private cursor per slot, validates
both bounds, then services only that snapshot. Resuming a slot needs no
new wake. The collector advances the shared tail once on completion,
so another producer's traffic can extend a full ring's backpressure.
A producer can still falsify its contents and loss count. An append
after a slot's snapshot can wait for the next scan. Dispatch order
does not bound wall time, serial failure, CPU interference or delivery.
No grant, IRQ, IPC layout, scheduling or retention policy changed.

## Reproduction

Use the [Arm setup](../trace-collector/README.md#setup) with
[these versions](tools.txt). Tests used private build copies matching
the [source object list](source.gz) for C, Rust, assembly, headers,
Makefiles, linker scripts and TOML. Use these identities in preference
to the older scratch Git metadata. Build copies used separate CPU sets
on the same host. The pressure trials overlap other QEMU tests.
Each named log has a corresponding .rc file. Zero means success.

```sh
taskset -c 4-15 make test-host
taskset -c 16-19 cargo test --locked --offline -p xtask
for t in test-log-fairness test-log-fairness test-log-fairness test-log-rings \
         test-log-collector-fault test-log-isolation \
         test-trace-paired test-trace-paired test-trace-paired
do
    timeout -k 15 540 taskset -c 24-27 make -j4 "$t" QEMU_TEST_TIMEOUT=300
done
timeout -k 20 1800 taskset -c 4-15 make gate
```

For the control use a disposable copy of this revision and run

```sh
git show c680a1c6:services/log-drain/log_drain.c >services/log-drain/log_drain.c
gzip -dc docs/qualification/dec25/trace-fair/control.patch.gz | git apply
make test-log-fairness QEMU_TEST_TIMEOUT=300
```

The nine-line host test failed on the [old collector](host-before.txt)
and [passed after the change](host-after.txt). The [host suite](host.log.gz)
passed. [Rust](unit.log.gz) passed 549 tests with 15 ignored.
The ordinary [ring](rings.log.gz), [fault](fault.log.gz) and
[three isolation](isolation.log.gz) checks passed separately without
the barrier. The fault test retained the full ring over 32 drops.

[Cursor stress](cursors.c) checked every starting position with
4079 newlines, an invalid head rewrite between turns and an append
that must remain pending for a later scan. The first fixture omitted
the ring magic. Both compilers correctly rejected it before draining
(see invalid-*). After initializing the magic, [Clang](clang-cursors.log.gz)
and [GCC](gcc-cursors.log.gz) passed under address and undefined
behavior sanitizers.

```sh
for compiler in clang gcc
do
    "$compiler" -O2 -g -fsanitize=address,undefined -fno-sanitize-recover=all \
        -DAGENTOS_TEST_HOST -iquote kernel/agentos-root-task/include \
        -I platform/include -pthread -fno-strict-aliasing \
        docs/qualification/dec25/trace-fair/cursors.c tests/platform/log_serial_driver.c \
        -o /tmp/agentos-cursor-test
    timeout 180 /tmp/agentos-cursor-test
done
```

## Paired timing

All three ordinary paired pilots completed the protocol and one-second
checks on the [same image](cost1.sha256). Only boot 2 met every cost
target. Each entry is median rate loss / p99 increase in percent.
Negative values mean traced was faster in that sample. The limits
are strictly below 5% and 10%, respectively.

|Boot|Direct|Batch|Combined|
|---|---:|---:|---:|
|[1](cost1.log.gz)|4.40 / −92.69|3.96 / 74.25|4.11 / 97.00|
|[2](cost2.log.gz)|−2.47 / −73.49|0.76 / −10.72|0.76 / −10.89|
|[3](cost3.log.gz)|−3.09 / 2.94|2.49 / 13.81|1.98 / 13.86|

The paired test normally publishes two records in the measured
window, so it can miss p99 even with no competing full ring.
The largest observed drain interval was 37907503 ticks at 62.5 MHz
(606.52 ms). No aggregate or causal claim follows from these pilots.
The 30-boot cost qualification remains open.

## Regression gate

[make gate](gate.log.gz) exited zero with 47 board PASS records across
Arm, x86 and RISC-V. [Two-guest VNET evidence](vnet.tar.gz) includes
routing, restored spoof denial and durable reconciliation. The gate
does not require #492 timing acceptance or physical devices.
