# Worker admission before payload or dispatch

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Worker](../../../../tools/cm5-pool/network.c) ·
[Test coordinator](../../../../tools/cm5-pool/test_requests.h)

## Failure and correction

With the first test coordinator and the bdbaa248 request reader,
all 41 generated CPU tiles verified. Slot zero [sent a reply](before-root.log)
to a repeated range marked attempt one. The [test failed](before.log.gz).
The old reader compared generation numbers but kept no range history.
It also accepted any header with a zero map as a clean stop.

The receiving worker now remembers up to 24 half-open intervals on the
current connection, plus map, stage, input mode and count. It checks
length before subtracting from capacity and before adding offset to
length. There are at most 24 interval comparisons per request. Newer
maps reset the count. A skipped map needs no placeholder work.
Legitimate retries move to another worker. A disjoint attempt one is
valid there. A malformed request causes exit 2 before a payload read,
tile process launch or board submission. The header layout is unchanged.

This limits one authenticated connection. Another worker can execute
the same range and reconnecting starts fresh state. A trusted coordinator
still controls work selection and can submit fresh map numbers. There is
no global deduplication, storage fence or authorization to run arbitrary
software on native boards.

## Linux evidence

A test-only coordinator authenticates six ordinary pool-net binaries
using slot certificates and local [executable pins](programs.sha256).
The workers first return verified results for ranges in descending order
and after a skipped map. Slot five takes 24 disjoint assignments on
map three. Each scenario finishes with six invalid requests. No worker
returned a byte for these requests. The harness also checks each worker
exit status and specific rejection reason.

| Slot | [Conflicts](linux/requests-root.log) | [Malformed headers](linux/bad-header-root.log) |
|---|---|---|
| 0 | Same range, new attempt | Earlier map |
| 1 | One word of overlap | Offset near UINT32_MAX |
| 2 | CPU to compute | Three words |
| 3 | Generated to supplied input, no payload | 65536 words |
| 4 | Nonzero input flag on stop | Attempt two |
| 5 | 25th disjoint range | Invalid input flag |

[Worker logs](linux/) · [Focused run](checked.log.gz) ·
[UBSan run](ubsan.log.gz) · [Duplicate boot](test-cm5-same-boot.log.gz) ·
[Timeouts](test-cm5-timeouts.log.gz)

Linux x86-64, GCC 15.2, OpenSSL 3.5.5, SPIRV-Tools 2026.1, loopback
TLS 1.3 and software Vulkan. Run in the repository root with

    export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    make test-cm5-requests CM5_LAB="$(mktemp -d)"
    make test-cm5-requests CM5_LAB="$(mktemp -d)" CM5_NET_CC='gcc -std=c11 -O2 -Wall -Wextra -Werror -fopenmp -fsanitize=undefined -fno-sanitize-recover=all'
    make test-cm5-same-boot test-cm5-timeouts CM5_LAB="$(mktemp -d)"
    timeout -k 10 210 taskset -c 20-31 make qualification-cm5-network CM5_LAB="$(mktemp -d)"

All 29 [network scenarios](final.log.gz) passed. The full run and
focused repeat used byte-identical worker executables. The [host suite](host-final.log.gz)
passed with 545 xtask tests, 18 ignored and 32 live SDL checks.

    make test-host REMOTEOS_SDL_BIN="$work/sdl/remoteos-sdl"

See [SDL setup](../cm5-join/README.md#host-regression-with-the-external-display-service).

## Native gateway boundary

The signed fixture uses six QEMU 10.2.1 Arm virt machines, six Linux
gateways and one coordinator. TLS terminates at each gateway. The
private board links use signed frames over emulated Ethernet. The
gateway now checks the board's 96-word, 2303-point and six-map bounds
before reading the request body. The board retains its independent
checks. See [bootstrap and trust assumptions](../cm5-auth/).

For requests, the coordinator completes the full six-step stencil,
then sends six invalid headers in place of orderly shutdown. Slots
zero and one receive an exact retry and partial overlap respectively.
Slot two gets a 97-word range, slot three a range past point 2302,
slot four map seven and slot five a stop carrying an input flag.
No payload follows. The launcher requires six exits with status 2,
six matching refusal reasons and no extra board result. The capture
reader checks every signed packet and requires EOF after the last
expected exchange. No clean end packet is allowed in this case.
The launcher tears down the emulators after checking the captures.

For a fresh build use the [signed fixture setup](../cm5-unacked/).
This run rebuilt the Linux programs and reused hash-checked board
images. Set board to the directory containing the loader and OS.

    taskset -c 0-15 make test-cm5-native-pool CM5_AUTH=1 CM5_ETHERNET=1 GUEST_OS=none CM5_LAB="$(mktemp -d)" CM5_NATIVE_BOARD="$board"
    make qualification-cm5-ranges-replay
    make qualification-cm5-idle-replay qualification-cm5-unacked-replay

### First archive failed

In the [first live run](first-boards.log.gz) all four cases passed
individually. [Replay failed](first-replay-failure.log) because the
second case without a prior-boot challenge wrote its own first packet
into the normal case directory. The [original captures](first-overwritten.tar.gz)
and [hashes](first-images.sha256) are retained as failed evidence.
Only the cross-boot challenge now reads another case's first packet.
Writers save locally. The Make target rechecks every case after the
last emulator exits so a later case cannot silently invalidate an
earlier success.

[UART logs](native-pool.log.gz) and [unsigned Ethernet logs](native-ethernet.log.gz)
show both normal operation and loss before send. Both sets of
[UART](native-pool.tar.gz) and [Ethernet](native-ethernet.tar.gz)
captures passed separate offline checks. Use their corresponding board
directories and omit both flags for UART or only CM5_AUTH for unsigned
Ethernet. These tests exercised host gateway changes against existing
Arm images. No kernel, PD or device grant was changed. Physical GPU
operation, device isolation and throughput remain unqualified.

### Fresh signed runs after the correction

[Live output](boards.log.gz) · [Images](images.sha256) ·
[Captures](receipts.tar.gz) · [Replay](replay.log) · [Previous archives](prior.log.gz)

| Case | Native executions | Credited | Retries | Time to coordinator exit |
|---|---:|---:|---:|---:|
| Normal | 144 | 144 | 0 | 42.733 s |
| Board killed before dispatch | 144 | 144 | 1 | 23.195 s |
| Gateway killed after signed reply | 145 | 144 | 1 | 34.207 s |
| Invalid headers after computation | 144 | 144 | 0 | 50.177 s |

All four cases passed in the live harness and on replay after the
last run. Times include launch on a shared host with concurrent tests.
The malformed requests triggered all six expected refusals without
additional signed work. Offline replay also rejected a missing refusal,
a trailing wire byte, incorrect credits and a removed execution receipt.
The gateway loss run illustrates why execution can repeat even when
only one completion is credited.
