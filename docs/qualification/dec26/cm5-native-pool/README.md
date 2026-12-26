# Distributed native CPU stencil on six seL4 boards

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Test runner](../../../../tools/cm5-pool/test_native_pool.c) ·
[Gateway](../../../../tools/cm5-pool/gateway.h) ·
[Board protocol](../../../../kernel/agentos-root-task/include/contracts/compute_link.h) ·
[Parent](../../../../tests/child-spawn/tile_link.h)

## Topology

    Linux x86-64 host
      stencil pool_main -> pool_map -> coordinator
         | six loopback TCP connections with mutual TLS 1.3
         +-- gateway i (slot certificate)
                 | private Unix socket to QEMU PL011
                 +-- Arm virt board i (seL4 release MCS)
                       serial_pd -- IPC --> child_spawn_parent
                                         | one shared 4 KiB page
                                         +-- fresh child runs pool_transform
                                         <-- badged notification
                                         withdraw page, validate, revoke, return

Each of the six QEMU TCG machines runs its own kernel on one Cortex-A57
with 2 GiB. Each board has one outstanding tile at a time. The gateway
runs on Linux and translates between two protocols. No Linux guest or
physical network is required. The [child](child.symbols) contains
pool_transform. The [gateway](gateway.symbols) has the scheduler and
application but omits pool_transform and the Linux tile launcher.
The application does not name boards. The coordinator assigns ranges
dynamically and gathers in index order.

The test uses a private UART per board. Only the parent receives the
additional serial read authority. The 404-byte request fits the serial
receive ring. It carries a version tag, session sequence, map number,
offset, count and at most 96 packed stencil inputs. A reply fits one
serial write. Each input has three 8-bit samples, so every result fits
one byte. No client selects an executable, memory address or endpoint.
The parent rejects an expired sequence and an overflowing range before
admission. After the first successful tile, the gateway replays its
exact bytes and requires another denial. Denied frames consume no
child generations. A board supports 96 accepted requests after four
local negative probes, up to four denials, and one job per boot. The
existing [frame handoff](../cm5-native/) is preserved. This variant
omits the unrelated timed serial pressure probe.

The slot certificate authenticates a trusted gateway. The Linux launcher,
QEMU, private UART and gateway must be trusted for board identity and
message integrity. Local sequence rejection does not persist over reboot.
The launcher kills the emulators after receiving completion receipts.
This fixture does not qualify physical CM5 boards, Gigabit Ethernet,
GPU execution, DMA containment, independent host failure or a native
network stack. See [trust boundary](../../../TCB.md#arm-child-spawn-test-response-boundary).

## Reproduction

Use Linux x86-64 with the project build dependencies, OpenSSL development
headers and CLI, QEMU AArch64 and the Arm SDK. Reserve 12 GiB of virtual
machine RAM plus build and process overhead. Use a private working
directory. The gate and focused tests can run in separate build copies.

    export CM5_LAB=$(mktemp -d)
    make qualification-cm5-native-pool
    cd "$CM5_LAB/native-pool"
    sha256sum -c images.sha256
    (cd normal && ../run --verify normal)
    (cd loss && ../run --verify loss)

The runner binds an ephemeral loopback port, generates no permanent
credentials and starts six QEMU processes per case. The temporary CA is
created by Make. The runner has a 240-second watchdog and child processes
are configured to die with their parent. Each case starts with a false
JSON verdict. Inspect root.log, board-N.log, qemu-N.log and worker-N.log
on failure. Use a fresh CM5_LAB for each run to retain all receipts.

Replay checks ranges, ordering tags, retry counts and the exact result
bytes against a separate calculation. To exercise the corruption check
from the same directory, copy the normal logs and change a single byte.

    mkdir damaged
    cp normal/*.log damaged/
    sed -i 's/^CM5_RESULT 1 1 0 27/CM5_RESULT 1 1 0 26/' damaged/board-0.log
    (cd damaged && ../run --verify normal)

Require a nonzero status and a [board result mismatch](corrupt.log).
Replay operates on trusted logs. It cannot authenticate their origin.

## Observed behavior

The [build and run](build.log.gz) checked the [image and binary digests](images.sha256)
again after both scenarios. The first attempt to add timing [failed to compile](clock-build.log)
because a local variable shadowed the process launcher. Renaming the
variable fixed the build. The run used the seL4 MCS release SDK
2.3.1-agentos-e60776ac-cr2-four-board, QEMU TCG on Linux x86-64 and
the repository's qemu_virt_aarch64 configuration.

| Case | Boards with results on steps 1–4 / 5–6 | Tiles verified | Retries | Start to coordinator exit |
| --- | --- | ---: | ---: | ---: |
| [Normal](normal/result.json) | 6 / 6 | 144 | 0 | 37.038 s |
| [Board loss](loss/result.json) | 6 / 5 | 144 | 1 | 36.243 s |

These single host-monotonic observations include startup. Other builds
and QEMU checks ran concurrently. They do not establish a speed advantage,
a recovery deadline or a migration pause. Both the
[ordinary](normal/root.log.gz) and [interrupted](loss/root.log.gz)
coordinators verified every word at each step and ended at sum 283,081.
Each board rejected all three protocol probes. The independent log
check matched 13,818 result bytes per case against the reference.

On step five the harness paused [gateway 2](loss/worker-2.log.gz)
after assignment but before forwarding the request. It killed and
reaped only that board's QEMU process, then resumed the gateway. The
send failed and the connection closed. [Gateway 3](loss/worker-3.log.gz)
completed the retry of 96 words at offset 192, with the output captured
on [board 3](loss/board-3.log.gz). The coordinator exited 12.008 seconds
after the cut, including execution of the remaining work. There were
zero partial reply bytes. The earlier [mid-response loss test](../cm5-board-loss/)
covers a different Linux guest topology. No job with side effects was
retried and no process state was migrated.

The [single-board native regression](linknative.log.gz), [Linux network
suite](linknet.log.gz) and [direct mixed CPU regression](mixed.log.gz)
passed. Reproduce with the commands below and the [mixed CPU parameters](../cm5-mixed/README.md#reproduction).

    make qualification-cm5-native QEMU_TEST_TIMEOUT=300
    VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json make qualification-cm5-network
    make qualification-cm5-mixed "${args[@]}"

The [host suite](host.log.gz) passed, with the optional RemoteOS SDL
binary absent and its check skipped. The [sanitizer run](sanitizers.log.gz)
repeated normal and loss using the same board image and ASan plus UBSan
for the Linux scheduler, gateways and runner. Neither case emitted a
sanitizer diagnostic. Initially passing the sanitizer flags through CC
also instrumented a Cargo dependency and [failed to link](sanitizer-link.log).
Selecting GUEST_OS=none for this host-only rebuild avoids invoking the
Ubuntu profile resolver with those flags. Ordinary Ubuntu profile
resolution was checked separately afterwards.

    make test-host
    make test-cm5-native-pool GUEST_OS=none CM5_LAB="$CM5_LAB/sanitized" \
        CM5_NATIVE_BOARD="$CM5_LAB/native-pool/image" \
        CC='gcc -fsanitize=address,undefined -fno-sanitize-recover=all -fno-omit-frame-pointer'
    make gate QEMU_TEST_TIMEOUT=300

The [OS gate](gate.log.gz) passed 47 board checks in a separate build
copy, comprising 27 AArch64, 10 x86-64 and 10 RISC-V checks. The OS
sources matched. The gate started before the host-only replay challenge
and stopwatch changes. The dedicated normal, loss and sanitizer runs
above exercised those changes separately.
