# Recovery after a replacement also fails

[Issue 453](https://github.com/jordanhubbard/agentos/issues/453) ·
[Acceptance](../../acceptance.md#consecutive-arm-crash-recovery) ·
[Runbook](../../runbook.md#arm-cold-replacement-after-uart-loss)

The previous two-identity scheme reused the boot-2 token on any
further attempt, colliding with its permanent issuance record. The
[slot](../../../../xtask/src/qualification/quorum/membership/worker.rs)
now increments a checked u64 boot number before proposing a successor.
The controller consumes each replacement handle to bind the new
child. Only that supervisor can certify death. It checks the prior
dispatch, denies takeover before publishing the observed exit,
discards the exit transaction response, verifies durable exit and
requires another proposal. Each replacement checks that its immediate
predecessor's exit cannot be replayed and its own dispatch cannot be
claimed twice.

The [failure injection](../../../../xtask/src/qualification/arm/port.rs)
kills a progressing replacement in the crash case. The same three
local etcd voters restart twice. Both runs advanced terms 2 → 3 → 4
with stable cluster and member identities. Logs for the second failure
use a child directory. The supervisor and store survive logically.
The counter lives in supervisor memory. Supervisor loss, physical
fencing and recovery from lost voter state remain outside this test.
No guest memory, active connection or worker state transfers.

| QEMU virt input | First replacement µs | Second replacement µs | Third boot replies |
|---|---:|---:|---:|
| [Direct](f453.jsonl) | 1880454 | 1911301 | 4344 |
| [FAT](fat453.jsonl) | 2707373 | 2646664 | 4135 |

Timings start before SIGKILL and end on observed progress. They
include voter restart, admission and at least 4096 replies. They
exclude failure detection and do not predict a service recovery bound.

## Reproduction

Use the Linux scratch environment from the [kit](../admission-kit/versions.txt),
[overlay](trial.sha256) on the same scratch base, and etcd 3.5.16 as
in the [first trial](../arm-fence/README.md). The narrative followed
the checks. The direct run used the runbook command. For FAT, let
arm point to the absolute output directory of a passing
`make qualification-arm-admission`. In a disposable checkout run

```sh
set -eu
mkdir admission
cp "$arm/port.raw" "$arm/port-boot.bin" admission/
sha256sum --strict -c boards/qemu-aarch64/admission.sha256
unset ARM_PORT_IMAGE
TMPDIR=/var/tmp AOS_PORTABLE_LAB=1 timeout -k 15 230 make qualification-arm-fence
```

[Direct](f453.json) and [FAT](fat453.json) each finished five cold
replacements, including the three earlier UART cuts. The FAT trial
used a newly built xtask with the portable disk path. The previously
published archive is unchanged. With the direct environment restored,
`make qualification-arm-reconcile qualification-arm-authority qualification-arm-cleanup`
passed the [regressions](regressions.jsonl). The [host results](checks.txt)
cover cargo test --offline -p xtask, make qualification-desktop-write
and make test-host policy-check. No target code changed.
