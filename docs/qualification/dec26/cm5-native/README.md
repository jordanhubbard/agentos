# Native CPU tiles in seL4 child domains

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Frame contract](../../../../kernel/agentos-root-task/include/contracts/compute_tile.h) ·
[Scheduler](../../../../tests/child-spawn/native_tile.h) ·
[Child](../../../../tests/child-spawn/child_pd.c) ·
[Application](../../../../tools/cm5-pool/stencil.c)

## Reproduce

Use the repository Arm release SDK and build dependencies. These runs
used Linux x86-64, QEMU TCG Arm virt, one Cortex-A57, 2 GiB and the
seL4 MCS release build from SDK 2.3.1-agentos-e60776ac-cr2-four-board.
No guest OS, physical device or remote worker participates.

    make qualification-cm5-native QEMU_TEST_TIMEOUT=300
    cd _build/qemu_virt_aarch64
    sha256sum loader.elf agentos.img child_spawn_parent.elf child_spawn_child.elf
    llvm-nm child_spawn_child.elf
    cd ../..
    cargo test --offline --locked -p xtask native_tiles_require_all_steps_in_order
    make test-child-spawn QEMU_TEST_TIMEOUT=300
    make test-host
    make gate QEMU_TEST_TIMEOUT=300

For each negative control, start with a separate clean copy of the
candidate sources. Apply only one of the two patches and repeat the
native command. Require a nonzero exit and the exact failure below.
The patch changes the test child only. The parent and child are rebuilt
together, so this tests rejection of a bad reply from an admitted child.

    gzip -dc docs/qualification/dec26/cm5-native/bad.patch.gz | patch -p1
    make qualification-cm5-native QEMU_TEST_TIMEOUT=300

For the other control use bad2.patch.gz. The
[mixed Linux CPU regression](mixed.log.gz) used
[these parameters](../cm5-mixed/README.md#reproduction) with
`make qualification-cm5-mixed`.

## Runtime and trust

    native pool_main -> parent pool_map -> fresh child CSpace and VSpace
               |                                |
        private arrays                 one shared 4096-byte frame
               |                                |
        checked copy <- withdraw mapping <- notification from child
               |
        per-step reference check -> next map

The existing test parent is the trusted scheduler. It can mint authority,
create and suspend children and revoke the pool. Every child uses a new
frame with a checked zero initial state. The parent prepares the input,
unmaps its scratch view, and launches the child with the usual frame and
signal grants. The parent retains its own trusted array bounds. The child
can overwrite the entire shared frame. A notification alone never
authorizes a copy. After unmapping the child view and removing the frame
slot, the parent maps the frame, checks the generation, status, offset and
count, then copies only the expected number of words. Between generations
it checks the absence of serial and nameserver endpoint slots, revokes the
pool and checks retired capabilities. Generation zero remains the existing
withheld-page and endowment-ledger probe. The [fault oracle limits](../../../TCB.md#arm-child-spawn-test-response-boundary)
still apply. No new seL4 proof is claimed.

The application calls the same ordered CPU map interface as the Linux
suite. Four rejected requests and six maps of 16 tiles fit the existing
100-generation pressure test. Each map has fifteen 480-word tiles and
one 479-word tile. The parent calculates a separate periodic reference
and checks all 7,679 words after each map. It trusts this particular
application and rejects unsupported stages and sizes. There is no
general task loader, parallel speedup, remote admission or GPU grant.
The native scheduler does not recover a failed child. The QEMU timeout
bounds the test externally.

## Observations

| Image | Expected and observed result |
| --- | --- |
| [First boot](native1.serial.gz) | Four denials and 96 successful tiles, final sum 944,590 |
| [Repeat](native2.serial.gz) | Same six sums and authority probes with stricter launcher checks |
| [Corrupted value](bad1.serial.gz) | Parent reported `FAIL native stencil` on the first step |
| [Untrusted count](bad2.serial.gz) | Parent reported `FAIL tile identity` on the first valid tile |

The two positive boots used [identical](native1.sha256) [image digests](native2.sha256).
The [child symbols](native2.symbols) show pool_transform in the one-page
image. Build and launcher logs cover the [first](native1.log.gz),
[repeat](native2.log.gz), [value](bad1.log.gz) and [count](bad2.log.gz)
runs. The [launcher unit test](noracle.log.gz) rejects missing, duplicate,
reordered or changed results. The [host suite](nhost.log.gz) passed with
the optional RemoteOS SDL check skipped because the binary was absent.

After native qualification the [ordinary child test](nstock.log.gz)
passed from the same build directory without cleaning. The [stock
symbols](nstock.symbols.gz) contained none of pool_main, pool_map,
pool_transform or native_step, and the [serial capture](nstock.serial.gz)
contained no native stencil rows. This checks that switching away from
the focused image drops the application and the child transform.

The [regression gate](gate.log.gz) passed 47 board checks in a separate
local build copy (27 Arm, 10 x86-64 and 10 RISC-V). Its ordinary and
late-write child tests are separate from the dedicated native CPU runs.
