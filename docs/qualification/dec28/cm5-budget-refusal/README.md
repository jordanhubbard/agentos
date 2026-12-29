# Refusing an excessive child CPU grant

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) remains
open. This tests the [retained budget](../cm5-native-budget/) with real
seL4 consumption and six concurrent Arm virt QEMU instances. The parent
and its 10 ms plus 1% check are unchanged. Only private test builds
change the root scheduling grant and child workload. See the
[criteria](criteria.txt) and [toolchain](versions).

## Before handing out keys

The first attempt gave board 2 a full second per second. The parent
measured 236734 us for the first probe and stopped before bootstrap.
The attempted active-job test failed (pair.rc 2). The old launcher had
already provisioned boards 0 and 1. Their public key files and READY
records survive in the partial directory of links.tar.gz.

The launcher now checks all six bootstrap records and all 24 probe
charges before generating any board or gateway link keys. It stops
the cohort on a missing or failed bootstrap. In the startup rerun
board 2 charged 247833 us on its first probe. No board received a
link key. The verifier checks all six empty Ethernet captures, no
public key files, no workers or coordinator logs, no READY or results,
and a terminal excess on board 2. An ordinary launch with all six
full-budget images also failed as required (unexpected.rc 2).
Every parent reported the allowance failure. No worker, coordinator
or board key files appeared.

These observations apply to the trusted Linux test launcher and local
serial capture. A coordinator started under a quorum grant may already
be running. TLS setup precedes the check. UART key distribution after
the check remains sequential. A failure there requires destruction
of the cohort. This is neither remote attestation nor atomic admission.

## Active work

The second fixture grants 5000 us every 9000 us on board 2. On the
selected input at map 5 offset 192 the child spins for 84375000 guest
ticks (1.35 seconds) before signalling. The parent still has a two
second deadline. The host requires compliant prior charges and an
actual cumulative overrun on the final failed generation. It also
requires the revocation record, exact error, signed failure and
verified retry. The test does not infer CPU usage from elapsed time.
No fault image belongs on installation media.

In the final paired job run, board 2 charged 66919 us through generation
21. Generation 22 added 575788 us. The cumulative 642707 us exceeded
388791 us at 2367445869 ticks. The parent reported revocation and the
budget error without timeout. The verified job credited 144 tiles in
145 executions with one retry (61444 ms to coordinator exit). The
control credited 144 in 144 executions (47438 ms). These are single
observations under shared host load. Retry is safe for this pure
workload. No general exactly-once semantics follow.

## Reproduce

Use the SDK named in versions, populated submodules and the authenticated
CM5 lab prerequisites. Each live command builds both images in a private
tree. Test artifacts include short-lived key material during execution.
Keep the lab private. The replay needs a host C compiler and libcrypto.

```sh
export TMPDIR=/var/tmp
make -j6 GUEST_OS=none qualification-cm5-tile-startup CM5_LAB="$(mktemp -d)"
make -j6 GUEST_OS=none qualification-cm5-tile-excess CM5_LAB="$(mktemp -d)"
make GUEST_OS=none qualification-cm5-tile-excess-replay
make GUEST_OS=none qualification-cm5-native-auth CM5_LAB="$(mktemp -d)"
make GUEST_OS=none qualification-cm5-quorum-confirm CM5_RESTART_MAP=5 CM5_RESTART_AFTER=12 CM5_LAB="$(mktemp -d)"
make test-host
```

For the ordinary negative run, set FAULT to the startup lab's
tile-reply.*/fault directory. Expect make to fail before provisioning.

```sh
make GUEST_OS=none test-cm5-native-pool CM5_LAB="$(mktemp -d)" \
  CM5_AUTH=1 CM5_ETHERNET=1 CM5_NATIVE_BOARD="$FAULT" cm5_native_modes=normal
```

## Evidence

- pair.gz and partial in links.tar.gz preserve the original failed
  run. periodic.gz and startup.gz built the two independent image
  pairs. The final launcher reused those immutable images via
  test-cm5-native-pool with CM5_AUTH=1, CM5_ETHERNET=1, CM5_NATIVE_BOARD
  pointing at control and CM5_CHILD_BOARD pointing at fault. The modes
  were "normal startup" (refusal.gz) and "normal excess" (job.gz).
  unexpected.gz records the ordinary negative run. The archive preserves
  the final serial and Ethernet captures, results, public verification
  files and image hashes. No private keys are needed to replay them.
- replay.gz checks normal work, startup refusal and active refusal. It
  requires rejection of the earlier partial provisioning and mutations
  introducing a key file, packet data, an insufficient final charge,
  an earlier excess, wrong terminal error or missing revocation.
- check.gz covers make test-host including 642 focused xtask passes
  and 92 ignored. replays.gz covers the earlier budget, response,
  timeout and retry captures. quorum.gz and restart.gz cover the
  three-member etcd 3.5.16 test with 108 saved and 36 resumed tiles.
  The earlier host, history and regress runs are also retained.
- Only the lab launcher, verifier and fault fixtures changed. The
  [base gate](../cm5-native-budget/gate.gz) applies to the unchanged
  OS tree. No new physical, production admission or DMA claim is made.
- auth.gz covers all five authenticated cases using the control image
  from periodic. Normal, loss, unacked, requests and padding each
  credited 144 tiles. Loss and unacked each took one retry.
