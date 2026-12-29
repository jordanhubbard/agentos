# Native child timeout during an authenticated tile

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Build tools](../trace-child-timeout/versions)

The [gateway deadline](../cm5-board-clock/) can end a socket session.
It cannot suspend a child on another board. In the original linked
path, a child could compute the tile but spin before sending the
notification, leaving its allocation pool and mapping in use.
The [baseline](before.gz) ran the new diagnostic with the old parent.
The gateway exhausted its wait without a board failure reply. The
[expected failure](failure.log) was the missing terminal timeout.

## Control flow

The trusted parent on each emulated board checks the 62.5 MHz
counter and bounds the wait for each linked child to two guest
seconds. The polling loop yields and the clock includes time
descheduled. At expiry, even a simultaneous badge cannot commit
a result. The parent suspends the TCB, withdraws the child mapping
and frame slot, skips result acceptance, revokes the pool and
checks stale slots. It prints the interval through teardown,
then reports failure using the existing link protocol. Ethernet
uses the existing signed failure packet. The affected parent
stops accepting work. The coordinator may retry a pure tile elsewhere.
Neither the timeout nor a failed socket proves remote fencing.
The diagnostic elapsed ticks are serial evidence. The signed packet
covers the tile identity and failure, not the local timing or reason.

The [fault patch](silent.patch) applies only to a disposable image for
slot two. It continuously writes inside the child's output frame
instead of signalling on map five at offset 192. Five other boards
run the unmodified child. The checker requires one terminal timeout
in the range 125000000–187500000 counter ticks, no completion on the
failed slot and a successful retry producing the expected numerical
result. The upper bound is a test threshold. It depends on parent
scheduling. The parent also bounds UART tile waits. The measured fault
case uses authenticated Ethernet on Arm virt, with no hardware claim.

## Rerun

Use the linked Arm virt SDK, the initialized submodules and the
OpenSSL and QEMU dependencies in the CM5 pool instructions.

```sh
umask 077
timeout -k 20 930 taskset -c 0-7 make -j6 GUEST_OS=none qualification-cm5-tile-timeout CM5_LAB="$(mktemp -d)"
timeout -k 20 930 taskset -c 8-15 make -j6 GUEST_OS=none qualification-cm5-tile-retry CM5_LAB="$(mktemp -d)"
make GUEST_OS=none qualification-cm5-tile-timeout-replay qualification-cm5-tile-retry-replay
```

## Evidence

The Linux host ran two separate six-board suites on disjoint CPU
masks using an isolated export of tracked sources including initialized
submodules. Export metadata and build paths may affect image hashes.
The export used local commit a16b47081c7fca506b4916fdeda68f55679a63a4
as build metadata. The [hashes](images.sha256) identify the timeout
suite's actual binaries.

Both [controls](diagnostics.jsonl) finished with 144 tiles and no
retries. The silent child and corrupt result cases each needed one
retry and verified 144 tiles. The harness counts 145 native attempts
including the failed attempt. It took 125070389 guest ticks (2.001126
seconds) from entering the wait to reclamation in the silence case.
The preliminary [trial](pilot.json) before adding the frequency
check [reported](pilot.log) 140659656 ticks. Times are observations
on a shared host.

The [archive](links.tar.gz) includes signed packet captures, public
verification material, coordinator, board and gateway logs. The
[initial replay](omitted-first.log) lacked the prior boot's first
signed workload packets. Including them restored cross-boot checks.
The [final replay](replay.log) rejected a shorter interval, a longer
interval, an omitted revocation and a duplicate timeout. It also
rejected the timeout log under the corrupt-payload profile and
verified the original again.

The [additional link controls](link-controls.jsonl) verified 144 tiles
in each normal and board-loss case on UART and unsigned Ethernet.
The lost board was killed before sending the selected tile. Retry
was required once on each transport. Run the following with separate
lab directories.

```sh
timeout -k 20 930 taskset -c 0-7 make -j6 GUEST_OS=none qualification-cm5-native-pool CM5_LAB="$(mktemp -d)"
timeout -k 20 930 taskset -c 8-15 make -j6 GUEST_OS=none qualification-cm5-native-ethernet CM5_LAB="$(mktemp -d)"
```

The [host suite](nativehost.gz) and [combined replay](nativereplay.gz)
passed in the linked checkout after comparing the parent, tile link,
launcher and Make rules against the export byte for byte. The full
[gate](../trace-child-timeout/gate.gz) ran on the preceding retained
context revision. The eight six-board runs above test the linked
tile changes separately.
