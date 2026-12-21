# Witnessed cold service trial

[Criteria](../../acceptance.md#cold-restart-after-witnessed-activation-loss)
and [protocol](../../custody.md#cold-service-after-a-witnessed-release).
Run with the same local NVMe, Buildroot, QEMU, etcd and OpenSSL
inputs as the [witness experiment](../custody-witness/README.md).
The last two hashes in versions.txt are source parent and build base.
The overlay was checked against final.sha256 before execution.
Initial trials used first.sha256 and predated the post-admission
manifest check. The results here refer to the final overlay.

```sh
set -eu
export TMPDIR=/var/tmp
unset AOS_KEEP_CHECKPOINT GUEST_EXPORT_TEST GUEST_IMPORT_TEST GUEST_EXECUTE_TEST AOS_VOLUME_ROOT AOS_CUSTODY_COLD
cargo test --offline -p xtask
make test-host policy-check qualification-desktop-write
export AOS_CUSTODY_LOSS=witnessed
for phase in claimed retired
do
    for slots in 2 3
    do
        timeout -k 15 405 make qualification-checkpoint-supervisor AOS_CUSTODY_COLD=1 AOS_SUPERVISOR_PHASE="$phase" AOS_SUPERVISOR_SLOTS="$slots"
    done
done
timeout -k 15 405 make qualification-checkpoint-supervisor AOS_SUPERVISOR_PHASE=retired AOS_SUPERVISOR_SLOTS=2
```

Use a separate invocation for each deliberate failure. Check the
error string and retained evidence. A timeout or early failure does
not pass a refusal test.

```sh
timeout -k 15 405 make qualification-checkpoint-supervisor AOS_CUSTODY_LOSS=witnessed AOS_CUSTODY_COLD=damage AOS_SUPERVISOR_PHASE=retired AOS_SUPERVISOR_SLOTS=3
timeout -k 15 405 make qualification-checkpoint-supervisor AOS_CUSTODY_LOSS=witnessed AOS_CUSTODY_COLD=boot AOS_SUPERVISOR_PHASE=claimed AOS_SUPERVISOR_SLOTS=3
timeout -k 15 405 make qualification-checkpoint-supervisor AOS_CUSTODY_LOSS=witnessed AOS_CUSTODY_COLD=late AOS_SUPERVISOR_PHASE=claimed AOS_SUPERVISOR_SLOTS=3
timeout 30 make qualification-checkpoint-supervisor AOS_CUSTODY_LOSS=consumed AOS_CUSTODY_COLD=1 AOS_SUPERVISOR_PHASE=claimed AOS_SUPERVISOR_SLOTS=2
```

The trial uses QEMU virt boards on one Linux host with three local
mTLS voters. The guest and its boot files receive no changes for
recovery. The host uses a console workload and a private network.
The test observer injects the specified failures only on scratch files.

## Observed outcomes

| Receipt | Prior release → new admission → clean stop | Records | Kill to fresh service |
| --- | --- | ---: | ---: |
| [Claimed, two](claimed2-1.json) | 10 → 11 → 12 | 3 | 35755 ms |
| [Claimed, three](claimed3-1.json) | 12 → 13 → 14 | 4 | 35360 ms |
| [Retired, two](retired2-1.json) | 10 → 11 → 12 | 4 | 35930 ms |
| [Retired, three](retired3-1.json) | 12 → 13 → 14 | 4 | 36139 ms |

Each interval starts immediately before killing the custodian and
includes reaping, adverse probes and setup through a fresh HTTP payload
check. It excludes the earlier time the board was paused and the later
shutdown checks. It measures neither migration downtime nor uninterrupted
service. Both three-slot trials include loss of the prior release reply.
The per-case JSON lines select process, authorization, recovery and
transaction events. In each successful cold run the cold client's
transaction outcomes were refusal, admission, refusal, refusal, stop,
refusal and refusal. The last refusal is an attempted admission after
stop. Both activation readbacks matched exactly. All cases including
deliberate refusals ended with zero remaining children and scratch
removed. The [host results](checks.txt) include the incompatible mode
refusal. No full board gate was repeated for this host harness change.

The [cleanup-only case](retired2-control.json) ended without a reboot.
The [changed volume](retired3-damage.json) failed reconstruction of
the expected disk before admission. The [changed boot manifest](claimed3-boot.json)
failed against the retained pre-loss digest. [Late mutation](claimed3-late.jsonl)
failed on the exact manifest bytes to be parsed. It retained ownership
and revoked the temporary role with no second guest. These three
negative cases returned nonzero status as required. There was no
physical device test, external fence or guest memory recovery.
