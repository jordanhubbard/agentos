# Require configured native launches

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Toolchain and base](versions.txt) ·
[Previous scope protocol](../cm5-job-scope/)

## Reproduction of the fallback

Apply [the regression alone](probe.patch.gz) to the base in a clean
checkout and run the quorum command below. With valid worker credentials,
a listening Unix socket and no grant, revocation or policy inputs, the
[original gateway](before.log) connected to the socket before receiving
boot credentials. The test supplied no credentials. The contact proves
a premature connect. No board command was executed by this probe.

The [build](../../../../mk/qualification.mk) now compiles diagnostic access
only for the standalone targets. The [quorum gateway](../../../../tools/cm5-pool/network.c)
checks required inputs before setup. Both roles also require an actual
consumed grant for the TLS scope. Existing checks still govern files,
certificates, grant contents, membership and signed policy. The alternate
coordinator has its own one-use grant so the pin rejection reaches TLS.
The issuer, Linux launcher, binary selection and board endpoint remain
trusted. A launcher with access to credentials can run a different
program. These tests cover configuration mistakes on one Linux host.
They cannot establish physical isolation or remote fencing.

## Repeat

Use the [native environment](../cm5-native-bind/), private fresh lab
directories on a filesystem supporting O_TMPFILE and the CPU affinity
below or adapt it to your host. Keep the three fixed-ID targets serial.
The live tests use three etcd voters, six gateways and six single-vCPU
QEMU Arm virt seL4 boards. The standalone diagnostic uses no voters.

```sh
set -e
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
export CM5_QEMU_CPUS="0,1 2,3 4,5 6,7 8,9 10,11 12-15"
LAB=$(mktemp -d)
timeout -k 15 590 taskset -c 0-15 make -j6 GUEST_OS=none qualification-cm5-native-quorum CM5_LAB="$LAB"
timeout -k 15 590 taskset -c 0-15 make -j6 GUEST_OS=none qualification-cm5-native-restart CM5_LAB="$(mktemp -d)"
timeout -k 15 590 taskset -c 0-15 make -j6 GUEST_OS=none qualification-cm5-native-restart CM5_LAB="$(mktemp -d)" CM5_RESTART_MAP=1 CM5_RESTART_AFTER=3 CM5_RESTART_AGAIN=6/23
export CM5_QEMU_CPUS="16,17 18,19 20,21 22,23 24,25 26,27 28-31"
D=$(mktemp -d)
timeout -k 10 590 taskset -c 16-31 make GUEST_OS=none qualification-cm5-native-auth CM5_LAB="$D"
for field in CM5_CRL_STATE CM5_PERMIT_DIR CM5_WORKER_PERMIT_DIR
do
    rc=0
    env "$field"=/nonexistent timeout -k 1 3 "$D/native-auth/gateway" worker 127.0.0.1 0 /nonexistent software - 0 > "$D/$field.log" 2>&1 || rc=$?
    test "$rc" = 2
    grep -F CM5_PERMIT_DIR "$D/$field.log"
done
cargo fmt -p xtask -- --check
make GUEST_OS=none policy-check
taskset -c 26-31 make test-host BUILD_TMP_DIR="$(mktemp -d)"
taskset -c 26-31 cargo test --locked --offline -p xtask
```

## Results

The [fixture](../../../../xtask/src/qualification/quorum/cm5.rs)
removes each required field separately and then all at once. It repeats
with empty strings. Each executable must exit 2 with the configuration
diagnostic for ten worker and fourteen coordinator cases. A fresh
nonblocking listener checks that the board socket received no connection.
No port or grant receipt may appear. The test does not intercept syscalls.

* [Host checks](host.gz) passed including 690 Rust tests with 86 ignored.
  No target OS source changed. The general OS gate was not rerun.
* [Live quorum](final.log.gz) denied all 24 cases, then completed 144
  tiles with 36 policy acknowledgements in 16,382 ms from launch to
  coordinator exit. The [alternate coordinator](alternate.log) consumed
  its grant and encountered six TLS refusals. [Partial admission](partial.log)
  denied the stale epoch and foreign job. Replayed grants, observer and
  minority starts failed. The [signed capture](dispatch.tar.gz) passed
  a separate replay. Run this from the repository root after the quorum
  command above.

```sh
dir=$(mktemp -d)
tar -xzf docs/qualification/dec28/cm5-strict/dispatch.tar.gz -C "$dir"
(cd "$dir" && timeout -k 2 15 "$LAB/native-auth/run" --verify-bound normal)
```

* The [single crash](single.log.gz) and [two crash](cross.log.gz)
  tests restored 1 and 143 tiles respectively. Final launches executed
  143 and 1 tiles with zero retries and took 39,382 and 12,813 ms
  from launch through coordinator exit. These shared-host times exclude
  teardown and issuance. The launcher reaped all boards and gateways
  before authorizing recovery. Each archive of configuration denials
  contains 24 cases with the same expected diagnostic from [quorum](final-required.tar.gz),
  [first restart test](single-required.tar.gz) and [second restart test](cross-required.tar.gz).

The two unsigned diagnostic paths use the same Make rule. Exercise
these separately with the first CPU mapping.

```sh
export CM5_QEMU_CPUS="0,1 2,3 4,5 6,7 8,9 10,11 12-15"
for t in qualification-cm5-native-pool qualification-cm5-native-ethernet
do
    timeout -k 10 350 taskset -c 0-15 make GUEST_OS=none "$t" CM5_LAB="$(mktemp -d)"
done
```

[Unsigned pool](reg-qualification-cm5-native-pool.gz) and
[unsigned Ethernet](reg-qualification-cm5-native-ethernet.gz) both
passed normal dispatch and board loss. [Signed diagnostics](reg-qualification-cm5-native-auth.gz)
also passed lost acknowledgement, invalid request and padding probes.
The lost acknowledgement caused 145 executions for 144 credits.
The three diagnostic directory probes exited 2 before loading the
deliberately absent credential directory.
