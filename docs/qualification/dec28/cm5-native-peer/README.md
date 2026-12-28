# Authenticate the coordinator before native board contact

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Acceptance criteria](criteria.txt) · [Toolchain and base](versions.txt) ·
[Earlier grant protocol](../cm5-native-bind/)

## Failure and correction

The [original order](before.log.gz) spent a valid worker grant, opened
the board connection and tried to read boot credentials before verifying
the remote peer. The test supplied no credentials. The listening Unix
socket observed the connection from worker 0 and the negative test
failed as intended. A real launcher would also supply boot credentials
and allow probes at that point.

Moving the probe [inside the TLS hello window](hello.patch) passed
[dispatch](after.log.gz) but failed [restart](hello.log.gz) under
concurrent load. All six connections hit the three-second admission
limit. See the [coordinator and worker logs](hello-cut.tar.gz).

In the current v2 path the worker consumes its grant and completes
TLS and hello. Only after validating the first signed policy does
it open the board and read credentials. It checks the session again
after board probes, before acknowledging that policy. The coordinator
requires all six acknowledgements before assigning work. This uses
the existing 30-second policy barrier and preserves the three-second
hello deadline. An early finish frame cannot skip the board check.
A failed probe can leave an enrolled member and a consumed grant.
Fence the failed deployment and issue fresh grants for recovery.

The Linux launcher still boots and provisions boards over UART before
gateway admission. The trusted host can access the credentials directly.
The policy is a signed revocation list. It does not attest the board
or authorize the contents of individual jobs. Unpinned diagnostic
profiles retain the original order.

## Reproduction

Use the [native environment](../cm5-native-bind/) and run the
fixed-ID quorum and restart targets in sequence. Use separate fresh
directories on a filesystem supporting O_TMPFILE. The test has one
Linux host, three etcd voters, six gateways and six QEMU Arm virt
boards with one vCPU each. Negative cases use actual gateway and
coordinator binaries and a listening Unix socket to detect any
connection attempt. The socket does not emulate a board.

```sh
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
timeout -k 15 590 taskset -c 16-31 make -j6 GUEST_OS=none qualification-cm5-native-quorum CM5_LAB="$(mktemp -d)"
timeout -k 15 590 taskset -c 16-31 make -j6 GUEST_OS=none qualification-cm5-native-restart CM5_LAB="$(mktemp -d)"
timeout -k 15 590 taskset -c 16-31 make -j6 GUEST_OS=none qualification-cm5-native-restart CM5_LAB="$(mktemp -d)" CM5_RESTART_MAP=1 CM5_RESTART_AFTER=3 CM5_RESTART_AGAIN=6/23
timeout -k 15 590 taskset -c 0-15 make -j6 GUEST_OS=none qualification-cm5-native-auth CM5_LAB="$(mktemp -d)"
timeout -k 10 210 taskset -c 4-7 make -j1 GUEST_OS=none qualification-cm5-native-{bind,quorum,restart,later,sparse,twice,cross}-replay
for t in test-cm5-members test-cm5-revoke
do
    timeout -k 10 350 taskset -c 0-3 make GUEST_OS=none "$t" CM5_LAB="$(mktemp -d)" || exit 1
done
cargo fmt -p xtask -- --check
make GUEST_OS=none policy-check
taskset -c 2-5 make test-host BUILD_TMP_DIR="$(mktemp -d)"
taskset -c 2-5 cargo test --locked --offline -p xtask
```

## Results

* [Single crash](single.log.gz) restored one tile and computed 143.
  [Two crashes](cross.log.gz) restored 143 tiles and computed one.
  Both finished without retries on the last launch and acknowledged
  six rounds with all six gateways. Times from launch through
  coordinator exit were 70,468 and 29,578 ms respectively on this
  shared host. Neither measures a VM migration pause.
* [Unpinned signed mode](legacy.log.gz) passed normal, board loss,
  lost acknowledgement, malformed requests and padding. Loss of a
  signed reply produced 145 executions for 144 credited tiles.
* [Membership](check-test-cm5-members.gz), [revocation](check-test-cm5-revoke.gz)
  and [host tests](host.gz) passed, including 690 Rust tests with
  85 ignored. [Historical replay](replay.gz) checks earlier captures.
  No new guest image behavior or hardware isolation is claimed.
* Each .rc file gives its command exit code. The tests before, after,
  hello, early-host and ordinary used intermediate revisions. The
  [first policy run](final.log.gz) tested the corrected gateway with
  the alternate certificate before adding the incomplete-roster case.
  The first failure used CPUs 0–15. The hello experiment and the
  corrected quorum runs used 16–31. Restart ran alongside the
  unpinned suite on CPUs 0–15.
* The [final live test](policy.log.gz) completed 144 tiles with zero
  retries in 89,161 ms from launch through coordinator exit. Six
  spent-grant replays failed before board contact. Six new grants
  failed at TLS against a second CA-valid coordinator.cm5 certificate.
  [All six handshakes failed](alternate.log). Each retry failed
  before board contact and both epochs retained unchanged one-use
  records. With the correct pin, the [lone worker](no-policy-0.log)
  completed hello but received no policy when the [coordinator](partial.log)
  could not fill the roster. Its board listener also remained empty.
* The [signed capture](dispatch.tar.gz) passed a separate replay.
  Set LAB to the quorum CM5_LAB directory from the first command
  and run from the repository root.

```sh
d=$(mktemp -d)
tar -xzf docs/qualification/dec28/cm5-native-peer/dispatch.tar.gz -C "$d"
runner=$(realpath "$LAB/native-auth/run")
(cd "$d" && timeout -k 2 15 "$runner" --verify-bound normal)
```

The host and QEMU scenarios above cover the changed Linux tools.
The general OS gate was not rerun for this host-only change.
