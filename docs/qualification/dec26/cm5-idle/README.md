# A disconnected worker cannot fill an idle slot

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Admission](../../../../tools/cm5-pool/network.c) ·
[Process tests](../../../../tools/cm5-pool/test_network.c)

## Failure and scope

At d53d9b51 the coordinator polled the listener and incomplete handshakes.
It counted every accepted connection until dispatch detected a failure.
The [new test on the old coordinator](before.log.gz) killed slot zero
after welcome. The [old log](before-root.log) ended with its admission.
The harness failed after five seconds waiting for the slot to be released.

The Linux coordinator now polls six additional descriptors during admission,
including a zero-time poll once the pool fills and at each map boundary.
A shutdown of the peer's send side, hangup, socket error or invalid
descriptor releases the connection before candidate validation. This
does not consume TLS records or extend the 30-second startup or 1.5-second
replacement window. Six slots are required initially and five subsequently.
An unresponsive worker can retain its connection. Tile deadlines still
cover failures after the poll and silent peers. This is a local TCP
observation and confers no storage ownership.

## Linux process tests

The tests used Linux 7.0.0-48-generic x86-64, GCC 15.2, OpenSSL 3.5.5,
SPIRV-Tools 2026.1, loopback TLS 1.3 and software Vulkan. The harness
generates temporary certificates. Run from the repository root with

    export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    timeout -k 10 210 taskset -c 20-31 make qualification-cm5-network CM5_LAB="$(mktemp -d)"
    taskset -c 16-19 make test-cm5-same-boot CM5_LAB="$(mktemp -d)"
    taskset -c 16-19 make test-cm5-timeouts CM5_LAB="$(mktemp -d)"

In [early-loss](early-loss-root.log), SIGKILL removed worker zero.
A worker presenting slot one's certificate for slot zero was refused.
A fresh authenticated worker took slot zero and all nine CPU and
compute maps verified without a tile loss. In [vacant](vacant-root.log)
the other five workers joined after the kill. Despite six welcome
events in total, startup failed without dispatch. The Make watchdog
increased from 120 to 165 seconds to cover another full admission
timeout. No per-worker deadline increased.

All 27 [network scenarios](after.log.gz) passed.
[Same boot](test-cm5-same-boot.log.gz) and [timeout](test-cm5-timeouts.log.gz)
tests passed independently. The [host suite](host.log.gz) passed with
545 xtask tests, 17 ignored and 32 live SDL checks.

    make test-host REMOTEOS_SDL_BIN="$work/sdl/remoteos-sdl"

See [external SDL setup](../cm5-join/README.md#host-regression-with-the-external-display-service).

## Signed Arm regression

The [rebuilt host coordinator and gateways](native.log.gz) ran against
the [previously qualified loader and OS](images.sha256) with six
QEMU 10.2.1 Arm virt machines per scenario. See the
[signed fixture](../cm5-unacked/) for topology and SDK setup. No
target code changed. Set board to the directory containing loader.elf
and agentos.img or use make qualification-cm5-native-auth for a rebuild.

    taskset -c 0-15 make test-cm5-native-pool CM5_AUTH=1 CM5_ETHERNET=1 GUEST_OS=none CM5_LAB="$(mktemp -d)" CM5_NATIVE_BOARD="$board"
    make qualification-cm5-idle-replay
    make qualification-cm5-unacked-replay

| Scenario | Native executions | Credited tiles | Retries | Cut to coordinator exit |
|---|---:|---:|---:|---:|
| Normal | 144 | 144 | 0 | — |
| Board killed before send | 144 | 144 | 1 | 7.258 s |
| Gateway killed after signed result | 145 | 144 | 1 | 6.505 s |

[Replay](replay.log) verified [all three captures](receipts.tar.gz)
and rejected changed tile credits and a missing execution record.
The [earlier replay](unacked-replay.log.gz) passed the same checks.
The second execution in the final case shows why retry requires pure
work. These timings include other concurrent tests and measure time
to finish the job. They establish neither guest downtime nor physical
CM5, DMA or VideoCore behavior.
