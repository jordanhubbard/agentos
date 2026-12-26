# Native seL4 compute over six private Ethernet links

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Authority](../../../TCB.md#arm-child-spawn-test-response-boundary) ·
[Build](build.log.gz) · [Hashes](images.sha256)

    x86-64 Linux host
      pool_map -> coordinator
        | mutually authenticated TLS 1.3 on loopback
        +-- six slot gateways
              | one private QEMU stream netdev per gateway
              +-- Arm virt machine with seL4 release MCS
                    virtio-net bus 16, IRQ 64 -> net_pd
                       -> net_virt -> client 2 queues
                         -> child_spawn_parent
                           -> one fresh child per accepted tile

Each machine uses one emulated Cortex-A57 CPU, 2 GiB RAM and no guest.
The [parent](../../../../tests/child-spawn/tile_net.h) binds the existing
native queue through the C attach routine. It checks the assigned address,
requires the NIC path, sleeps on its notification when RX is empty, copies
each valid request before recycling the descriptor and wakes net_virt on
recycle and TX. The [existing child lifecycle](../cm5-native/) is unchanged.
The UART carries diagnostics only. The runner waits for the readiness log
before starting the gateways. The dedicated sockets are trusted, and the
host can observe and forge frames. This experiment measures neither Gigabit
Ethernet throughput nor physical DMA isolation. It has no GPU path, independent
machine failure, native authentication or production admission.

## Replay and results

Use the Linux build prerequisites for the [UART test](../cm5-native-pool/).
This run used QEMU 10.2.1 TCG, Ubuntu Clang 21.1.8, GCC 15.2.0, OpenSSL
3.5.5 and Microkit SDK 2.3.1-agentos-e60776ac-cr2-four-board. Run from
the repository root. Keep the build directory private.

    export PATH=/usr/bin:$PATH
    export CM5_LAB=$(mktemp -d)
    make qualification-cm5-native-ethernet
    proof=$PWD/docs/qualification/dec26/cm5-ethernet
    cd "$CM5_LAB/native-ethernet"
    sha256sum -c images.sha256
    for case in normal loss; do
        (cd "$case" && ../run --verify "$case") || exit 1
        mkdir "archive-$case"
        (cd "archive-$case" && tar xzf "$proof/$case.tar.gz" &&
         cd "$case" && ../../run --verify "$case") || exit 1
    done

| Case | Tiles verified | Retries | Start to coordinator exit | Kill to coordinator exit |
|---|---:|---:|---:|---:|
| [Normal](normal.json) · [captures](normal.tar.gz) | 144 | 0 | 12,741 ms | — |
| [Board loss](loss.json) · [captures](loss.tar.gz) | 144 | 1 | 15,137 ms | 4,765 ms |

Wall times include emulated boot and host scheduling. The loss case kills
QEMU 2 immediately before its gateway sends pass 5 offset 192. The
coordinator reassigns that pure tile. This case establishes recovery of
an assigned computation before delivery. It says nothing about duplicate
side effects, VM migration or a partitioned host that keeps running.

The [capture verifier](../../../../tools/cm5-pool/test_tile_capture.h)
reconstructs the expected headers, request bodies, outputs and padding
from the periodic initial state and assignment receipts. It checks every
packet in order through EOF, including net_pd source translation from
client address 03 to NIC address 01. Each wire starts with a foreign
source and a short frame, then a stale sequence and an overflowing
range. The first successful request is replayed on every board. Require
two drops and three explicit denials per board. Both the gateway and the
independent verifier check reply metadata. The runner checks every byte
of all 13,818 serial result samples against the reference per case.

Changing the destination of the first valid tile in a copy of the normal
capture [failed replay](corruption.log). From the directory above run

    cp -a normal corrupt
    (cd corrupt && printf '\000' | dd of=link-0.pcap bs=1 seek=2509 conv=notrunc)
    (cd corrupt && ../run --verify normal)

The first [unicast](timeout-2.log) and [broadcast](timeout-3.log)
experiments reached attach but timed out without a worker join. IRQ 64
was only configured in guest images. Enabling the existing driver IRQ
for this test image allowed unicast delivery. The initial gateway also
expected the untranslated source address. The final contract checks the
translated address on the wire.

## Regressions

The [host suite](host.log.gz) passed with the optional RemoteOS SDL
check skipped because its binary was absent. The [UART pool](UART.log.gz)
passed normal and loss. The [sanitized Ethernet run](san2.log.gz)
reused the clean board image for both cases and instrumented the host
runner and gateways with ASan and UBSan. No sanitizer diagnostics
appeared. The separate [Rust native probe](rust.log.gz) passed and
[ten Rust client fault probes](iso.log.gz) passed. Those exercise
forbidden reads and writes to both guest queues, the driver transfer
frame, the DMA window and NIC MMIO from the Rust probe PD. This is
regression evidence for root's native-client selection. The compute
parent uses the same mapping branch. Its own forbidden accesses were
not exercised in these two workload runs.

    make test-host
    make qualification-cm5-native-pool CM5_LAB="$(mktemp -d)"
    make test-native-rust QEMU_TEST_TIMEOUT=300
    make test-native-network-isolation QEMU_TEST_TIMEOUT=300
    make test-cm5-native-pool CM5_ETHERNET=1 GUEST_OS=none \
        CM5_LAB="$(mktemp -d)" CM5_NATIVE_BOARD="$CM5_LAB/native-ethernet/image" \
        CC='gcc -fsanitize=address,undefined -fno-sanitize-recover=all -fno-omit-frame-pointer'
    make gate QEMU_TEST_TIMEOUT=300

The [OS regression gate](gate.log.gz) passed 27 Arm, ten x86-64 and
ten RISC-V board checks. Its separate build tree was synchronized
before the test-only IRQ fix, the client address check adjustment,
the parent header dependency additions and host packet verifier.
Those changes are covered by the clean Ethernet run above. No gate
scenario selects CHILD_SPAWN_TEST=14. The gate alone cannot qualify
this fixture.
