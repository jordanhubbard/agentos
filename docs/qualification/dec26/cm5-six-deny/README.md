# Admission with one misissued worker certificate

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Previous six-VMM runs](../cm5-six-vmm/)

## Boundary

The coordinator requires all six slots on first admission. A worker
lost after admission can be replaced or have its pure work retried.
Neither retry nor degraded operation is allowed to bypass initial
membership. The service already checked the leaf DNS name and roster.
The new diagnostics report the failed initial count, rejection count
and current map, and identify the last map reached by each worker
when its request stream fails. No secret or certificate bytes are
logged. Admission still has a 30-second deadline.

This experiment uses isolated TCG Arm virt boards on one host.
Each worker runs Ubuntu under its own agentOS VMM with a single
vCPU. The coordinator boots Linux directly. The host creates a new
CA, distinct keys, certificates and initramfs images on each run.
Trust the lab CA, host, guests, clocks and console captures. The
receipts cannot attest a worker or establish a physical CM5, V3D
or DMA boundary. A valid certificate can still be misused by a
compromised holder for its own slot.

## Reproduce

Follow the [six-board setup](../../../../tools/cm5-pool/README.md#six-guest-workers-behind-six-agentos-vmms).
Set CM5_ARM_SYSROOT and CM5_ARM_CC for the Arm compiler and verified
guest dependencies. With a private empty lab on this host run

```sh
set -eu
export CM5_LAB=$(mktemp -d)
export CM5_QEMU_CPUS="0,1 2,3 4,5 6,7 8,9 10,11 12-15"
timeout -k 10 1050 taskset -c 0-15 make -j6 qualification-cm5-six-deny
make test-cm5-six-deny-pair
make qualification-cm5-six-deny-replay
make qualification-cm5-six-replay
```

Only the first command after the exports launches boards. The next
checks the fresh lab. The last two use archived evidence. Use a
different CM5_LAB for the host network tests. Keep generated images
and credentials private. No physical device or shared link is needed.

## First run

All seven guests returned status 2. The [first Make invocation](first.txt)
then called the receipt checker from the temporary initramfs directory,
where no rule was available. The [failed receipt](first/result.json)
remains unchanged. The [manual check](strict.log.gz) verified those
captures. The corrected rule selects the repository explicitly.

## Corrected pair

The [launch extract](pair.txt) lists identities in issuance order,
starting with the coordinator, then slots 0 through 5. Both runs
used the [same programs](programs.sha256). The [toolchain](versions.txt)
lists the parent revision first. The live test compares both executables
using cmp. Those comparisons ran separately against this pair before
being included in the recipe.

| Case | Observations |
| --- | --- |
| [Wrong certificate](six-deny/6.log.gz) | Slot 2 received its own key with a worker-3 leaf. Two identity refusals include the existing slot 0 wrong-slot attempt. Only slots 0, 1, 3, 4 and 5 joined. All five lost the request stream at map 0. All seven processes exited 2. |
| [Correct issuance](six/6.log.gz) | Six joins. All six workers contributed on every map. Each step verified all 32,771 points. The final sum was 4,031,247 with no retries. All seven processes exited 0. |

[Paired replay](qualification-cm5-six-deny-replay.log.gz) checked
14 distinct boots, per-board VMM and network markers, exact worker
console bytes, ordered termination and the coordinator's results.
It rejected substituted membership, timeout in place of identity
refusal, missing denial, map progress, extra output and a dispatch.
Removing six-deny/console-3.json from a temporary archive also
[failed replay](incomplete.log.gz) with CM5_SIX_PROOF set to the copy.

[Previous four scenarios](qualification-cm5-six-replay.log.gz) passed
offline replay. Live host regression commands were
[make test-cm5-members](test-cm5-members.log.gz),
[make test-cm5-requests](test-cm5-requests.log.gz),
[make test-cm5-timeouts](test-cm5-timeouts.log.gz),
[make test-cm5-revoke](test-cm5-revoke.log.gz) and
[make test-host](test-host.log.gz). No new OS or GPU claim is made.
