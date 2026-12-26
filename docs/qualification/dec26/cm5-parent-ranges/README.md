# Rejecting overlapping native stencil work on the receiving board

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Receiver](../../../../tests/child-spawn/tile_link.h) ·
[Contract](../../../../kernel/agentos-root-task/include/contracts/compute_link.h) ·
[Authority boundary](../../../TCB.md)

## Reproduction and fix

The [TLS worker](../cm5-ranges/) already checked the coordinator's
ranges. A gateway could submit a second signed request to the seL4
parent for the same work. The parent checked the application sequence,
transport number, signature, map progression and bounds. A new number
satisfied these checks.

Using the [previous image](../cm5-ranges/images.sha256), the new
gateway challenge [failed](before.log.gz). Board zero [reported](before-board-0.txt)
map 1, offset 0 twice, with matching results on sequences 1 and 2.
[Replay](replay.log) independently verifies the [old board-zero capture](before.tar.gz)
against the public keys and expected 96-byte stencil. The exact replay
was refused between the two successful requests. This evidence covers
the duplicate. The failed run stopped before the complete workload.

The parent now owns a bounded history of 24 half-open intervals.
It rejects any intersection before touching the input array or
calling run_generation. Successful transition to the next map forgets
the old ranges. Invalid input cannot advance the map. The application
sequence advances only after execution. The signed transport consumes
a number for each authenticated request, including application refusals.
Four denials per boot and 96 admitted generations remain the limits.
These checks apply to the private UART and Ethernet fixtures. History
does not span boards or survive reboot. A lost reply can cause another
board to repeat a pure computation.

## Tests

The [host test](../../../../tools/cm5-pool/test_link_ranges.c) compares
216528 legal intervals against a per-point reference for a previously
accepted range [96, 192). It covers adjacency, containment, reverse order,
capacity, reuse in later maps, rejected transitions and integer limits.
Both [GCC](gcc.log) and [Clang](clang.log) passed with ASan and UBSan.
The [initial GCC attempt](initial-link-error.log.gz) also instrumented
the guest profile resolver's native dependencies and failed to link
xtask. GUEST_OS=none isolates the C test from guest profile resolution.
The separate [ordinary host suite](host.log.gz) passed with 545 xtask
tests, 18 ignored and 32 live SDL checks.

On each signed board the first successful assignment is followed by
an exact replay and a second request using fresh sequence 2 and fresh
transport number 5. Slot zero repeats the entire range. Other slots
overlap by the slot number in words, crossing the left edge for odd
slots and right edge for even slots. The next real tile uses sequence 2.
The verifier reconstructs both directions of each exchange and checks
UART results, denials, worker reports and coordinator credits.

[Build](build.log.gz) · [Images](images.sha256) · [Live run](signed.log.gz) ·
[Signed captures](receipts.tar.gz) · [Replay](replay.log)

| Signed scenario | Native executions | Credited | Retries | Start to coordinator exit |
|---|---:|---:|---:|---:|
| Normal | 144 | 144 | 0 | 23.229 s |
| Board killed before send | 144 | 144 | 1 | 22.959 s |
| Gateway killed after signed reply | 145 | 144 | 1 | 19.618 s |
| Invalid TLS headers after work | 144 | 144 | 0 | 22.209 s |

Each row used six independent QEMU 10.2.1 Arm virt machines on a shared
x86-64 Linux host. These individual times include boot and concurrent
builds. No physical throughput or latency is inferred. The new replay
also rejected removal of a gateway overlap denial. The three older
archive suites retain their original three-denial protocol checks.

Fresh [UART](native-pool.log.gz) and [unsigned Ethernet](native-ethernet.log.gz)
builds passed normal operation and board loss. Both [UART captures](native-pool.tar.gz)
and [unsigned Ethernet captures](native-ethernet.tar.gz) were replayed
by their launchers after both cases finished.

## Isolation regression

The [parent fault suite](probes.log.gz) rebuilt ten signed images.
Each ran 144 verified tiles on six boards before the terminal fault.
The five read and five write variants touched guest queues zero and
one, the driver transfer page, NIC registers and the driver DMA window.
Root observed the expected fault on all 60 boards. The [capture replay](probe-replay.log)
repeats the signature, tile, overlap and fault checks from the
[archived logs and packets](probes.tar.gz). See the
[probe contract](../cm5-parent-faults/) for addresses and assumptions.
A faulting CPU access to the DMA window does not test device-initiated
DMA. No physical CM5 or VideoCore execution is claimed.

The [sanitizer repeat](sanitized.log.gz) exercised the gateway and
launcher with GCC ASan and UBSan against the same signed Arm image.
All four cases and their post-run checks passed without sanitizer
diagnostics. [Repeat captures](sanitized.tar.gz) include the host
binary hashes. The target itself was not instrumented.

## Reproduction

Start from 8dbe35b8 plus this change with the [signed fixture prerequisites](../cm5-auth/),
release MCS SDK 2.3.1-agentos-e60776ac-cr2-four-board, Rust's
aarch64-unknown-none target, GCC 15.2, Clang 21 and OpenSSL 3.5.5.
The lab used separate build directories. Keep captures together because
the loss cases check the earlier boot's public keys and first packet.

    export PATH=/usr/bin:$PATH
    for cc in gcc clang; do
        make test-cm5-link-ranges GUEST_OS=none CC="$cc -fsanitize=address,undefined -fno-sanitize-recover=all"
    done
    lab=$(mktemp -d)
    board="$lab/native-auth/image"
    make -j5 build BOARD=qemu_virt_aarch64 GUEST_OS=none CHILD_SPAWN_TEST=14 CM5_ETHERNET=1 CM5_AUTH=1 BUILD_DIR="$board"
    make test-cm5-native-pool GUEST_OS=none CM5_AUTH=1 CM5_ETHERNET=1 CM5_NATIVE_BOARD="$board" CM5_LAB="$lab"
    make test-cm5-native-pool GUEST_OS=none CM5_AUTH=1 CM5_ETHERNET=1 CM5_NATIVE_BOARD="$board" CM5_LAB="$(mktemp -d)" CC='gcc -fsanitize=address,undefined -fno-sanitize-recover=all -fno-omit-frame-pointer'
    make -j4 qualification-cm5-native-pool GUEST_OS=none CM5_LAB="$(mktemp -d)"
    make -j4 qualification-cm5-native-ethernet GUEST_OS=none CM5_LAB="$(mktemp -d)"
    make -j6 qualification-cm5-parent-faults GUEST_OS=none CM5_AUTH=1 CM5_LAB="$(mktemp -d)"
    make qualification-cm5-parent-ranges-replay qualification-cm5-parent-probes-replay GUEST_OS=none
    make qualification-cm5-ranges-replay qualification-cm5-idle-replay qualification-cm5-unacked-replay GUEST_OS=none

For the [SDL build](../cm5-join/README.md#host-regression-with-the-external-display-service)
set REMOTEOS_SDL_BIN to the absolute executable path. Then run

    make test-host REMOTEOS_SDL_BIN="$REMOTEOS_SDL_BIN"
    make gate QEMU_TEST_TIMEOUT=300 REMOTEOS_SDL_BIN="$REMOTEOS_SDL_BIN"

The [OS gate](gate.log.gz) passed 27 Arm, ten x86-64 and ten RISC-V
QEMU checks in a separate build copy with matching target sources.
The dedicated six-board runs establish range rejection. The gate ran
alongside those tests and began before the host-only replay of the
original failure was added.
