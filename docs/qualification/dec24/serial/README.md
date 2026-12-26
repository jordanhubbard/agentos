# Serial peer deadline diagnosis (#489)

The [miss](deadline.txt) was a real untraced generation 1 request.
63,029,557 of 63,029,630 ticks elapsed inside the serial IPC interval.
Trace publication cannot explain this miss. In default run 2 the traced
peak instead spent 61,961,122 ticks between publishing and returning from
notification. Timing only successful calls or only the ring write would
miss the problem.

[Guest code](../../../../tests/child-spawn/parent_pd.c) records the slowest
sample per mode after all generations, or the offending sample immediately
on failure. Each `peer-phases` row contains generation, traced bit, ticks
through IPC return, ticks validating and optionally publishing, then ticks
through notification return (zero for plain). The [reader](../../../../xtask/src/cmd_test.rs)
checks identity, sum and maximum against the ordered 100 pairs. Counters
include preemption, replenishment and host delays. Added counter reads
change the measured work. Compare within this build only.

## Reproduction

Use the [lab setup](../../runbook.md), [file hashes](sources.sha256),
QEMU 10.2.1 TCG, virt Cortex-A57, 1 vCPU, 2 GiB and seL4 MCS.
Run sequentially in a clean build directory.

```sh
sha256sum -c docs/qualification/dec24/serial/sources.sha256
cargo test --locked --offline -p xtask
make test-host policy-check
make test-child-spawn QEMU_TEST_TIMEOUT=300
make test-trace-batch QEMU_TEST_TIMEOUT=300
make gate
```

For the diagnostic pressure trials rebuild the first child test in
disposable checkouts. In [main.c](../../../../kernel/agentos-root-task/src/main.c)
immediately after initializing sc_period to PD_DEFAULT_SC_PERIOD_US,
apply the table only to name_eq(pd->name, "child_spawn_parent") and/or
pd->self_svc_id == SVC_ID_SERIAL. Set sc_budget and sc_period in
microseconds. Leave log drain and all other services unchanged.
No scheduler override ships in this change.

Replay each resulting loader.elf and agentos.img eight times concurrently
from their directory. Give each emulator a unique private temporary
directory D, an isolated user network and a separate log. Stop each on
the expected withheld-page fault marker, parent failure or 150 seconds,
then wait for exit. Use an equivalent four logical CPU set if needed.

```sh
taskset -c 24-27 qemu-system-aarch64 \
  -machine virt,virtualization=on,highmem=off,secure=off -cpu cortex-a57 \
  -m 2G -smp 1 -display none -monitor none -serial "file:$D/serial.log" \
  -global virtio-mmio.force-legacy=off \
  -chardev "socket,id=cc_pd_char,path=$D/cc.sock,server=on,wait=off" \
  -device virtio-serial-device,bus=virtio-mmio-bus.2,id=vser0 \
  -device virtserialport,bus=vser0.0,chardev=cc_pd_char,name=cc.0,nr=1 \
  -device loader,file=loader.elf,cpu-num=0 \
  -device loader,file=agentos.img,addr=0x48000000 \
  -device virtio-net-device,netdev=net0,bus=virtio-mmio-bus.16,mac=02:00:00:00:00:01,ctrl_vq=off,mq=off \
  -netdev user,id=net0
```

## Results

[Peak rows, failures and image hashes](pressure.txt) from the replays.
Each completed boot executed 100 pairs. Failure stops the series, so
the failed run contributed just its failing row to these maxima.
Times are rounded milliseconds at 62.5 MHz. The eight-instance groups
overlapped in part and host activity varied. This was a stress test
without a controlled host scheduling bound.

|Group|Parent budget/period (ms)|Serial budget/period (ms)|Final markers|Plain max|Traced max|
|---|---:|---:|---:|---:|---:|
|diag489|10/1000|10/1000|7/8|1008.47|994.52|
|half489|10/500|10/1000|8/8|991.65|990.94|
|both489|10/500|10/500|8/8|491.93|510.55|
|equal489|5/500|5/500|8/8|498.32|499.52|

Changing the caller alone left near-second IPC waits. Changing both
periods moved the long waits toward half a second even at the original
one percent shares. In equal489 run 8, 30,977,938 ticks elapsed during
validation and publication, before notification. The pattern across
phases implicates scheduling. See [seL4 MCS scheduling contexts](https://docs.sel4.systems/Tutorials/mcs.html)
and the [pinned refill implementation](https://github.com/seL4/seL4/blob/e60776acc31097ca063806c257f07a3ec05eacf8/src/kernel/sporadic.c).
No kernel refill event was sampled. We cannot attribute every historical
miss to one thread, promise a deadline under arbitrary host contention,
or qualify a new default from eight trials.

The separate [batch image](batch.txt) passed the timing and protocol
checks. Its single-request tracing cost exceeded the target. The batch
met the cost target in this run only. Shorter periods require regression
testing for burst capacity, starvation and tracing cost before adoption.

## Regression

[Gate excerpts](gate.txt) from a local clone of 322f56475f6e with the
two hashed sources overlaid and the guest-disk qualification lockfile.
xtask passed 389 with one ignored. Host tests, policy checks, batch and
the full gate exited zero (25 ARM, 10 generic x86 and 10 RISC-V QEMU
checks). The default gate's plain peak was 990.61 ms at generation 52.
The one-second deadline held in that run, while the tracing cost target
was missed. Keep the pressure failure separate from these gate results.
