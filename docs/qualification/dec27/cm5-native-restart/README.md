# Native CPU recovery after coordinator loss

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Preflight](criteria.txt) · [Toolchain and sources](versions.txt) ·
[Image hashes](images.sha256) · [Trust boundary](../../../TCB.md)

The [pilot](pilot.log.gz) and [second run](restart.log.gz) each
completed a six-step stencil over 2,303 points after the first coordinator
died. The saved map-one offsets were 192 and 0 respectively. The pilot
checked the signed worker exchange and live checkpoint restore. The
second run also compared the saved payload directly to the independent
stencil calculation before moving the checkpoint. Results below refer
to the [second run](result.json).

## What the test exercised

One Linux host ran three authenticated etcd voters, two consecutive
coordinators and two sets of six QEMU Arm virt boards. Each board ran
the signed Ethernet child-spawn fixture (test 14) with a Linux gateway.
The worker roles and TLS identities remained enrolled across restart.
The 12 board and 12 gateway link public keys were all distinct.

1. Alpha consumed the new-job grant and enrolled all six workers.
   The [coordinator](../../../../tools/cm5-pool/network.c) received a
   verified reply and [saved](../../../../tools/cm5-pool/checkpoint.c)
   its result with file and directory sync. A test-only SIGKILL
   interrupted it before crediting the tile. [No map completed](cut.log).
2. The [launcher](../../../../tools/cm5-pool/test_native_pool.c) required
   the SIGKILL wait status and reaped six gateways and six boards.
   The [test issuer](../../../../xtask/src/qualification/quorum/cm5.rs)
   checked the one saved file, signed exchange, roster and policy.
   It moved those same private directories to the next attempt.
   [Beta's early request](early.log) left the next start key absent
   and the saved records unchanged. No listener or board was started.
3. After the issuer committed a resume grant, [Beta](resume.log)
   restored one tile, computed 23 remaining tiles on map one and
   24 on each later map. Signed captures, serial results, credit
   counts and six independent sums agreed. All 144 tile files were
   present and the saved record was unchanged. The successful launcher
   measured 16,613 ms from its start to coordinator exit. This excludes
   old process cleanup, issuer work and the denied attempt.
4. [Reusing the epoch](reuse.log) failed before listen or board launch.
   Both start values and the complete checkpoint remained unchanged.

A process crash can leave other uncredited requests in flight. They
may run again. The prior coordinator's signed prefix establishes the
saved result only. This exercise covers a first-map crash and cooperative
local process fencing. A new board's range history requires map one
first. Later-map recovery, independent hosts, power loss, VideoCore,
DMA isolation and exactly-once side effects remain outside this result.

## Reproduction

Use the [native prerequisites](../../../../tools/cm5-pool/README.md#quorum-admission-before-native-qemu-boot)
and the recorded four-board SDK. Start each trial in a new local
directory with O_TMPFILE support.

```sh
timeout -k 20 700 taskset -c 0-15 make -j6 GUEST_OS=none qualification-cm5-native-restart CM5_LAB="$(mktemp -d)"
make GUEST_OS=none qualification-cm5-native-restart-replay
```

[Offline replay](replay.log) uses the [public captures](restart.tar.gz)
and the saved deterministic tile. It checks words against the reference,
the signed prefix for the credited tile and all resumed exchanges.
It rejected a shifted restored slot and a modified payload in temporary
copies. The two failure messages are expected. The live test separately
checks the bound digest, quorum transactions and process exits.
The host and archived public keys are trusted.

## Regressions

Fresh [quorum race](quorum.log.gz), [authenticated Ethernet](auth.log.gz),
[Ethernet](ethernet.log.gz) and [UART](pool.log.gz) runs passed.

```sh
for mode in quorum auth ethernet pool
do
  timeout -k 20 700 taskset -c 0-15 make -j6 GUEST_OS=none "qualification-cm5-native-$mode" CM5_LAB="$(mktemp -d)" || exit 1
done
```

- [Rust](rust.log.gz) passed 665 tests with 62 ignored under
  `cargo test --locked --offline -p xtask`. The two native quorum
  tests ran separately through Make. Formatting passed.
- [Policy and prior capture replay](policy.log.gz) passed with
  `make GUEST_OS=none policy-check qualification-cm5-native-quorum-replay`.
- [Host tests](host.log.gz) passed with `make test-host` and the
  [pinned SDL client](../../dec26/cm5-join/remoteos-sdl.digest).
- [OS gate](gate.log.gz) passed 27 AArch64, ten RISC-V and ten x86-64
  QEMU checks with `timeout -k 30 2000 taskset -c 0-15 make gate`.
