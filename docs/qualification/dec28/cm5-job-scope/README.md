# Native gateway job and epoch checks

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Base and tools](versions.txt) ·
[Provisioning](../../../../tools/cm5-pool/README.md#native-gateway-job-and-launch-binding-v3)

## Authority and failure cases

The [previous pin](../cm5-native-peer/) authenticated a coordinator
certificate shared across launches. The worker's grant named an epoch
but the hello did not. A stale worker could therefore satisfy the peer
checks of another launch. With v3 the trusted issuer names the job as
well as the epoch and both peers check agreement inside TLS. The
[one-use transaction](../../../../tools/cm5-pool/permit.h) precedes
[hello and welcome](../../../../tools/cm5-pool/network.c). A worker
can lose its grant on a connection failure. Fence the process before
reissuing. A client with stolen keys can lie about local checks.

The [live fixture](../../../../xtask/src/qualification/quorum/cm5.rs)
uses one Linux host, three etcd voters, six Linux gateways and six
single-vCPU Arm virt seL4 QEMU boards. The negative probes use fresh
Unix listeners in place of boards solely to detect premature connects.
A listener cannot establish seL4 isolation. This exercise changes host
admission only. It does not test physical DMA protection, VideoCore,
external fencing, guest migration or the general OS gate.

## Repeat

Use the [native setup](../cm5-native-bind/), [Linux fleet dependencies](../../dec27/cm5-combined/)
and a filesystem supporting O_TMPFILE. Run fixed-ID scenarios serially.
Keep the first lab directory for capture verification. Adjust CPU
affinity to the host. The evidence used CPUs 0 through 31.

```sh
set -e
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
export CM5_QEMU_CPUS="0,1 2,3 4,5 6,7 8,9 10,11 12-15"
LAB=$(mktemp -d)
timeout -k 15 590 taskset -c 0-15 make -j6 GUEST_OS=none qualification-cm5-native-quorum CM5_LAB="$LAB"
timeout -k 15 590 taskset -c 0-15 make -j6 GUEST_OS=none qualification-cm5-native-restart CM5_LAB="$(mktemp -d)"
timeout -k 15 590 taskset -c 0-15 make -j6 GUEST_OS=none qualification-cm5-native-restart CM5_LAB="$(mktemp -d)" CM5_RESTART_MAP=1 CM5_RESTART_AFTER=3 CM5_RESTART_AGAIN=6/23
for t in qualification-cm5-quorum qualification-cm5-native-auth
do
    timeout -k 10 350 taskset -c 0-15 make GUEST_OS=none "$t" CM5_LAB="$(mktemp -d)"
done
export CM5_QEMU_CPUS="16,17 18,19 20,21 22,23 24,25 26,27 28-31"
for t in test-cm5-members test-cm5-revoke qualification-cm5-fleet-binding
do
    timeout -k 10 350 taskset -c 16-31 make GUEST_OS=none "$t" CM5_LAB="$(mktemp -d)"
done
timeout -k 10 210 taskset -c 28-31 make -j1 GUEST_OS=none qualification-cm5-native-{bind,quorum,restart,later,sparse,twice,cross}-replay
d=$(mktemp -d)
tar -xzf docs/qualification/dec28/cm5-job-scope/dispatch.tar.gz -C "$d"
(cd "$d" && timeout -k 2 15 "$LAB/native-auth/run" --verify-bound normal)
cargo fmt -p xtask -- --check
make GUEST_OS=none policy-check
taskset -c 20-27 make test-host BUILD_TMP_DIR="$(mktemp -d)"
taskset -c 20-27 cargo test --locked --offline -p xtask
```

## Results

[Host checks](host.gz) passed, including 690 Rust tests with 86 ignored.
The [pilot](pilot.log.gz) preceded a fixture cleanup to issue just one
new grant for the lone worker and expose individual denial outcomes.

The [quorum run](final.log.gz) credited 144 native executions with
zero retries and 36 policy acknowledgements. Launch to coordinator
exit took 16,374 ms. The [capture](dispatch.tar.gz) also passed
independent verification (`dispatch.rc` is zero). The loser, observer,
minority and spent grants could not start a second job.

* All six worker replays failed before board contact. All six attempts
  against the [alternate TLS leaf](alternate.log) spent fresh grants
  and their retries failed.
* [Conflicting enrollment](enrollment-0.log) left the start key empty.
  With matching local enrollment, the [foreign job](foreign-0.log)
  and [stale epoch](stale-0.log) each consumed one start. The
  [coordinator](partial.log) refused both profiles. Only the matching
  worker joined. It received [no policy](no-policy-1.log) before
  roster expiry. All four board listeners remained empty. This covers
  coordinator rejection and a successful welcome, without a corrupted
  welcome injection.
* [Linux fleet binding](check-qualification-cm5-fleet-binding.gz),
  [membership](check-test-cm5-members.gz), [revocation](check-test-cm5-revoke.gz)
  and [seven historical replay targets](replay.gz) passed. The replay
  log includes expected failures for deliberately altered records.
* [One crash](single.log.gz) restored one saved tile and executed 143.
  [Two crashes](cross.log.gz) saved three tiles on the first launch
  and another 140 on the second. The last launch restored 143 and
  computed one. Both final launches had zero retries and 36 policy
  acknowledgements. Final launch through coordinator exit took 46,892
  and 17,606 ms respectively. These shared host measurements exclude
  teardown and grant issuance. Linux reaped all six boards and gateways
  at each cut before restart. The issuer and store survived both cuts.
* [Linux quorum](reg-qualification-cm5-quorum.gz) restored nine maps
  and denied a minority start. [Unpinned signed gateway tests](reg-qualification-cm5-native-auth.gz)
  passed normal dispatch, board loss, lost acknowledgement, malformed
  requests and padding checks. A lost acknowledgement led to 145
  executions for 144 credited tiles. Retry requires pure work.
