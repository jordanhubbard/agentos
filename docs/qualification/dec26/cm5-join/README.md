# Concurrent admission for the six-worker compute pool

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Coordinator](../../../../tools/cm5-pool/network.c) ·
[Fault tests](../../../../tools/cm5-pool/test_network.c) · [Source hashes](source.sha256)

## Failure and correction

On 492704b7 with the new stall test, two silent TCP connections queued
before worker zero on loopback. The coordinator waited synchronously
on TLS. [Worker zero](before-stalled-join-0.log.gz) timed out during
handshake. The [coordinator](before-stalled-join-root.log.gz) never
admitted it. The [test](before.log.gz) failed waiting for the join.
An [initial build](after.log.gz) also failed on a redeclared deadline
variable, corrected before running the new coordinator.

The Linux coordinator now polls the listener alongside at most 12
pending connections. Each owns an OpenSSL session, a bounded greeting
buffer, a byte count and an absolute expiry. A partial greeting carries
no authority. The coordinator rechecks identity, program, executable,
slot and hardware boot eligibility before completing the welcome.
Only a completed welcome transfers the connection to a worker slot.
The coordinator closes any remaining candidates at window end.
No new network credentials, seL4 grants or PD mappings are involved.

The extra six pending connections provide room for contention while
six slots join. The cap is per coordinator. TCP backlog, per-session
OpenSSL memory and CPU time are separate resources. Repeated attempts
can still deny service by saturating the table or consuming CPU.
Use an isolated management network. The tests do not establish a
hard real-time bound or protection against a sustained flood.

## Loopback results

[19/19 ordinary](bounded.log.gz) and [19/19 sanitized](bounded-san.log.gz)
scenarios passed. The sanitizer run instrumented the network executables
and test runner with ASan and UBSan. No sanitizer diagnostics appeared
in the captured [ordinary](bounded-logs.tar.gz) or
[sanitized](bounded-san-logs.tar.gz) logs. Three new scenarios each
verified all nine CPU and software Vulkan maps.

| Scenario | Observed outcome |
|---|---|
| stalled-join | Two silent sockets and one authenticated sender stopped after 111 of 112 bytes. Six legitimate workers joined, including one sending a split greeting with the same slot as the partial sender. The three incomplete connections closed without admission. |
| join-limit | Two consecutive waves filled all 12 pending entries. Both excess connections closed. The coordinator reported 24 expirations in aggregate with 12 individual timeout lines. Six workers then joined in the same startup window. |
| stalled-rejoin | Slot one died during map five. Its tile at offset 8193 ran again once. A silent connection preceded the replacement. Slot one rejoined after map five, the pending connection closed and all six workers contributed to map six. |

The 30-second initial window, three-second individual timeout and
1.5-second replacement window are unchanged. The test also repeated
[duplicate hardware boot rejection](same2-same-boot-root.log.gz).
[Earlier](run.log.gz) and [intermediate](final.log.gz) runs predate
the final diagnostic assertions.

On the Linux x86-64 host with GCC, OpenSSL 3, SPIRV-Tools, OpenMP and
Mesa lavapipe, use separate local scratch directories.

    export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    taskset -c 0-15 make qualification-cm5-network CM5_LAB="$(mktemp -d)"
    taskset -c 0-15 make qualification-cm5-network CM5_LAB="$(mktemp -d)" \
      CM5_NET_CC='gcc -O1 -g -std=c11 -Wall -Wextra -Werror -fopenmp -fsanitize=address,undefined -fno-sanitize-recover=all -fno-omit-frame-pointer'
    make test-cm5-same-boot CM5_LAB="$(mktemp -d)"

## Emulated boards

[All five Linux cases](armfinal.log.gz) passed on QEMU 10.2.1 TCG.
Each ran seven Arm virt machines with four Cortex-A76 vCPUs each on
one host. See [capacity](capacity/), [CPU](ordinary/), [CPU loss](loss/),
[software Vulkan](vulkan/) and [software Vulkan loss](vulkan-loss/).
For the last case, slot one lost a partial result and one retry restored
the complete 196,608-point field with zero mismatches.

Use the [Arm toolchain](../../dec25/cm5-arm/README.md#reproduce) and
[Mesa setup](../cm5-arm-vulkan/README.md#reproduction). Set
CM5_ARM_KERNEL if the pinned Ubuntu Image is outside the default cache.

    LD_LIBRARY_PATH="$work/cross/usr/lib/x86_64-linux-gnu" make qualification-cm5-capacity qualification-cm5-arm qualification-cm5-arm-vulkan \
      CM5_LAB="$work/results" CM5_ARM_SYSROOT="$work/sysroot" \
      CM5_ARM_CC="$work/cross/usr/bin/aarch64-linux-gnu-gcc-15 --sysroot=$work/sysroot -B$work/cross/usr/bin/aarch64-linux-gnu-"

The [signed gateway regression](nativefinal.log.gz) rebuilt the Linux
gateway and runner against the [existing seL4 worker image](../cm5-auth/).
[Hashes](native.sha256) identify both new binaries and the reused
loader and image. Both [normal](normal/result.json) and [board loss](loss/result.json)
completed 144 tiles on six emulated Arm boards. After QEMU slot two was
killed the [coordinator](loss/root.log.gz) completed with one retry.
These runs exercised ordinary admission and board loss. The stalled
admission tests ran on Linux loopback. No physical GPU, CM5 or DMA
claim follows.

    make test-cm5-native-pool CM5_AUTH=1 CM5_ETHERNET=1 GUEST_OS=none \
      CM5_LAB="$(mktemp -d)" CM5_NATIVE_BOARD="$suite/image"

## Host regression with the external display service

[Host tests](host-sdl.log.gz) passed with the live headless TCP service.
The client reported 32 total checks including protocol negotiation,
framebuffer readback, invalid-handle recovery and shutdown. The earlier
[run](reg.log.gz) skipped the optional service. The external
[BSD-2-Clause source](https://github.com/jordanhubbard/RemoteOS-SDL/tree/d0a7e354b0c643bb2e6c4edf4c9c7c22db4ba5fd)
was built separately. No service code or binaries were vendored.

    git clone https://github.com/jordanhubbard/RemoteOS-SDL "$work/sdl"
    git -C "$work/sdl" checkout --detach d0a7e354b0c643bb2e6c4edf4c9c7c22db4ba5fd
    make -C "$work/sdl" -j4
    make test-host REMOTEOS_SDL_BIN="$work/sdl/remoteos-sdl"

The build needs development files for SDL2, SDL2_ttf, SDL2_image,
OpenGL and FFmpeg. Here the [first build](build-sdl.log.gz) lacked
FFmpeg headers. Matching Ubuntu packages were [downloaded](av.log.gz)
and extracted privately. Adjusting the pkg-config prefix alone
[failed](sdl2.log.gz) because the paths were absolute. The
[successful build](sdl3.log.gz) set CPATH, LIBRARY_PATH and
PKG_CONFIG_PATH to the extracted multiarch directories, linking the
matching installed shared libraries. [Package hashes](av.sha256) and
[binary digest](remoteos-sdl.digest) are retained.
