# Arm admission under continuous denied calls

[Issue 442](https://github.com/jordanhubbard/agentos/issues/442) ·
[Issue 443](https://github.com/jordanhubbard/agentos/issues/443) ·
[Acceptance](../../acceptance.md#arm-admission-under-ipc-load) ·
[Runbook](../../runbook.md#arm-private-ipc-and-child-fault-qualification) ·
[Trust](../../../TCB.md#arm-local-admission-image)

## Why stop the service too?

In the first QEMU experiment only the caller was suspended. The
[diagnostic dump](late-denial.txt) concatenates decimal values without
separators. It shows 4278 progress updates and 4281 denials just after
eviction. The final seven fields read 0, 3, 3, 4278, 1, 4282, 3.
The first service count advanced once after suspension of its worker.
An immediate response to another request could therefore observe
state that was still changing. The new [manager](../../../../boards/rpi5/admission.c)
suspends both TCBs before reporting vacancy, even on a fault. It
does not drain the interrupted call or recycle either TCB.

## Authority

The [composition](../../../../boards/rpi5/admission.system) creates
six application PDs on one CPU. The [SDK configuration](../node-arm/config.txt)
and [kernel hashes](inputs-built.sha256) identify the debug kernels.
The controller has no access to worker pages. It reads snapshots using
the [seven-word contract](../../../../kernel/agentos-root-task/include/contracts/arm_admission.h).

| PD | Protected call destination | Private authority |
|---|---|---|
| Controller | Manager | Status, one-shot start and stop |
| Manager | None | Four child TCBs, read-only counters, fault handling |
| First worker | Service A | Its own progress page, 2000/10000 µs |
| Second worker | Service B | Its own progress page, 2000/10000 µs |
| Each passive service | None | Separate slot, writable denial page |

The controller's slot 74 carries the manager PPC badge. Worker slots
74 instead name separate service endpoints. Both services use one ELF
with independent writable state. Each worker replaces an initially
empty word, submits an invalid two-word replacement and checks that the
previous value survived. The first leaves a nonzero word behind. Only
the first worker continuously requests management status from its own
service. After at least 4096 completed refusals the controller evicts
the pair. The second service starts with an empty word. The second
worker's attempted write to the first counter faults. The controller
then checks both pairs' counters through 4096 calls.

Slot 2 remains a fault path with a child badge. The raw control invokes
that capability directly using the status label. Delivery retires the
sender and its service without a management response. The badge
determines the victim. Labels, message length and addresses only
inform the diagnostic output. Only a controller call can start the
replacement. A fault outside the active pair still closes admission.
Debug serial, notifications, worker-supplied progress values and
residual state in suspended TCBs limit the assurance of these tests.

## Observations

The [QEMU harness](../../../../xtask/src/qualification/arm.rs) compares
every CNode entry in the QEMU and Pi composition reports against the
[reviewed slots](../../../../boards/rpi5/admission.caps). It also
requires the deliberately miswired image to differ. The report check
does not measure kernel state at run time.

Ten independent final builds, including eight additional repetitions,
matched the [four image hashes](SHA256SUMS) and all three generated
CNode report files byte for byte. Each [trial](trials.jsonl) covers
ten QEMU processes. Positive and deliberate rejection paths both count.

| Scenario | Boots | Elapsed ms including QMP quit |
|---|---:|---:|
| [Direct](node.txt) | 10 | 465–667 |
| [FAT](node-fat.txt) | 10 | 668–767 |
| [Worker cross-write](crash.txt) | 10 | 466–569 |
| [Raw fault status](raw.txt) | 10 | 468–667 |
| [Service cross-write](service-crash.txt) | 10 | 465–671 |
| [Exposed child](exposed.txt) | 10 | 61–164 |
| [Miswired channel](miswired.txt) | 10 | 60–166 |
| Missing, changed or extended FAT payload | 30 | 160–265 |

Ordinary evictions observed 4099–4318 published replies. In eight of
20 cases the service had recorded one extra denial after accounting
for three initial refusals. This does not establish whether a reply
had reached the worker. The counters were stable for all 4096 checks
after turnover. These are host elapsed times on a shared TCG machine.
There is no hard deadline or measured upper bound for physical CPUs.

The three fault variants leave the manager and second-worker binaries
unchanged. Worker injection also preserves the service ELF. The service
injection uses the ordinary first worker and a test service ELF that
faults on the next refusal after 4099 denials. Only the first service
reaches this condition. Stopping the passive service with its caller
still blocked did not prevent the successor from using its own service.

## Evidence locations

The first two [versions](versions.txt) lines identify the development
parent and scratch base. The [first](first.sha256), [reviewed](reviewed.sha256),
[worker fault](fault.sha256) and [final](final.sha256) overlays correspond
to the [run list](runs.jsonl). The [result](result.json) and
[repeat](repeat.json) use the final overlay. The [original suite](default.json)
still produced a Pi image identical to desktop-kit-jDGMGk. The
[host checks](host.txt) include the separately run SATA regression.
The optional remoteos-sdl binary was absent. [U-Boot host tool
warnings](build-warnings.txt) remain.

On madmax, raw logs are under /home/jkh/.cache/agentos/next.ftY9dNpZ/period/preflight.
Use arm-flood for Make logs, cancel/_build/evidence for the primary
Arm result, busy/_build/evidence for repeats and v5/_build/evidence for
the default suite. The [private bundle](media.sha256) under
_build/evidence/arm-admission-XZeMt2 contains only ordinary boot images,
build dependencies, reports and composition source. The compressed
disks were decompressed and compared with their originals. No physical
boot, membership, remote authorization, cross-machine handoff or
long-term persistence is established.

Both repository gates exited zero with 45 board PASS records each.
The first used the first overlay in gate. The [final gate](gate.txt)
used the final overlay in tests and included durable two-guest VNET
reconciliation. The optional admission runs above provide the
separate evidence for this profile.
