# Bound incomplete commands on six TLS workers

[Issue #516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Base and tools](versions)

A worker previously allowed 120 seconds for a complete command header,
then started a new 30-second tile budget. Even an authenticated
coordinator could hold part of a header past the usual tile deadline
and still launch computation. The [worker](../../../../tools/cm5-pool/network.c)
now waits up to 120 seconds for one byte of plaintext. After reading
it, the worker sets one CLOCK_MONOTONIC deadline 30 seconds ahead.
The remaining header, payload, prelaunch checks and tile response
share that deadline. Policy transfers and finish admission count header
time too. Existing board operations and finish acknowledgement have
their own bounds. This does not synchronize coordinator and worker
clocks, bound time before the first read, cancel active work or fence
a disconnected node. No wire change. Rebuild workers and gateways
and refresh executable pins.

## Paired test

The [coordinator](../../../../tools/cm5-pool/test_requests.h) used
six ordinary Linux worker processes, loopback mutual TLS, disposable
credentials and the software Vulkan profile. All test tiles were CPU
work. It sent the first byte to four workers, waited 16 seconds,
completed two headers, then waited another 16 seconds before offering
the remaining bytes. Two idle peers received fresh work after that wait.

| Slots | Command | Original | Fixed |
|---|---|---|---|
| 0, 1 | Generated input, header split after byte one | Both answered | Both exited 2 during header |
| 2, 3 | Supplied input, header and payload split | Both answered | Both exited 2 during payload |
| 4, 5 | Fresh generated input after idle | Both verified | Both verified and exited 0 |

[Before](before.txt) and [after](after.txt) both measured 32,000 ms.
Any reply byte on the late commands fails the test. The
[harness](../../../../tools/cm5-pool/test_network.c) also checks worker
exit codes and diagnostics. [Original](before.trace) and [fixed](after.trace)
strace excerpts associate each worker log open and cm5-tile memfd_create
entry by PID. This mandatory step in [launch](../../../../tools/cm5-pool/launch.c)
occurred 12 times before and 8 after, including six readiness probes
in each run. Only the two idle peers reached a second launch after
the fix. The traces establish launch entry, while the verifier checked
the two fresh results. No physical module or GPU claim.

## Reproduction

Install the [pool prerequisites](../../../../tools/cm5-pool/README.md).
The [initial build](old.txt) lacked spirv-as on PATH. Both paired runs
used the cached SPIRV-Tools version in [versions](versions). Use a
private directory and retain only the public logs, excluding credentials.

```bash
set -eu
umask 077
d=$(mktemp -d)
export VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json
mkdir "$d/base"
git archive 3d72bd518ec32c47d1afc7fc0ede676529fb40b5 | tar -x -C "$d/base"
cp tools/cm5-pool/{test_network.c,test_requests.h} "$d/base/tools/cm5-pool/"
for n in before after; do
  rc=0
  (if test "$n" = before; then cd "$d/base"; fi
   timeout -k 10 380 taskset -c 0-23 strace -f -e trace=openat,memfd_create -o "$d/$n.trace" make GUEST_OS=none test-cm5-requests CM5_LAB="$d/$n") || rc=$?
  echo "$n exit $rc"
  cat "$d/$n"/request-clock-*.log
done
for suite in test-cm5-deadlines test-cm5-revoke test-cm5-expiry qualification-cm5-network; do
  timeout -k 10 380 make GUEST_OS=none "$suite" CM5_LAB="$d/$suite"
done
timeout -k 10 480 make test-host BUILD_TMP_DIR="$d/build-host"
make GUEST_OS=none policy-check
timeout -k 15 590 taskset -c 0-15 make -j6 GUEST_OS=none qualification-cm5-dispatch-policy CM5_LAB="$d/native"
```

Adjust CPU affinity to the host. Use the four-board Microkit SDK
2.3.1 agentOS e60776ac-cr2 for the last command as in the
[dispatch policy setup](../cm5-dispatch-policy/). The original failure
is expected. The .rc files record top-level command status.

## Regression results

The [request suite](after-tests.txt), [three paused process cases](deadlines.jsonl),
[revocation and finish scenarios](revoke.jsonl), [credential expiry tests](expiry.jsonl),
[network suite](network.jsonl), [host tests and policy check](host.gz)
passed. The [six QEMU Arm boards](native.jsonl) completed 144 tiles in
each run, with 144 native executions and zero retries normally or one
retry under denied or expired dispatch. The latter two cases exercise
gateway policy under fault. Only the hosted suite injected late headers.
