# Preserve caller output on a rejected native CPU map

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Base](base) · [Tools and image inputs](config.txt) ·
[Source identities](sources.sha256) · [Trust boundary](../../../TCB.md)

## Failure and fix

A child can corrupt a final reply after fifteen other children have
successfully completed. The standalone seL4 CPU backend used to copy each
verified tile straight into the application's output. On [the old
image](before.serial.gz), a one-bit change to the final word of map one
caused the parent to reject the reply with the earlier output already
overwritten. The application cannot continue after this failure, but the
partial result violates the expected publication boundary.

The [parent](../../../../tests/child-spawn/native_tile.h) now keeps 7,679
words (30,716 bytes) in a static staging array in its own address space.
Each child sees only its existing gift page for the exchange. After the
parent withdraws the mapping and deletes the child's frame cap, it checks
the response against the original input and stages only the expected
range. The final copy runs only after all 16 calls return through teardown,
including the checks for stale capabilities. Every successful map fills
all words. No new child authority, IPC operation or page sharing is needed.

The [range check](../../../../tools/cm5-pool/map_ranges.h) rejects partial
overlap, equality and address wrap. The standalone application requires
a non-null input. Hosted generated work still accepts null input. All
callers must own the storage, avoid aliases through other mappings and
exclude concurrent readers during the final copy. A parent failure during
the copy can still leave partial output. There is no transactional storage
or crash recovery guarantee here.

## End-to-end tests

Arm virt, one Cortex-A57 TCG vCPU, release seL4, CHILD_SPAWN_TEST=12,
no guest OS. The [test-only observer](observer.patch) reads all caller
words against the application's independent previous-step reference after
teardown and before reporting the payload failure. A mismatch stops with
a different diagnostic. The [suite](suite.gz) uses a private tree and
requires five distinct image hashes. Its negative cases must return Make
status 2 with the exact failure. The control has no observer.

| Image and serial | Injection | Required observation |
|---|---|---|
| [Overlap](boards/overlap.serial.gz) | Destination one word after input | Four probes, rejection before generation 5 |
| [Value](boards/value.serial.gz) | Last active word, generation 20 | Initial output intact, no completed steps |
| [Padding](boards/padding.serial.gz) | First unused word, generation 20 | Initial output intact, no completed steps |
| [Last](boards/last.serial.gz) | Last active word, generation 100 | Five steps, map five intact |
| [Control](boards/control.serial.gz) | None | Four denials, 96 verified work tiles, six steps |

All five [cases](boards/results.jsonl) passed. The clean step sums were
957510, 955184, 953297, 950971, 947832 and 944590. The separate
[last-tile pilot](last.serial.gz) also rejected the damaged reply after
the fifth step. The observer lives solely in disposable test images.

[Host tests](host.gz) reported 657 passing xtask tests and 135 ignored.
[Clang ASan and UBSan](asan.gz) covered all 393,187 hosted lengths.
[Network](buffers.gz) passed seven relative buffer shifts. The [MPI
suite](mpi.gz) passed with six local ranks including publication failure,
buffer overlap and worker fault cases.

## Reproduction

Use the [build and MPI environment](../cm5-completion/README.md), including
the four-board SDK, offline Cargo dependencies, Ubuntu Arm kernel and ISO,
and software Vulkan setup. The suites overlapped on a shared Linux host.
Use fresh lab directories. Run gate from a second checkout of the same
source with matching submodules and guest inputs.

    taskset -c 8-15 make -j4 GUEST_OS=none qualification-cm5-tile-reply QEMU_TEST_TIMEOUT=300 CM5_LAB="$(mktemp -d)"
    taskset -c 0-7 make -j4 GUEST_OS=none qualification-cm5-native-auth CM5_LAB="$(mktemp -d)"
    taskset -c 16-23 make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
    taskset -c 16-23 make GUEST_OS=none test-cm5-buffer-ranges BUILD_TMP_DIR="$(mktemp -d)" CC="clang -fsanitize=address,undefined -fno-sanitize-recover=all -fno-omit-frame-pointer"
    taskset -c 16-23 make GUEST_OS=none test-cm5-buffers CM5_LAB="$(mktemp -d)"
    taskset -c 16-23 make GUEST_OS=none qualification-cm5-pool CM5_LAB="$(mktemp -d)"
    taskset -c 24-31 make gate QEMU_TEST_TIMEOUT=300

To reproduce the original failure on a disposable checkout at base, copy
observer.patch there and run

    git apply observer.patch docs/qualification/dec28/cm5-tile-reply/value.patch
    taskset -c 16-23 make -j4 GUEST_OS=none qualification-cm5-native QEMU_TEST_TIMEOUT=300

Expect status 2 and `FAIL partial native map`. The last-tile pilot uses
the fixed source with observer.patch and last.patch instead.

## Authenticated native regression

The [linked run](linked.gz) used six QEMU Arm boards and Linux gateways.
Each accepted 144 tiles. The [capture](links.tar.gz) contains public
keys, signed test traffic, board and worker logs and coordinator output
from the private QEMU links. These boards return individual tiles.
The coordinator assembles a full map separately.

| Case | Native executions | Retries | Start through coordinator exit (ms) |
|---|---:|---:|---:|
| Normal | 144 | 0 | 33088 |
| Worker loss | 144 | 1 | 35260 |
| Lost acknowledgement | 145 | 1 | 35736 |
| Invalid requests | 144 | 0 | 32957 |
| Padding | 144 | 0 | 34209 |

The lost acknowledgement illustrates why the transform must tolerate
duplicate execution. Host timings include startup and shared load.
They do not measure VM migration, hardware acceleration or fault tolerance.

## Can the terminal child access the parent staging addresses?

    taskset -c 8-15 make -j4 GUEST_OS=none qualification-cm5-native-staging QEMU_TEST_TIMEOUT=300 CM5_LAB="$(mktemp -d)"

This [second suite](staging.gz) uses nm and llvm-objdump. The
[control symbol](staging/control.symbol) placed pool_map.staged at
0x409000 with size 0x77fc. The probe images had the same symbol and
extent. Each boot completed the ordinary four denials and 96 work tiles
before the terminal generation-zero child signalled and attempted
one access in its own address space.

| Access | Child instruction | Root receipt |
|---|---|---|
| First word at 0x409000 | [ldr at 0x4001cc](staging/read.asm.gz) | [Read fault](staging/read.serial.gz) |
| Last word at 0x4107f8 | [str at 0x4001d0](staging/write.asm.gz) | [Write fault](staging/write.serial.gz) |

The disposable [read](staging/read.patch.gz) and [write](staging/write.patch.gz)
variants replace the usual withheld address and set the expected direction.
The root checks the kernel fault badge, VM fault label, minimum length,
exact address, non-instruction access and write bit. It emits a distinct
receipt alongside the usual withheld-page marker. The [control](staging/control.serial.gz)
uses the original probe. All three images passed. Each test builds at a
fresh path, so compare symbols within a run and keep the per-run hashes.

These two faults cover two virtual addresses in the terminal child.
They cannot exclude aliases at other addresses or establish the state of
every previous child. Root relies on the parent for the TCB identity.
No physical DMA, VideoCore or formal verification claim follows.

## Child attempts to invoke local services

    taskset -c 8-15 make -j4 GUEST_OS=none qualification-cm5-native-services QEMU_TEST_TIMEOUT=300 CM5_LAB="$(mktemp -d)"

The [disposable image](services.patch) attempts three one-word seL4
Calls in each of the four denial probes and 96 work generations. Slots 0,
1 and 4 correspond to the conventional nameserver, serial and log-drain
endpoints. The child has notification and frame endowments at 10 and 11.
The [linked instructions](services/services.asm.gz) include the three SVCs
at 0x400144, 0x400184 and 0x4001c8. For an empty slot the pinned kernel
[decodes a null cap](../../../../vendor/sel4/src/object/objecttype.c)
as seL4_InvalidCapability and [returns the invalid cap index](../../../../vendor/sel4/src/object/tcb.c)
in MR0. These are synchronous errors to the caller. No service handles
the request.

The test child poisons MR0 before each call and checks the label, length
one and index zero. The parent reads three generation and slot receipts
after withdrawing the mapping, checks the slots independently for absence
and requires successful teardown. [All 300 attempts](services/services.serial.gz)
reported denial and six maps completed. [Flipping one bit](services/damaged.serial.gz)
in the log-drain receipt at generation five caused rejection before any
completed map. The first child cannot attest its own behavior. This is a
test of the known binary and slots, without capability enumeration.
The diagnostic uses the three spare response words in a private build.
Production children never send those receipts.

## Gate scope

[Final host tests](host-services.gz) passed after both probe targets
were added. [The gate snapshot](gate-sources.sha256) and [final source
list](sources.sha256) agree on the runtime and the standalone publication
tests. The sole listed file difference is the addition of the two
independently executed probe targets to mk/qualification.mk. Neither
target is a dependency of gate.

The [gate](gate.gz) exited zero with 47 QEMU PASS records (27 Arm,
10 x86-64 and 10 RISC-V). Coverage varies by test and architecture.
The final Arm case exercised two-guest VNET routing and durable
reconciliation after reboot. This gate does not qualify the separate
trace cost campaign or any physical machine.
