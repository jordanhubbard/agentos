# Serial output buffering and direct timeouts

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Backend criteria](criteria.txt) · [Failure criteria](fault-criteria.txt)

## Direct deadline evidence

A direct deadline miss previously appeared as a generic process failure.
The paired reader now records direct_cutoff on the affected boot in
images.json, alongside its input hashes. The phase row must precede the
overrun row. Generation, traced mode, elapsed ticks, absence of direct
notification, exact checked sum, deadline, serial failure and launcher
verdict must agree. The reader checks the delivered peer and decision
prefix on direct and batch failures as well as drain failures. Missing
or inconsistent evidence cannot contribute a measurement. The boundary
indicates when expiry was first sampled. It cannot distinguish execution
time from time off CPU.

Two private Arm QEMU boots delayed real calls until the one-second
limit at 62.5 MHz. The service trial waited inside the driver after
dispatching STATUS number 132, counting the initial foreign-slot call
and both 65-call arms. The publication trial waited after the traced
append before taking the end timestamp. Both exited 2 as expected.

|Injection|Generation|Traced|Through return|After return|Total|First expired|
|---|---:|---|---:|---:|---:|---|
|[Service](service.log.gz)|2|No|62611023|52|62611075|ipc_return|
|[Publication](publication.log.gz)|3|Yes|2882341|59617714|62500055|direct_end|

The [negative replay](faults.json) shows the first three launch records
from replacing slots 1–3 of a disposable replay directory with service,
publication and ring-1 logs plus their exit codes. It failed as required.
The serial capture diagnostic was excluded. That mixed-input test
cannot qualify performance. Separately, the unmodified [30-boot
replay](../trace-intervals/series) still failed six deadlines and
passed all costs in seven boots. [Compared reports](regression.txt)
matched the earlier results.

## QEMU serial backend

The [private patch](ring.patch.gz) replaces the file chardev with an
in-memory buffer on request. At the existing 200 ms marker poll the
launcher asks QEMU for up to the full capacity via
[ringbuf-read](https://www.qemu.org/docs/master/interop/qemu-qmp-ref.html#command-ringbuf-read).
It checks the reply ID and base64 round trip, saves the received bytes
and rejects a full buffer as possibly overwritten. The private QMP
socket gives full emulator control. Keep it inside a private temporary
directory. The backend can change scheduling, including time spent in
the monitor. The ordinary launcher remains unchanged.

The [1 KiB test](tiny.log.gz) delayed the first read by three seconds.
It retained 1024 bytes and failed on saturation. Three 1 MiB trials
read 41519, 41582 and 41497 bytes with maximum chunks 6468, 7165
and 7785 respectively. A second marker check found no further bytes.
The host replay compares those counts against each framed transcript
including its final newline and verifies all seven launch identities.
The six ordinary workload runs completed but none met all costs.
Keep file capture. Ring diagnostics are excluded even if their setup
line alone is deleted.

Each row shows direct, batch and combined comparisons. Each triple
gives median rate loss and p99 increase in percent followed by whether
both were strictly below 5 and 10. Negative is better.

```text
file-1 [6.07,-24.65,false] [29.84,-35.25,false] [25.41,-13.11,false]
file-2 [-0.3,11.19,false] [21.29,18.75,false] [20.14,18.66,false]
file-3 [13.5,399.28,false] [-14.47,0.91,true] [-13.67,0.88,true]
ring-1 [1.45,-0.47,true] [5.16,2.77,false] [4.97,2.88,true]
ring-2 [16.94,1512.69,false] [0.31,-17.16,true] [0.19,3.47,true]
ring-3 [-2.79,26.8,false] [2.92,42.67,false] [1.44,42.59,false]
```

## Reproduction

Use disposable copies of a135006c with the [paired environment](../../dec24/trace-paired/README.md#procedures).
Microkit 2.3.1-agentos-e60776ac-cr2, QEMU 10.2.1 TCG, one Cortex-A57
on a shared Linux i9-14900KF. Runs can overlap independent tests.
Use the absolute evidence directory as P. Apply only one patch per
tree with gzip -dc "$P/NAME.patch.gz" | patch -p1. Run each of service
and publication separately with the first command.

```sh
timeout -k 15 540 taskset -c 16-19 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
```

With the ring patch applied on Linux, run the following in Bash.

```sh
scratch=$(mktemp -d /tmp/aos-ring.XXXXXXXX)
for id in tiny ring-1 file-1 file-2 ring-2 ring-3 file-3; do
  unset AOS_LAB_TINY AOS_LAB_SOCKET
  case "$id" in
    tiny) export AOS_LAB_TINY=1 AOS_LAB_SOCKET="$scratch/$id.sock" ;;
    ring*) export AOS_LAB_SOCKET="$scratch/$id.sock" ;;
  esac
  rc=0
  timeout -k 15 600 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300 >"$id.log" 2>&1 || rc=$?
  echo "$rc" >"$id.rc"
  if test -S "$scratch/$id.sock"; then unlink "$scratch/$id.sock"; fi
done
rmdir "$scratch"
unset AOS_LAB_TINY AOS_LAB_SOCKET
```

On this revision run cargo test --offline --locked -p xtask and
make test-host. For the archived inputs use the [series replay
commands](../trace-lifecycle/README.md#validation-commands).

The [xtask run](final-xtask.log.gz) passed 574 tests with 15 ignored.
The [host suite](final-host.log.gz) passed. No production OS image
changes or new full OS gate claim.
