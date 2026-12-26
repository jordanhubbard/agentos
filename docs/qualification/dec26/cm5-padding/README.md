# Signed CPU tile validation on six emulated boards

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Pool setup](../../../../tools/cm5-pool/README.md) ·
[ElixirSSI comparison](../cm5-elixirssi/)

## Acceptance and trust boundary

A trusted Linux coordinator and six gateways submit pure transforms to
six QEMU Arm virt seL4 instances. The serial bootstrap supplies ephemeral
keys. The Ethernet link carries signed fixed-size frames. Even a valid
signature must not let a peer carry extra data in unused fields. Reject
malformed tiles before reserving a range, malformed shutdown before exit
and malformed output before publication. Refusal must preserve the
application sequence so the next valid operation can proceed.

The previous image ran a one-point tile with a nonzero second word.
See [failure](before.log.gz), [old hashes](previous.sha256) and
[packet and serial evidence](before.tar.gz). The new image rejected
one malformed tile and one malformed end per board, then accepted the
corrected requests. A separate [fault build](reply.patch.gz) signed
a denial with its last output byte set. The gateway stopped as required
([expected failure](bad.log.gz), [capture](dirty.tar.gz), [hashes](dirty.sha256)).
The first offline check [failed](initial-replay.log) because it omitted
the intentional transport replay sent before body validation. The final
check verifies that extra signed request and requires EOF.

## Results

[Run](final.log.gz) · [image hashes](images.sha256) ·
[public captures](receipts.tar.gz) · [offline checks](replay.log)

| Scenario | Executions | Credited tiles | Retries | Start to coordinator exit (ms) |
|---|---:|---:|---:|---:|
| Normal | 144 | 144 | 0 | 24747 |
| Board loss | 144 | 144 | 1 | 28050 |
| Gateway lost before credit | 145 | 144 | 1 | 18850 |
| Invalid coordinator requests | 144 | 144 | 0 | 20349 |
| Nonzero padding | 144 | 144 | 0 | 18348 |

The duplicate execution is why only pure work is eligible for retry.
These single observations include startup. They establish neither physical
throughput nor a migration latency bound. No CM5, GPU, hardware network,
persistent fencing or guest migration participated.

## Reproduction

Use the pool build prerequisites and a fresh lab per command. The live
runs used the four-board Microkit 2.3.1 agentOS e60776ac CR2 SDK.
The replay runs on a Linux host with OpenSSL and needs no boot.

    make GUEST_OS=none qualification-cm5-padding-replay
    make GUEST_OS=none test-cm5-link-ranges
    timeout -k 20 760 make -j4 qualification-cm5-native-auth GUEST_OS=none CM5_LAB="$(mktemp -d)"
    make -j4 qualification-cm5-native-ethernet GUEST_OS=none CM5_LAB="$(mktemp -d)"
    make -j4 qualification-cm5-native-pool GUEST_OS=none CM5_LAB="$(mktemp -d)"
    make test-host
    make gate QEMU_TEST_TIMEOUT=300

For the fault run, in a separate disposable clean checkout apply
`gzip -dc docs/qualification/dec26/cm5-padding/reply.patch.gz | git apply -`
then repeat the signed run. Require failure at aos_link_output_valid
in native-auth/normal/worker-0.log. For the historical run use a second
disposable checkout and restore only compute_link.h and tile_link.h from
28772526 for the firmware build. Run the current harness against that
image directory with `make test-cm5-native-pool GUEST_OS=none CM5_AUTH=1 CM5_ETHERNET=1 CM5_NATIVE_BOARD="$image" CM5_LAB="$(mktemp -d)"`.
The retained historical run predates the gateway output check.

[Sanitized host processes with live boards](san.log.gz) and
[sanitized offline replay](san-replay.log.gz) passed with GCC ASan and
UBSan. Firmware was unsanitized. [Range tests](gcc.log.gz) also passed
[under Clang](clang.log.gz) after the [original failure](range-before.log.gz).
[UART](native-pool.log.gz), [unsigned Ethernet](native-ethernet.log.gz),
[older captures](regress-final.log.gz) and [host tests](host-final.log.gz)
passed. The last change to offline replay only affects the fault capture.

The [OS gate](gate.log.gz) passed 27 Arm, 10 x86-64 and 10 RISC-V
QEMU checks. The serial performance target remains open in [492](https://github.com/jordanhubbard/agentos/issues/492).
