# An unanswered Arm request at cold restart

[Criteria](criteria.txt) · [USB restart setup](../usb-restart/) ·
[Issue 468](https://github.com/jordanhubbard/agentos/issues/468) ·
[Lab reader](../../../../xtask/tests/management/reboot/queue.rs)

## Two distinct outcomes

[log4](log4/result.json) failed without an intentional missing reply.
The Arm QEMU control receive queue was [empty](log4/queue-before.json)
before dispatch. While stopped it contained the [exact eight bytes](log4/queue-alarm.json)
of STATUS 14. After resume and a [timed-out read](log4/late-read.json)
the queue was [empty](log4/queue-after.json) again. The [transmit log](log4/control.tx)
matched all 585 bytes of the preceding 15 replies and had **zero** bytes
of the expected final 39. The [manager](log4/port-after.stats) recorded
240 bytes sent, 1131 received, zero discarded and an armed guard.
The failure is consistent with loss or delay after socket dequeue and
before a logged reply. It cannot distinguish internal QEMU buffering,
UART ingestion, target execution or scheduling. It does not explain all
previous zero-byte reads. Sampling ends without retrying the request.

The [deliberate fence test](fence/result.json) holds the restarted
Arm target stopped instead. The identical eight bytes remained queued
from [helper alarm](fence/arm-runtime-restart/queue-alarm.json) through
[reader timeout](fence/arm-runtime-restart/queue-fenced.json). The
manager refused a second helper while its guard remained armed. The
test closed the observation descriptor and [killed and reaped](fence/arm-runtime-restart/target.exit)
that specific child with SIGKILL. The typed Fence mode is exclusive to
this test's first manager. A missing reply fails ordinary scenarios
and the replacement manager must deliver its exact reply.

After loss of both managers, both targets cold-booted from the same
[USB output files](fence/disk-identity.jsonl) with fresh service keys.
[Old boots and duplicate requests](fence/challenges.jsonl) were denied.
PC99 executed 32 calls in each generation. Arm progress counters moved
376 to 9087 and 416 to 9154. The [six journal records](fence/restart/inventory.json)
include two still unresolved reservations and four completed jobs.
The standalone diagnostic STATUS is outside this placement journal.
The integration took 101.44 seconds including installation and faults.
It tests explicit process fencing and new jobs on one host. No automatic
recovery, continuation of running work, distributed fencing, hardware
or power-loss result follows.

## Observation and coverage

The opt-in Linux test opens a pidfd for its own stopped, unreaped
child and duplicates socket descriptors only to locate a unique Unix
peer named control. It uses FIONREAD and a nonblocking nine-byte MSG_PEEK
on that socket. It never consumes input, writes to the socket or changes
shared descriptor flags. The observations are separate samples. The
duplicate can affect lifetime until closed. This requires host permission
to inspect the child. No capability is granted to a guest. No manager,
kernel, board or installer image code changed.

The pilot and set1 through set4 passed. With [transmit logging](../late-tx/),
log1 through log3 passed and log4 failed. Two four-run [PL011 groups](../late-uart/)
all passed, with eight pushes, eight reads and 39 writes per final
exchange. Instrumentation can alter timing. No UART trace exists for log4.
[Replay](replay.gz) checks these outcomes, rejects a substituted request
even with repaired XOR, binds queue samples to the same fd and PID,
and verifies the controlled kill and journal checks. Offline logs cannot
prove that a process ran. The first ordinary [USB restart](normal/result.json)
also failed with zero bytes before replacement. It had no queue or
transmit logging. A [repeat](repeat/result.json) on the same CPU set passed
in 100.64 seconds. The original failure remains unresolved.

## Reproduce

Use the [counter prerequisites](../arm-port-counters/#reproduce),
including the USB inputs, and [version pins](versions). Use separate
private output directories. Leave AOS_LATE_TX, AOS_LATE_UART,
AOS_QUEUE_AUDIT and AOS_PORT_AUDIT unset except as shown.

    umask 077
    work=$(mktemp -d)
    AOS_QUEUE_AUDIT=1 MGMT_RESULT="$work/pilot" make GUEST_OS=none test-arm-port-audit
    AOS_QUEUE_AUDIT=1 AOS_LATE_TX=1 MGMT_RESULT="$work/log" make GUEST_OS=none test-arm-port-audit
    AOS_QUEUE_AUDIT=1 AOS_LATE_UART=1 MGMT_RESULT="$work/uart" make GUEST_OS=none test-arm-port-audit
    MGMT_RESULT="$work/fence" taskset -c 8,10,12,14 make GUEST_OS=none test-usb-placement-fence
    MGMT_RESULT="$work/normal" taskset -c 0,2,4,6 make GUEST_OS=none test-usb-placement-restart
    make GUEST_OS=none test-usb-placement-replay
    cargo test --locked --offline -p xtask --test management
    make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

Each four-run group launched concurrently with fresh output paths.
Other work overlapped on the host. Inspect each exit and result.json
separately. Treat archives as data with potential terminal controls.
[Host](host.gz) passed 718 library tests with 195 ignored. [Management](unit.gz)
passed 21 with 27 ignored by default. The live jobs ran separately.
