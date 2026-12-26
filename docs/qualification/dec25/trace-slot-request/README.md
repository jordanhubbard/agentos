# Full-width serial STATUS request encoding

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492)
· [Criteria](criteria.txt) · [Second implementation](words.txt)
· [Fault protocol](fault.txt) · [Series](series.txt)

## Request contract and regression

The [pressure requester](../../../../tests/child-spawn/parent_pd.c)
previously passed a generic message to the eight-word codec. That
packer reads all 48 bytes of inline data, including 44 bytes outside
the STATUS argument. Normal STATUS requests already initialize the
message. No disclosure in a normal boot was observed.

The [typed encoder](../../../../kernel/agentos-root-task/include/contracts/serial_status_frame.h)
writes the same opcode, length four and zero-extended slot to MR0–2,
then clears MR3–7. It writes the SDK IPC buffer before the same
seL4_Call on both arms. Volatile word stores control code generation,
without providing synchronization. The service, capability checks,
reply validation, raw malformed calls, scheduling and deadlines are
unchanged. This change applies to the child-spawn requester only.

The [host test](../../../../tests/platform/test_serial_stall.c) starts
with eight all-ones words, tests every individual slot bit and UINT32_MAX,
and checks every returned word. The [QEMU injection](fault.patch.gz)
fills request bytes 4–47 with 0xa5 after initialization. On the receiving
side of the actual IPC, a diagnostic guard responds to any nonzero
STATUS padding with a deliberately invalid reply shape. The
[original build](old-fault.log.gz) detected that reply and failed as
expected. The [final encoder](words-fault.log.gz) completed 100
generations with the guard. The guard and injection were removed before
ordinary testing. Production service admission is unchanged.

## Object comparison

For the [original](old.asm.gz), [staged](new.asm.gz) and
[direct word](words.asm.gz) paired objects, count instructions from
status_call entry through the first svc inclusive. The original has
17 plus 109 in the called _sel4_msg_to_mrs through ret, 126 total.
The staged array takes 45 including vector spills. The final version
takes 34 with five direct zero stores starting at 0x598c. These are
straight-line instruction counts for these objects, excluding kernel,
reply, interrupts and scheduling. They do not establish a speedup in
elapsed guest time. The final version is retained for payload hygiene
and lower encoding work.

## Reproduce

Use [the previous environment](../trace-status-owner/README.md) on
a shared i9-14900KF Linux host, QEMU 10.2.1 Arm virt, one Cortex-A57
TCG vCPU and SDK 2.3.1-agentos-e60776ac-cr2. Use separate working
trees. Old is 157c98a0, new is the same revision with staged.patch.gz
applied, words is this revision. Run old-1, new-1, new-2, old-2, old-3,
new-3 and new-rx, then words-1 through words-3 and words-rx. In
separate disposable copies of old and words apply fault.patch.gz and
run test-trace-paired once each. Host work and the ordinary gate
overlapped some pilots. Set evidence to the absolute report directory.

    gzip -dc "$evidence/$patch.patch.gz" | patch -p1
    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
    llvm-objdump -dr _build/qemu_virt_aarch64/child_spawn_parent.o
    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-serial-rx-pressure QEMU_TEST_TIMEOUT=300

All nine ordinary pilots passed the protocol. None met all six limits.
Both [staged RX](new-rx.log.gz) and [final RX](words-rx.log.gz)
passed. Each cell shows median rate loss / p99 increase in percent.
Negative values indicate improvement. [Unrounded metrics](data.jsonl).

|Pilot|Direct|Batch|Combined|
|---|---:|---:|---:|
|[old-1](old-1.log.gz)|7.32 / -5.83|0.76 / 32.38|0.76 / 31.22|
|[old-2](old-2.log.gz)|-8.55 / 25.22|2.24 / 30.13|2.49 / 30.25|
|[old-3](old-3.log.gz)|-5.12 / 26.16|1.13 / -1.28|1.79 / -3.19|
|[new-1](new-1.log.gz)|10.46 / 43.21|17.67 / -22.92|27.06 / -21.86|
|[new-2](new-2.log.gz)|10.41 / 5394.66|15.43 / 3.7|25.25 / 3.59|
|[new-3](new-3.log.gz)|8.34 / 0.07|-91.26 / -1.44|-30.42 / -1.6|
|[words-1](words-1.log.gz)|9.51 / 1.18|56.96 / 3.68|71.18 / 3.7|
|[words-2](words-2.log.gz)|2 / 1013.7|42.64 / 28.03|42.71 / 27.9|
|[words-3](words-3.log.gz)|7.02 / -60.21|-119.26 / 8|4.02 / 7.42|

## Final checks

The [host suite](host.log.gz) passed. Run the gate and campaign in
separate configured trees with ordinary settings and no replay environment.

    make test-host QEMU_TEST_TIMEOUT=300
    taskset -c 1,3,5,7,9,11,13,15 timeout -k 20 2400 make gate QEMU_TEST_TIMEOUT=300
    timeout -k 30 4800 taskset -c 8,10,12,14 make qualification-trace-paired

[Campaign](campaign.log.gz) returned 2 for M3 cost. [All 30 boots](series/timings.json)
passed the protocol and deadlines. Seven passed direct, 12 batch and
14 combined. Only boots 12, 27 and 28 met every limit. The [previous
series](../trace-status-owner/README.md) had two joint passes but more
direct passes. There is no evidence of a reliable end-to-end improvement.

[Before publication](series/before-publication.json) the first direct
call had higher median elapsed IPC ticks than the second in all 30
boots. Grouping instead by tracing label, the IPC intervals alone
crossed at least one limit in 15 of the 23 direct misses. All elapsed
ticks include interruptions. Position is coupled to generation parity.
These results cannot identify a host or guest cause.

[Replay](offline.log.gz) reproduced the cost failure. All diagnostic
JSON matched byte for byte, except timing JSON which matched after
excluding the replay flag and result metadata which varies. To replay,
use this report directory as evidence.

    work=$(mktemp -d)
    for i in $(seq 1 30); do
        gzip -dc "$evidence/series/$i.log.gz" > "$work/$i.log"
        cp "$evidence/series/$i.rc" "$work/"
    done
    AOS_TRACE_REPLAY="$work" make qualification-trace-paired

The [full gate](gate.log.gz) passed 27 Arm virt, ten RISC-V virt
and ten x86_64_generic checks including two-guest routing and durable
reconciliation. This is emulator evidence only.
