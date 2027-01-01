# CM5 worker command boundaries

[Issue #516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Toolchain and original revision](versions)

An authenticated coordinator could append bytes to a valid command in
one TLS record. Workers acted on the prefix. The [receiver](../../../../tools/cm5-pool/network.c)
now checks SSL_pending after the last expected byte and exits 2 on
surplus plaintext before accepting a welcome, applying a policy list,
launching a tile or forwarding a finish. This covers the final decrypted
record only. Independent records, future data, peer intent and the
validity of a later command require separate checks. No wire format,
PD, kernel or device ownership changes. Rebuild workers and gateways
and refresh any executable pins before deployment.

## Paired regression

Six Linux pool-net workers, loopback TLS, disposable certificates and a
fault-injecting coordinator. Each slot first passed a CPU tile with the
split three bytes into the header or one byte before the payload ended.
Then the coordinator appended a zero byte on even slots or a full
24-byte finish command on odd slots. Slot 2 received the header separately.

| Slots | Command | Original replies | Fixed replies |
|---|---|---|---|
| 0, 1 | Generated input | 2 | 0 |
| 2, 3 | Supplied input | 2 | 0 |
| 4, 5 | Finish | 0 | 0 |

[Original](old-workers.txt) and [fixed](fixed-workers.txt) use identical
test sources. The final fixture tests for even one response byte.
All six fixed workers logged exactly one framing rejection and exited 2,
including the two finish cases where silence alone proves nothing.
The malformed welcome also failed. A separate [policy test](policy-workers.txt)
rejected an overlong list before application and failed acknowledgement.

[Original](old.trace) and [fixed](fixed.trace) strace excerpts associate
each worker log open with its calls to [launch](../../../../tools/cm5-pool/launch.c)
via the mandatory cm5-tile memfd allocation. Count calls once, excluding
resumed lines. The original had 16 starts, the fixed had 12, exactly
one readiness probe and one valid tile per worker. This measures entry
into launch. Computation of valid tiles was independently checked by
verifying returned values.

Each .gz contains combined Make output and each .rc its exit code.
The initial before run with a full reply read and the final old run
both failed as expected (2). The after and fixed runs passed all four
request scenarios. Members passed 14, jobs 18, policy 99 and integration
36 scenarios, with overlap across suites. Host tests and policy-check
passed. Vulkan used Mesa software rendering. No physical CM5 or VideoCore
qualification, OS release gate or formal assurance is implied.

## Reproduction

Use the [pool prerequisites](../../../../tools/cm5-pool/README.md) and a
private scratch directory. Run from the patched repository root.

```sh
set -eu
umask 077
d=$(mktemp -d)
export VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json
mkdir "$d/base"
git archive 7346480a4a5259c9828ffc6933ef59951b1dabaa | tar -x -C "$d/base"
cp tools/cm5-pool/{test_network.c,test_requests.h,test_revocation.h} "$d/base/tools/cm5-pool/"
for n in old fixed; do
  rc=0
  (if test "$n" = old; then cd "$d/base"; fi
   timeout -k 10 240 taskset -c 0-23 strace -f -e trace=openat,memfd_create -o "$d/$n.trace" make GUEST_OS=none test-cm5-requests CM5_LAB="$d/$n") || rc=$?
  echo "$n exit $rc"
  grep 'overlong slot' "$d/$n/request-tail-root.log"
done
for suite in test-cm5-members test-cm5-jobs test-cm5-revoke qualification-cm5-network; do
  timeout -k 10 380 make GUEST_OS=none "$suite" CM5_LAB="$d/$suite"
done
timeout -k 10 480 make test-host BUILD_TMP_DIR="$d/build-host"
make GUEST_OS=none policy-check
```

Use Bash for brace expansion. Adjust CPU affinity to match the host.
Only retain the selected logs, never the scratch credentials.

## Gateway regression

The additional native run used six AArch64 QEMU virt boards under TCG
with seL4 workers, host TLS gateways and the four-board Microkit SDK
2.3.1 agentOS e60776ac-cr2 build. See [setup and fault definitions](../cm5-dispatch-policy/).
This checks that ordinary gateway traffic and policy faults still work.
The malformed frame tests above used hosted workers.

```sh
timeout -k 15 590 taskset -c 0-15 make -j6 GUEST_OS=none qualification-cm5-dispatch-policy CM5_LAB="$(mktemp -d)"
```

[All three runs](native.jsonl) verified 144 tiles each. Normal completed
in 46.104 s with no retry. Revocation and expiry each required one retry
and completed in 52.100 s and 74.283 s respectively, measured from
start to coordinator exit. See [slot 2](dispatch.txt) and [image hashes](images.sha256).
