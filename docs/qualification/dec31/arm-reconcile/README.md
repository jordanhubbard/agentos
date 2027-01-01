# Recover the Arm progress receipt over pinned SSH

[Issue #468](https://github.com/jordanhubbard/agentos/issues/468) ·
[Criteria](criteria.txt) · [Parent](base) · [Environment](versions)

## Operator procedure

Use the [private manager inventory](../arm-placement/#operator-contract).
Update the Arm manager initrd and dispatcher together. The private
helper now expects `aos-node progress REQUEST` and includes the
request in the JSON receipt. Numbered commands are unchanged.

1. Set MGMT_POOL to the enrolled inventory. Require a fresh target,
   fresh manager and exclusive operator control. Use a unique 32-digit
   lowercase hexadecimal MGMT_REQUEST or leave it unset for an ID
   from /dev/urandom. Never reuse the ID for new work.
2. Run `make GUEST_OS=none management-place` once. Save stderr, including
   the original MGMT_MANAGER and MGMT_REQUEST printed before dispatch.
3. On missing output, prevent further dispatch. Keep the original pool
   and pins. Set MGMT_MANAGER and MGMT_REQUEST to the saved pair and run
   `make GUEST_OS=none management-reconcile-arm`. Check the arm-reconcile
   job, matching manager and request, progress, sequence 6, epoch 2,
   retired worker 1 and stopped counters. Repeated reads consume no
   target sequences. Inventory size does not indicate live membership.
4. If inspection fails, preserve the lock, claim and console evidence.
   Treat execution as uncertain. Never replay a request, guess the next
   sequence or redirect work to another member. Follow the
   [recovery procedure](../../runbook.md) under independent fencing.

## Trust and failure behavior

The [dispatcher](../../../../xtask/src/bin/agentos-place.rs) rechecks
the selected boot and role on the SSH command connection. The
[Arm helper](../../../../tools/management/node.c) creates the one-use
claim before opening the port. Under the exclusive channel lock it
records 32 ID bytes and six 39-byte target replies only after validating
the complete job. The claim stays in the manager's volatile /run.
No target protocol change or new target authority is required.

Inspection requires a shared nonblocking lock on an existing regular,
unmarked control file. It reads a fixed 266-byte regular claim without
following its final symlink. It rebuilds each expected request, validates
reply checksums, order, grants, active and retired masks and epochs, and
checks progress and both terminal snapshots. It never opens the target
port. A killed or failed exchange can leave the guard marked even when
all replies are present. Inspection refuses that case. Direct output
failure inside the helper differs from loss of a completed reply after
the helper flushes it successfully.

Trust the dedicated SSH manager, its administrator and private control
link. IDs correlate jobs and grant no authority. The checksum cannot
prevent deliberate forgery. A receipt concerns a past operation. It
cannot establish current liveness, a persistent target identity,
cross-boot durability, distributed ownership or partition safety.

## Reproduce

Use the [PC admission prerequisites](../pc-admission/#reproduction)
and the previous [paired management setup](../pc-reconcile/#reproduction).
Set PC99_ADMIT_DISK, MGMT_ARM, MGMT_DEPS, GNU_EFI_SOURCE and the compact
MGMT_WRITER for the legacy regression. Use private regular files only.
Each pair runs two Linux KVM SSH managers over loopback, an installed
Arm virt and a Q35 EPYC-Milan-v2 target under TCG. The three test runs
overlapped on a shared host. The replay uses the committed receipts.

```sh
set -eu
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true MGMT_PROFILE=compact
unset AOS_PC99_DISPLAY
out=$(mktemp -d)
make GUEST_OS=none test-management-node test-management-place
make GUEST_OS=none test-management-node CC="clang -fsanitize=address,undefined -fno-sanitize-recover=all"
MGMT_RESULT="$out/discard" timeout -k 15 800 taskset -c 8-15 make GUEST_OS=none qualification-management-pc-reconcile
MGMT_RESULT="$out/ordinary" timeout -k 15 800 taskset -c 16-23 make GUEST_OS=none qualification-management-pc
MGMT_RESULT="$out/legacy" timeout -k 15 800 taskset -c 24-29 make GUEST_OS=none qualification-installed-pair
make GUEST_OS=none qualification-management-pc-replay
taskset -c 0-6 make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
```

## Failure injection and evidence

The [paired test](../../../../xtask/tests/management/installed_pair.rs)
refuses inspection before submission and checks a wrong manager role,
a stale boot and an unrelated request. It then requires two identical
Arm inspections, one with a stale unrelated member. The discarded
scenario redirects the actual progress helper's output to /dev/null
over pinned SSH. The operator obtains its first receipt by inspection.
This tests lost reply data after successful command completion. SSH
transport loss during execution and manager loss are separate cases.
Truncating the disposable claim after inspection must prevent another
read while duplicate dispatch stays blocked. Both cases require the
independent sequence 7 STATUS to match all four stopped counters.

* [Component tests](node.gz) and [Clang ASan/UBSan](sanitize.gz)
  exercised the wire sequence, both lock refusals, malformed claims
  and six modified frames whose XOR still passed. The [initial build](initial.gz)
  used the old test call signature. [Dispatcher tests](place.gz) check
  request correlation and retirement. [Host suite](host.gz) passed
  including 684 focused tests with 174 ignored.
* [First discard](discard.gz) passed. The [first ordinary run](ordinary.gz)
  confirmed progress, repeated inspection and [sequence 7](ordinary/node.jsonl).
  It failed later in the restarted Arm diagnostic. STATUS 14 timed out
  and the manager [blocked the retry](ordinary/arm-runtime-restart/control-loss.json)
  as required. Independent inspection returned exit 255 with zero bytes
  in [late.bin](ordinary/arm-runtime-restart/late.bin). Preserve this
  [failed result](ordinary/result.json). Missing terminal evidence
  prevents using it as a successful installation run.
* The [legacy regression](legacy.gz) passed with the updated Arm manager.
  The [observations](legacy/overlap.jsonl) bracket 23.018 seconds with
  the PC stopped, including Arm work, inspection and target restart.
  Both restart archives passed [placement replay](legacy-replay.gz).
  [Additional regressions](regression.gz) covered earlier installations
  and management console continuity.

The original test resumed the target before opening an independent
reader. That left an interval with no open reader, though the failed
capture cannot prove exactly where bytes were lost. The revised
[restart test](../../../../xtask/tests/management/reboot.rs) opens
the abandoned channel on the held SSH shell while the owned target
is still stopped. It waits for the reader-ready acknowledgement, then
resumes the target. It consumes no data before seeing the exact guard
refusal from the second helper. This remains a terminal diagnostic
after both workers retire. The four-second alarm, 400 ms wait and
three-second dd limit remain. The live and offline checks now compare
all 39 bytes against the last STATUS 13 counters, including the new
sequence and checksum. Replay also challenges truncation and a counter
change with a repaired checksum.

## Final checks

The [same-source repeat](normal.gz) passed with the original reader
before the revised test. This limits what we can infer about the
failure. Two fresh deployments then passed with the reader
open before resume and stricter checks. Each recorded one timeout, one blocked
invocation and a full late STATUS with unchanged counters.

| Final deployment | Live test seconds | Progress | Stopped counters also seen at sequence 7 |
|---|---:|---:|---|
| [Both replies discarded](read-discard.gz) | 112.25 | 179 to 4949 | [5190, 0, 5193, 0](read-discard/arm-reconciled.json) |
| [Both submissions ordinary](read-ordinary.gz) | 102.75 | 426 to 10438 | [10909, 0, 10912, 0](read-ordinary/arm-reconciled.json) |

Both final runs retained key revocation, duplicate denial, PC checks,
Arm restart, installed disk identity and scratch cleanup. The discarded
runs use the same fixed test ID on distinct disposable manager boots.
Production operators should choose fresh IDs. The first three PC runs
(discard, ordinary and normal) used the original reader. The final
runs used CPU masks 16–23 and 0–7 respectively. The ordinary repeat
used 8–15. The durations above include the installation test itself,
excluding Make prerequisites. They do not measure job latency.

[Replay](replay.gz) verified nine successful PC admission pairs across
the three suites and the original failed run's empty delayed response.
It rejects mismatched request and action, stale counters, changed grant
and swapped manager. Run `make GUEST_OS=none qualification-placement-replay`
for the legacy archive. These local receipts cannot establish an SSH
session independently. [Final host tests](final-host.gz) passed including
684 focused tests with 174 ignored. The new code runs on the management
side and in tests. No change to the target OS, new OS gate or physical
test. Keep physical acceptance deferred.
