# Native CPU launch authority on one Arm virt board

[Criteria](criteria.txt) · [Base](base) · [Kernel and tools](versions) · [Private probe](probe.patch.gz)

The [previous service test](../../dec29/cm5-native-publication/) checked selected
slots and child invocations. This diagnostic asks the parent to check every
slot before the child runs. It uses the release MCS kernel in Microkit SDK
2.3.1-agentos-e60776ac-cr2-four-board, one QEMU virt machine and no guest OS.

In the private build of libs/pd-support/child_spawn.c, after endowment
and before the register write that resumes the TCB, the parent attempts
seL4_CNode_Copy from each of 64 slots into reserved parent slot 55.
It deletes each successful copy immediately. Slots 10 and 11 must allow
copy, with FailedLookup elsewhere. The pinned kernel checks the source
slot in vendor/sel4/src/object/cnode.c. The two successes exercise the
same destination and source CNode as the negative probes.

| Image | Inner Make exit | Serial observations |
|---|---:|---|
| [Extra](extra.serial.gz) | 2 | Generation 5 notification copy at 63 detected and unwound after four peers |
| [Missing](missing.serial.gz) | 2 | Generation 5 frame removed from 11, absence detected and unwound after four peers |
| [Scan](scan.serial.gz) | 0 | 100 complete scans, four denials, 96 tiles, six [stock checksums](steps), final withheld-page fault |
| [Restored](restored.serial.gz) | 0 | Same ordered peers, denials, tiles, checksums and fault with probe removed |

The two expected failures require the exact slot, result code, number of
preceding successful checks, endowment error, reset scratch cursor, no
returned TCB, empty ledger without drops, no polled badge and an absent
temporary slot. Neither run reached a fifth peer or published a map.
The terminal generation zero also follows the scan path in the positive
probe and is excluded from the 100. All four image digests differ.
All four child ELF digests agree.

The probe observes copy outcomes at launch. It cannot establish object
identity, exact rights, all aliases, later changes, total resource reclamation
or DMA containment. No production path changed. No physical CM5, VideoCore,
multi-board admission or formal isolation result follows.

## Repeat

From a checkout with both pinned submodules, SDK variables MICROKIT_SDK
and SEL4_SDK pointing at the release SDK, Arm build tools and QEMU available,
run the following from the repository root.

    make -j4 GUEST_OS=none qualification-cm5-native QEMU_TEST_TIMEOUT=300
    make -j6 GUEST_OS=none CM5_LAB="$(mktemp -d)" qualification-cm5-native-slots QEMU_TEST_TIMEOUT=300
    make GUEST_OS=none qualification-cm5-native-slots-replay
    make -j4 GUEST_OS=none test-host BUILD_TMP_DIR="$(mktemp -d)"

The first command supplied the independent [baseline](base.log.gz).
The second builds in a disposable clone. The [original run](trial.log.gz)
passed before replay was strengthened to require ordered peer IDs,
per-file digest records and the baseline checksums. The [final checker](replay.log.gz)
passed those captures here and from a fresh Git archive. It rejects seven
single changes covering both slot reports, scan count, peer order, map
result, child digest and failure exit. Replay checks evidence consistency
and requires no emulator. The [host run](host.log.gz) exited zero with
773 passed and 222 ignored in the large Rust suite.
