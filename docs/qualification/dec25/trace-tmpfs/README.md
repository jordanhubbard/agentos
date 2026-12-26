# Serial capture under trace pressure

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Storage criteria](criteria.txt) · [Fault follow-up](stream.txt) ·
[Campaign criteria](series.txt)

## Storage comparison before the launch change

Use 3a42a74d with the [same setup](../trace-one-pass/README.md).
QEMU 10.2.1 Arm virt with a Cortex-A57 TCG vCPU, release SDK
2.3.1-agentos-e60776ac-cr2 on shared Linux x86-64, i9-14900KF.
In the same tree run disk-1, ram-1, ram-2, disk-2, disk-3, ram-3.
Set parent to a local ext4 directory or /dev/shm (tmpfs) respectively.

    export AGENTOS_TMP_DIR=$(mktemp -d "$parent/agentos.XXXXXXXX")
    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300

Copy the serial file before removing the private directory and its socket.
The first tmpfs cleanup encountered a leftover socket after QEMU exited.
Remove that socket too. No boot was repeated. The .fs files give stat -f
output. Linux reports ext2/ext3 for the shared magic used by ext4,
confirmed here with findmnt. The .serial.gz files preserve raw bytes.

[All six boots](data.jsonl) used the same image hashes and passed the
protocol. None passed all costs. Changing storage alone did not resolve
the misses. Rate loss / p99 increase in percent, negative for improvements.

|Boot|Direct|Batch|Combined|
|---|---:|---:|---:|
|[disk-1](disk-1.log.gz)|25.35 / 6.84|0.46 / 2.55|1.48 / 2.61|
|[disk-2](disk-2.log.gz)|5.01 / -4.82|6.89 / -0.51|27.16 / -0.52|
|[disk-3](disk-3.log.gz)|4.84 / 273.19|-0.5 / -19.01|-0.5 / -18.99|
|[ram-1](ram-1.log.gz)|-21.98 / 7.21|4.12 / 49.65|3.61 / 49.58|
|[ram-2](ram-2.log.gz)|4.9 / 1096.71|1.88 / 56.79|2.71 / 56.78|
|[ram-3](ram-3.log.gz)|12.98 / -1.58|0.3 / 23.88|0.3 / 24.01|

## Bound the stream

The [launcher](../../../../xtask/src/cmd_test.rs) previously wrote
ordinary serial output directly to a regular file and read to EOF at
each poll. The 8 MiB replay limit on the entire build log applied only
after the live run. The [first attempt](process/limit.log.gz) set
RLIMIT_FSIZE to 8192 in the QEMU process. It died with SIGXFSZ before
producing any serial bytes. The cause of that earlier write was not
isolated. The process-wide limit was discarded.

Standalone Arm child probes now use a private PL011 socket including
ordinary, paired, CPU comparison and parallel pressure launches. Only
RX tests send bytes back. The [capture worker](../../../../xtask/src/trace_capture.rs)
copies at most 1 MiB to the serial file. Even an exact fill is a failure
because the next byte may have been dropped. Polling accounts for the
previous offset. The live and final readers also check the bound. The
worker result is joined before accepting completion. The serial capture
can contain sensitive data. The private socket and temporary file do
not authenticate producer messages. This cap does not restrict QEMU
stderr, build output, unrelated guest media or aggregate disk use.

The socket changes host I/O behavior. The guest binary, clock, service
calls and cost limits remain the same. A [versioned receipt](../../../../xtask/src/trace_image.rs)
distinguishes these launches from older file-backed runs. A [replay](legacy.log.gz)
of the previous 30 boots preserved their diagnostics and timings apart
from replay and result metadata. In a [negative replay](mixed.log.gz)
replace boot 1 with trace-paired.log.gz and its status. All 30 transcripts
remained functional with identical loader and image hashes, but the
reader rejected inconsistent launch identities. The receipt detects
accidental mixing. It cannot protect against a dishonest host.

For the [stream fault](stream-limit.log.gz), change only LIMIT in
xtask/src/trace_capture.rs to 8192 in a disposable tree and run the
paired target. The test retained the [8,192-byte prefix](stream-limit.serial.gz)
and returned 2. This trial preceded versioning of the transport receipt.
Restore the 1 MiB limit before running ordinary tests.

## Reproduction with bounded capture

Use the same host and board setup. Unset AGENTOS_TMP_DIR,
AOS_TRACE_REPLAY and AOS_TRACE_BATCH. Run the following in one tree.

    for t in test-trace-paired test-serial-rx-pressure test-child-spawn test-trace-cpu-pair; do
        timeout -k 15 580 taskset -c 8,10,12,14 make -j4 "$t" QEMU_TEST_TIMEOUT=300 || exit 1
    done
    timeout -k 30 4800 taskset -c 8,10,12,14 make qualification-trace-paired

Run these checks concurrently in a second tree on the same host.

    timeout 600 taskset -c 20-23 cargo test --offline --locked -p xtask
    timeout 600 taskset -c 20-23 make test-host QEMU_TEST_TIMEOUT=300
    taskset -c 1,3,5,7,9,11,13,15 timeout -k 20 2400 make gate QEMU_TEST_TIMEOUT=300

[Paired](trace-paired.log.gz), [RX](serial-rx-pressure.log.gz),
[child](child-spawn.log.gz) and [CPU comparison](cpu.log.gz) passed
the functional assertions. The CPU comparison missed costs.
An initial [test compile](test-import.log.gz) failed on the module path
for the limit constant. After the test fix [Cargo](final-xtask.log.gz)
passed 585 tests with 15 ignored and [host checks](final-host.log.gz)
passed.

[All 30 bounded boots](series/timings.json) completed within deadline
with matching [transport and image receipts](series/images.json).
Direct passed in 13, batch in 18 and combined in 18. Only boots 4,
5, 14, 15, 17, 25, 26, 27 and 28 met every cost limit. The [campaign](campaign.log.gz)
exited 2. The previous campaign had two joint passes. Shared host activity
and timing variation prevent assigning the difference to transport alone.
The [pre-publication comparison](series/before-publication.json) still
shows a higher first-position median in every boot.

[Offline replay](offline.log.gz) reproduced the cost failure, timing
data except the replay flag and all existing diagnostic JSON, excluding
elapsed result metadata. To reproduce, set evidence to this directory.

    work=$(mktemp -d)
    for i in $(seq 1 30); do
        gzip -dc "$evidence/series/$i.log.gz" > "$work/$i.log"
        cp "$evidence/series/$i.rc" "$work/"
    done
    AOS_TRACE_REPLAY="$work" make qualification-trace-paired

For legacy replay use ../trace-one-pass/series instead. To check rejection
of the mixed series, replace the first entry in that legacy copy.

    gzip -dc "$evidence/trace-paired.log.gz" > "$work/1.log"
    cp "$evidence/trace-paired.rc" "$work/1.rc"
    AOS_TRACE_REPLAY="$work" make qualification-trace-paired

The [parallel pressure run](parallel.log.gz) passed three waves of
eight boards. The [report and 24 logs](parallel.tar.gz) record stable
images, the short scheduling profile and one serial file per launch.
Reproduce with the following command.

    timeout -k 15 1250 taskset -c 16-31 make -j4 test-peer-pressure QEMU_TEST_TIMEOUT=300

The [regression gate](gate.log.gz) passed 27 Arm virt, ten RISC-V virt
and ten x86_64_generic checks, including two-guest VNET routing and
durable reconciliation. No physical test ran.
