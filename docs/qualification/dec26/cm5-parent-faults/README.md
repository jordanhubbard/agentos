# Compute parent network isolation on Arm virt

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Predeclared criteria](criteria.txt) · [Network fixture](../cm5-ethernet/) ·
[Root checks](../../../../kernel/agentos-root-task/src/main.c) ·
[Parent](../../../../tests/child-spawn/parent_pd.c) ·
[Host verifier](../../../../tools/cm5-pool/test_native_pool.c)

## Boundary under test

The parent, child_spawn_parent, has a delegated child creation pool,
a private CSpace and the native client 2 network queue at 0x26400000.
For each image six independent Arm virt QEMU machines complete an
ordered six-pass stencil. Each parent needs real RX and TX through
net_virt and net_pd. The verifier replays all 144 tiles, 13,818 result
bytes, packet contents and denials as in the Ethernet fixture.

After publishing the terminal response, the parent executes exactly
one [compiled access](../../../../libs/rust-pd/runtime/network.c).
The network request cannot select its target or direction. A returning
probe is an error. The target addresses come from the [platform
contract](../../../../platform/include/platform/native_net_isolation_probe.h).
Each mode uses a separate build directory. The ordinary pool contains
no active fault challenge.

| Read mode | Write mode | Parent virtual address | Withheld resource |
|---:|---:|---|---|
| 1 | 2 | 0x26000000 | Guest queue 0 |
| 3 | 4 | 0x26200000 | Guest queue 1 |
| 5 | 6 | 0x26600000 | Driver transfer page |
| 7 | 8 | 0x06200000 | NIC registers |
| 9 | 10 | 0x24000000 | Driver DMA window |

Root mints a fault endpoint with badge 0xa0530000 plus the mode and
installs it directly on the network client's TCB. In these images that
client is the compute parent. The child installer uses a different
badge and root skips waiting for that installation in this terminal
parent probe. Root accepts only a matching seL4 VM fault with sufficient
message length, the exact address, a data access and the expected write
bit. The host checks for one mode-specific receipt after the exact
per-board completion line. The terminal fault stops the parent. This
suite exercises normal completion before that fault. The separate
Ethernet loss case exercises reassignment while work is outstanding.

The host trusts its QEMU processes, the controlled test binaries and
serial diagnostics. A forged log could mislead offline replay. Testing
one address per region does not exclude aliases, prove absence of other
authority or test a malicious device initiating DMA. The parent retains
the ability to send raw frames. Physical containment, kernel assurance
and authenticated admission from an untrusted network are separate.

## Reproduce

Use the [Ethernet prerequisites](../cm5-ethernet/) on Linux x86-64.
Allow space for ten images and keep the build tree private.

    export PATH=/usr/bin:$PATH
    export CM5_LAB=$(mktemp -d)
    make qualification-cm5-parent-faults
    for m in $(seq 1 10); do
        (cd "$CM5_LAB/parent-faults/$m/native-ethernet" &&
         sha256sum -c images.sha256 &&
         llvm-objdump -d --disassemble-symbols=agentos_pd_net_isolation_probe image/child_spawn_parent.elf &&
         cd normal && ../run --verify normal) || exit 1
    done

To run just one mode, select a fresh directory and run
`make qualification-cm5-native-ethernet CM5_NET_PROBE=7 CM5_LAB="$(mktemp -d)"`.

## Observations

All ten [runs](results.jsonl) passed on one x86-64 Linux host.
Across 60 board boots, 1,440 tile results passed verification and
root reported 60 expected data faults. [Disassembly](access.log)
shows each compiled load or store and the selected address. The
[build and execution log](campaign.log.gz) records image hash checks.
Boot through coordinator exit took 12.196 to 16.872 seconds per run.
These host wall times include QEMU startup, exclude compilation and
can end before the final fault receipt. They do not measure throughput
on real CM5 hardware.

The [archive](receipts.tar.gz) contains the ten sets of serial logs,
worker logs, pcap files, results and original image hashes. Replay
passed after extraction. From the repository root with the runners
built above, use

    archive=$(mktemp -d)
    tar xzf docs/qualification/dec26/cm5-parent-faults/receipts.tar.gz -C "$archive"
    for m in $(seq 1 10); do
        (cd "$archive/$m/native-ethernet/normal" &&
         "$CM5_LAB/parent-faults/$m/native-ethernet/run" --verify normal) || exit 1
    done

The [four negative checks](rejections.log) each returned exit 1.
Each used a fresh copy of the archived mode 1 normal directory.
The changes to board-0.log removed the fault line, prepended it
instead of recording it after completion, duplicated it, or changed
the mode from 1 to 2. The following reproduces the wrong-mode case.

    cp -a "$archive/1/native-ethernet/normal" "$archive/wrong"
    sed -i 's/mode=1 ok/mode=2 ok/' "$archive/wrong/board-0.log"
    (cd "$archive/wrong" && "$CM5_LAB/parent-faults/1/native-ethernet/run" --verify normal)

## Regression checks

The [host tests](test-host.log.gz) passed with the optional RemoteOS
SDL binary absent and its check skipped. The [ordinary Ethernet
suite](qualification-cm5-native-ethernet.log.gz) passed both the
normal run and the one-retry board loss case. The [Rust network
client](test-native-rust.log.gz) and [all ten Rust isolation
probes](test-native-network-isolation.log.gz) passed after changing
the selection of the TCB that receives the badged fault endpoint.

    make test-host
    make qualification-cm5-native-ethernet CM5_LAB="$(mktemp -d)"
    make test-native-rust QEMU_TEST_TIMEOUT=300
    make test-native-network-isolation QEMU_TEST_TIMEOUT=300
    make gate QEMU_TEST_TIMEOUT=300

The [OS gate](gate.log.gz) passed 27 AArch64, ten x86-64 and ten
RISC-V checks. The five changed code and build files matched the
checkout in the gate and focused test trees. The parent fault campaign
is a separate Make target and runs outside the ordinary gate.
