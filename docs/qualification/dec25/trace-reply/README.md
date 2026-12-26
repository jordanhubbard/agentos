# Serialize declared PL011 fields and decode STATUS in place

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492).
Base 0db6885e. [Selection criteria](criteria.txt) and
[initial criteria](study/criteria.txt). QEMU 10.2.1 Arm virt,
Cortex-A57 TCG, one vCPU, release Microkit
2.3.1-agentos-e60776ac-cr2 on a shared Linux i9-14900KF host.
The emitter and requester retain the same full frame, ordinary
active scheduling contexts, authority checks and trace workload.

## Why change the driver?

The [driver](../../../../services/serial-mux/serial_pd.c) previously
packed all 48 local payload bytes for every response. It already
zero-initialized replies. The negative test deliberately dirties
byte 47 of a 20-byte STATUS reply just before serialization. This
exercises the boundary if a future handler leaves residue. It is
not evidence of a leak in unmodified boots.

The [contract](../../../../kernel/agentos-root-task/include/contracts/serial_contract.h)
now makes padding explicit. The encoder reads only the declared
0, 4, 8 or 20 bytes, writes all eight words including zero padding
and returns the label for MessageInfo. Unsupported sizes produce
INTERNAL with no data. The caller still initializes the full response.
Adding a new response shape requires updating this codec and its
size assertions. Other services still use their existing serializers.

The first encoder increased the measured STATUS instruction count.
The selected change also avoids constructing a zeroed generic request
for the one-field operation. After the same full header check, the
driver decodes the low 32 bits of MR2 and uses the same slot range,
open state, owner and STATUS handler as host dispatch. The high half
is unused request padding. No new IPC operation or capability is needed.

## Fault injection and host checks

Use independent clean build trees. For the negative run at 0db6885e
apply [before.patch.gz](study/before.patch.gz). For this revision
apply [poison.patch.gz](poison.patch.gz). Example for this revision

    gzip -dc "$evidence/poison.patch.gz" | patch -p1
    timeout -k 15 580 taskset -c 20-23 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300

The [baseline](study/before.log.gz) rejected a noncanonical STATUS.
The [first encoder](study/after.log.gz) and [selected driver](poison.log.gz)
passed despite the injected local byte. The two earlier injections
ran on CPUs 8,10,12,14. Discard injections for all further tests.

The [host test](../../../../tests/platform/test_serial_stall.c)
sweeps 51 length inputs including UINT32_MAX, 256 byte patterns each,
all eight prior registers set to ones. It checks every serialized byte,
status label and size against a byte-level oracle. Both [GCC](gcc.txt)
and [Clang](clang.txt) passed with address and undefined behavior
sanitizers. [xtask](final-xtask.log.gz) passed 589 with 15 ignored.
[Host tests](final-host.log.gz) passed.

    for cc in gcc clang; do
        "$cc" -std=c11 -Wall -Wextra -Werror -Wno-unused-function -O2 \
            -fsanitize=address,undefined -fno-sanitize-recover=all \
            -iquote kernel/agentos-root-task/include tests/platform/test_serial_stall.c -o "$work/$cc"
        timeout 15 "$work/$cc"
    done
    timeout 600 taskset -c 20-23 cargo test --offline --locked -p xtask
    timeout 600 taskset -c 20-23 make test-host QEMU_TEST_TIMEOUT=300

## Matched service paths

Follow the [observer procedure](../trace-direct/README.md) using its
count.c and launcher.patch with these [sites](study/sites.txt) and
[text hashes](study/text.sha256). Apply one study/NAME.change.gz
from 0db6885e for each name except before. Use the same build tree
for the clean build and observed repetition of each variant. Run
test-trace-paired with timeout 580 and CPUs 8,10,12,14 for before
and after, 20-23 for wide, local and raw. The study directory contains
the clean and instrumented logs, linked disassemblies and counts.
Recheck the ReplyRecv SVC following the x7 = -2 assignment against
the linked binary before using a site. The build [checks](study/plugin.txt)
pin the kernel and plugin header. The linked text matched before
and after each observed launch.

|Driver|Allowed instructions|Denied instructions|Allowed / denied observations|
|---|---:|---:|---:|
|[before, generic frame](study/before.csv.gz)|219|211|12199 / 801|
|[after, declared fields](study/after.csv.gz)|250|231|12197 / 801|
|[wide, fixed copies](study/wide.csv.gz)|233|225|12198 / 801|
|[local, separate reply](study/local.csv.gz)|258|234|12197 / 800|
|[raw, direct slot decode](study/raw.csv.gz)|108|87|12201 / 801|

Each row counts matched uninterrupted STATUS service paths between
ReplyRecv return and the next ReplyRecv trap. The plugin can inspect
guest state and influence timing. These counts exclude interrupted
paths, kernel time and requester work. They do not identify individual
clients or establish end-to-end speedup. No observer was used in the
ordinary campaigns. Study files without a variant name for host,
regression and series checks belong to the first encoder (after).

## Functional regression and cost campaigns

The first encoder [gate](study/gate.log.gz) passed 47 checks. Its gate
and injection tree had an [earlier replay reader](study/reader.diff.gz)
without IPC ceiling analysis. The first encoder's separate campaign
tree included that analysis. [All 30](study/series/timings.json)
completed, with 15 direct, 18 batch, 16 combined and ten joint cost
passes. The [replay](study/offline.log.gz) matched the failed cost
verdict. Source comparison stopped the next campaign before launch
until the reader was synchronized. Both selected-driver trees had
the current reader, contract and driver before testing.

In separate clean trees on this revision, without the plugin, run
the gate in one and the targeted tests and series in another.

    taskset -c 1,3,5,7,9,11,13,15 timeout -k 20 2400 make gate QEMU_TEST_TIMEOUT=300
    for t in test-trace-paired test-serial-rx-pressure test-child-spawn test-trace-cpu-pair; do
        timeout -k 15 580 taskset -c 8,10,12,14 make -j4 "$t" QEMU_TEST_TIMEOUT=300 || exit 1
    done
    timeout -k 30 4800 taskset -c 8,10,12,14 make qualification-trace-paired

Run the concurrent probe in a third tree.

    timeout -k 15 1250 taskset -c 16-31 make -j4 test-peer-pressure QEMU_TEST_TIMEOUT=300

The [paired launch](trace-paired.log.gz) used identical [driver text](proof.sha256)
to the raw observer. [RX pressure](serial-rx-pressure.log.gz) and
[ordinary child creation](child-spawn.log.gz) passed.
The [CPU comparison](trace-cpu-pair.log.gz) passed protocol and
missed costs. The [gate](gate.log.gz) passed 27 Arm, ten RISC-V
and ten generic x86 checks including two-guest VNET reconciliation.
[Concurrent collection](parallel.log.gz) passed [all 24](parallel.tar.gz).

The [selected campaign](series/timings.json) completed 30/30 within
deadline. Eleven direct, seventeen batch and fifteen combined samples
of 100 generations met both strict limits. Only boots 14, 19, 20, 27
and 29 met all six. The [live verdict](campaign.log.gz) and
[offline replay](offline.log.gz) failed the cost gate. All timing
and auxiliary results matched apart from replay and result metadata.
Follow [the replay procedure](../trace-pump/README.md) with evidence
pointing here or at study for the first encoder.

Both campaigns missed the requirement. The selected driver reduces
the observed service instruction count and enforces zero padding at
the output boundary. No end-to-end cost improvement can be inferred
from the runs on this shared host. The two campaigns ran at different
times under variable load. Neither hardware nor a new soak was tested.
