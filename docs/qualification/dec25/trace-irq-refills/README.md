# Malformed serial IPC under receive pressure and scheduling trials

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Receive acceptance](rx-criteria.txt) · [Scheduling criteria](criteria.txt) ·
[Follow-up criteria](combinations.txt)

## Malformed requests during the 41,608-byte test

Run `make test-serial-rx-pressure QEMU_TEST_TIMEOUT=300` with the normal
Arm SDK. One AArch64 TCG vCPU runs seL4 with the child pool exhausted.
The requester submits 13 extra STATUS calls after each generation's timed
work. It uses a valid owned slot wherever the word count allows it. It
tries message lengths 0 through 7 and 9, high bits in opcode and declared
payload size separately, a mismatched label and zero payload size.
Unused request words are filled with ones. The driver must return the
BAD_ARG label and matching word zero, zero cap metadata, and seven zero
words in an eight-word response. Bad slot replies carry a different
payload. This error check runs only in the receive pressure build.

The [ordinary run](rx.log.gz) and [IRQ-bound run](rxirq.log.gz) both
rejected 1,300 frames, accepted the ordered payloads, observed overflow
and recovery, and verified the private transfer page. Both met the
existing deadline. These runs with additional traffic are excluded from
ordinary cost qualification. A passing test does not prove that an
interrupt arrived during any particular malformed call.

In a disposable checkout run one fault at a time using the following,
where D is this directory and fault names a row below.

    gzip -dc "$D/$fault.patch.gz" | patch -p1
    timeout -k 15 540 taskset -c 24-27 make -j4 test-serial-rx-pressure QEMU_TEST_TIMEOUT=300

|Fault|Driver mutation|Observed result|
|---|---|---|
|[dirty](dirty.log.gz)|Set MR7 to one in an empty error reply|Rejected|
|[narrowop](narrowop.log.gz)|Discard high opcode bits|Rejected|
|[narrowlen](narrowlen.log.gz)|Discard high payload length bits|Rejected|
|[padded](padded.log.gz)|Allow a ninth message word|Rejected|
|[label](label.log.gz)|Replace the label with the opcode|Rejected|

All five runs ended with Make exit 2 and the requester reporting
`FAIL malformed STATUS reply residue`. This shared failure includes
unexpected successful responses. The driver mutation identifies the
fault in each experiment. No change to the deployed driver is required.

The first regression run failed because archived receive boots lacked
the new challenge. See legacy-unit, legacy-host and legacy-gate logs.
The archive test now checks the old exact receipt separately and
requires the current launcher to reject it. Replay both generations with

    cargo test --locked --offline -p xtask --lib trace_register:: -- --nocapture

Host tests flip each of 64 bits across the four metadata fields and all
eight reply words. The new Arm replay checks the actual dirty reply
failure and both current positive images. See check.log.gz.

## Scheduling experiment

Start from 03ccb847 in a disposable configured checkout. Use [the
previously recorded tools](../trace-early/tools.txt) on the same
Linux host. Apply just one patch per tree, where group is irq, sporadic
or reduced. Run each three times.

    gzip -dc "$D/$group.patch.gz" | patch -p1
    timeout -k 15 540 taskset -c 20-23 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300

The irq trial repeats [the existing IRQ binding](../trace-donor/README.md)
and retains active startup. The other two also set the seL4 sporadic
flag on the parent. The reduced variant limits the parent to two extra
refills instead of the maximum 56. Each scheduling context retains its
size, priority and 2 ms per 50 ms nominal share. The extra lab marker
identifies the root variant. The standard binding record alone cannot
distinguish these settings. No scheduling parameter changed in the
regular image. These runs check behavior under the binding. They do
not identify the paying context of every call.

For short and slot, start from the RX test revision with sporadic.patch.gz.
The additional malformed calls compile only into receive pressure.
Use CPUs 24-27 and the same paired Make command. Apply
[short.patch](../../dec24/trace-icount/short.patch) for short and emit
the lab line below immediately before the PL011 status receipt. For slot
instead apply [slot.patch.gz](../trace-register-fields/slot.patch.gz).

    [child-spawn-parent] lab short append v1

QEMU jobs shared the host with other work. Results depend on placement,
load and timing. Percentages give median rate loss and p99 latency
increase. Every cell must be strictly below 5 / 10. A negative change
means the traced arm measured faster.

|Boot|Direct|Batch|Combined|
|---|---:|---:|---:|
|irq1|2.43 / 25.39|-0.41 / 34.38|1.43 / 34.36|
|irq2|-14.90 / -99.46|-28.48 / 48.51|0.85 / 2.18|
|irq3|8.69 / 19.29|0.09 / -3.20|-0.82 / -3.16|
|sporadic1|3.92 / -0.08|0.26 / -47.89|0.06 / -30.44|
|sporadic2|10.93 / -1.15|0.60 / -27.68|0.69 / -27.58|
|sporadic3|2.77 / -90.52|0.76 / 0.67|0.65 / -30.26|
|reduced1|3.30 / -0.06|47.81 / 16.96|47.63 / 16.93|
|reduced2|5.29 / -0.12|0.92 / -12.21|1.12 / -10.05|
|reduced3|1.78 / -0.09|0.62 / 0.05|0.65 / 0.01|
|short1|4.26 / 0.39|0.55 / -33.14|1.04 / -18.65|
|short2|-5.54 / 0.71|0.53 / 15.91|0.76 / 16.45|
|short3|0.00 / -63.89|0.68 / 0.29|0.48 / -0.15|
|slot1|12.11 / -94.10|0.36 / -12.41|0.31 / -13.29|
|slot2|4.12 / -0.38|0.56 / -7.02|-0.60 / 0.71|
|slot3|-2.91 / -0.05|0.44 / 0.75|0.24 / 0.73|

For the [combined trial](joint-criteria.txt) apply both slot and short
copy patches to the sporadic image. Replace the slot marker text
`lab slot fields v1` with `lab slot and short v1`. Use CPUs 20-23.

|Boot|Direct|Batch|Combined|
|---|---:|---:|---:|
|joint1|5.28 / 7813.34|0.62 / 29.11|0.69 / 29.51|
|joint2|0.32 / 0.58|0.60 / 14.76|0.58 / 27.69|
|joint3|1.10 / 5.81|4.62 / 0.33|0.40 / -1.28|

**Keep the regular binding and writer.** All 18 boots passed the
protocol and eight met all costs. No group met the three-boot requirement
for promotion. Among the eight that met costs, every plain direct p99
and six traced direct p99s reached at least 25 ms (1,562,500 ticks).
For instance, reduced3 measured about 44.8 ms on both sides. A good
ratio can coexist with a long service delay. See [absolute measurements](metrics.jsonl)
and the peer timing lines in each log. The runs do not establish
donor exhaustion safety, recovery from a blocked reply or a performance
improvement. A new ordinary 30-boot campaign remains pending.

For the [mixed replay](mixed.json.gz) give `make qualification-trace-paired`
an AOS_TRACE_REPLAY directory with the 18 numbered log and rc pairs
in table order then [ordinary boots 19–30](../trace-status-reply/series).
Unpack each log.gz to its numbered log. All 18 lab images were excluded
and all 12 historical controls retained. The expected incomplete series
returned a Make error.

## Reproducible receive image

[Initial captures](remap.txt) from different build paths with the normal
defaults passed but the loader and system image digests differed (rx and
repeat). The signed PD binaries contain debug information. See the
[build flags](../../../../kernel/agentos-root-task/Makefile) for path mapping.
For clean1 and clean2 start with separate fresh board build directories,
the same configured SDK and the source revision containing this receipt.
In each directory run from the repository root

    AGENTOS_REMAP_PATHS=1 make -j4 test-serial-rx-pressure QEMU_TEST_TIMEOUT=300
    cd _build/qemu_virt_aarch64
    sha256sum child_spawn_parent.elf serial_pd.elf root_task.elf agentos.img

Both clean runs passed on the same Linux machine with CPU sets 20-23
and 24-27 respectively. The launcher reported the same two input digests
in [clean1](clean1.log.gz) and [clean2](clean2.log.gz). Compare the
[three ELFs and image](clean1.elf.sha256) against [build two](clean2.elf.sha256).

    loader 31c2f873a748ef6cc2937867191c9afc8ecc832fbe0c59c1d2aa5b30d3afde09
    system 91c7720fde967506cb94fd690e1dcf311f66ad0779fe4a1583bea48b2984a2af

The [source inventory](inputs.gz) lists checked Git object IDs for
selected build and source inputs. This demonstration covers the Arm
test image on this toolchain. It does not qualify installation media.

## Final regressions

The focused replay, `cargo fmt --check -p xtask`, [cargo test --locked
--offline -p xtask](unit.log.gz) (555 passed, 15 ignored),
[make test-host](host.log.gz) and [make gate](gate.log.gz) passed on
the restored driver. The gate recorded 27 Arm, 10 x86_64 and 10 RISC-V
checks, including [two-guest VNET reconciliation](vnet.tar.gz). The
extended receive pressure run is a separate Make target. These results
cover the emulator and host only.
