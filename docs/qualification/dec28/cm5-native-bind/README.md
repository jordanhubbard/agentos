# One-use gateway admission for native CPU jobs

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Base and toolchain](versions.txt) ·
[Grant format](../cm5-bind/) · [Native setup](../../dec26/cm5-auth/)

## Boundary and observations

One Linux host runs three local etcd 3.5.16 voters, two competing
launchers, six TLS gateways and six single-vCPU QEMU Arm virt boards
with seL4 and native CPU children. Each gateway must consume its own
worker grant before opening its board socket. The enrollment and
grant pin the coordinator TLS leaf. Each map requires all six gateways
to acknowledge revision 1 of the signed revocation list. The launcher,
host UID and local teardown checks remain trusted. The board verifies
signed Ethernet work, while Linux checks the quorum. These trials
cannot qualify physical fencing, DMA containment, VideoCore or guest
migration.

* [Dispatch](final.log.gz) took 15,732 ms from launcher timing start
  to coordinator exit. Alpha won. Six gateway starts, 36 acknowledgements
  and 144 signed native executions produced 144 credited tiles without
  retries. Observer, minority and repeated starts were denied. Each
  spent worker exited with code 2 before contacting its listener.
  The six start records were unchanged. [Capture](dispatch.tar.gz)
  contains synthetic traffic, public keys and logs.
* [One crash](single.log.gz) saved one tile of the first map. Six
  fresh gateways resumed the job with 143 executions in 15,438 ms.
  Early admission and repeated resume failed.
* [Two crashes](cross.log.gz) interrupted map 1 after three saves
  and map 6 after 23. The final launch restored 143 tiles and
  executed one in 8,568 ms. Across the three epochs all 18 gateway
  starts used distinct tokens. Even the five idle gateways on the
  last launch acknowledged all six policy rounds.
* [Replay](replay.gz) checks the dispatch, both resumed jobs and six earlier capture
  suites. Deliberate failures include a different epoch, wrong worker
  slot, omitted and repeated policy acknowledgements and a substituted
  key. These are offline integrity checks. The live runs above exercise
  the voters and gateways.
* The Rust test `native_policy_recovery_replay` reads all five phase
  logs. It rejects the preceding epoch on the final restart and
  removes each idle gateway's last acknowledgement in turn. Every
  omission must fail validation before the restored logs pass again.
* The [mixed Linux regression](final-qualification-cm5-fleet-binding.gz)
  used the [mixed setup](../cm5-worker-fleet/) with the shared
  certificate helper. Two workers joined, two failed TLS and two
  failed grant checks. No map ran with the incomplete roster.

The restart trials check fresh board keys, unique worker start tokens,
unchanged prior records and the restored roster. Resume times include
fresh board startup and exclude failure detection and grant issuance.
Archives for individual phases omit credentials and checkpoint data.
Each .rc file records the corresponding command exit status.

## Reproduction

Use the SDK and dependencies in the native setup, the [Linux tools](../../dec27/cm5-combined/)
and an O_TMPFILE filesystem. Put etcd and etcdctl on PATH. Set
MICROKIT_SDK and REMOTEOS_SDL_BIN as in the [earlier gate](../../dec27/cm5-native-permit/).
Run the fixed job ID sequentially even with separate lab directories.

```sh
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
timeout -k 15 590 taskset -c 0-15 make -j6 GUEST_OS=none qualification-cm5-native-quorum CM5_LAB="$(mktemp -d)"
timeout -k 15 590 taskset -c 0-15 make -j6 GUEST_OS=none qualification-cm5-native-restart CM5_LAB="$(mktemp -d)"
timeout -k 15 590 taskset -c 0-15 make -j6 GUEST_OS=none qualification-cm5-native-restart CM5_LAB="$(mktemp -d)" CM5_RESTART_MAP=1 CM5_RESTART_AFTER=3 CM5_RESTART_AGAIN=6/23
timeout -k 10 210 taskset -c 28-31 make -j1 GUEST_OS=none qualification-cm5-native-{bind,quorum,restart,later,sparse,twice,cross}-replay
cargo fmt -p xtask -- --check
make GUEST_OS=none policy-check
export CM5_QEMU_CPUS="0,1 2,3 4,5 6,7 8,9 10,11 12-15"
timeout -k 10 350 taskset -c 0-15 make GUEST_OS=none qualification-cm5-fleet-binding CM5_LAB="$(mktemp -d)"
taskset -c 0-11 make test-host BUILD_TMP_DIR="$(mktemp -d)"
taskset -c 0-11 cargo test --locked --offline -p xtask
timeout -k 30 2000 taskset -c 16-27 make gate
```

An earlier [concurrent run](verified.log.gz) exited 2 during a restart
test because the [local job lock](conflict.gz) was held. The
[sequential rerun](isolated.log.gz) passed. Pilot, restart, pre-host
and bound-restart logs record intermediate revisions. The before-idle
run preceded the new Rust replay test.

The final [host checks](host.gz) passed including 690 Rust tests
with 85 ignored. The [standalone replay](index.gz) also passed from
a fresh export of the staged files without the live lab or submodules.

```sh
stage=$(mktemp -d)
git checkout-index --all --prefix="$stage/"
(cd "$stage" && timeout -k 5 90 make GUEST_OS=none qualification-cm5-native-bind-replay)
```

## OS regression and timing failure

The [initial gate](initial-gate.log.gz) began before the final
host-only restart and replay edits. It exited 2 after 24 QEMU passes.
On Arm serial RX, generation 44 reached 62,597,387 ticks (1,001.558 ms)
against the unchanged 62.5 MHz one-second limit. The
[contract](../../../../kernel/agentos-root-task/include/contracts/child_spawn_contract.h)
defines the following counters.

```text
peer-cutoff 44 22037307 17299 0 62595303
peer-expired 44 2912695 37609979 22056792 62597387
```

The intervening control took 37,609,979 ticks. Batch work before Signal
took 22,037,307 ticks. The first expired poll occurred before any
yield, so reducing subsequent wait retries cannot rescue this sample.
The logs cannot attribute the delay to a particular host process.
This is additional failure evidence for [issue 492](https://github.com/jordanhubbard/agentos/issues/492).

The full retry used one logical CPU per core on a different set,
without a simultaneous CM5 test or any change to the guest.

```sh
timeout -k 30 2000 taskset -c 0,2,4,6,8,10,12,14 make gate
```

The [full retry](gate.log.gz) exited zero with 27 Arm, 10 RISC-V
and 10 x86-64 QEMU passes, including two-guest VNET routing and
durable reconciliation. This run does not establish repeatable
deadline compliance or the 30-boot cost target.
