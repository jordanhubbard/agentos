# One execution slot under a native Arm manager

[Issue 441](https://github.com/jordanhubbard/agentos/issues/441) ·
[Acceptance](../../acceptance.md#local-arm-execution-admission) ·
[Build and recovery](../../runbook.md#local-arm-execution-admission) ·
[Trust](../../../TCB.md#arm-local-admission-image)

This historical result describes commit c287ef8a14. See the
[private service profile](../arm-flood/README.md) for the current layout.

## Local authority

The [composition](../../../../boards/rpi5/admission.system) contains
four Microkit PDs. Both children are statically allocated, each with
a 2000 µs budget per 10000 µs period. Limiting execution does not
return those reservations or RAM to a pool.

```text
controller -- PPC 0 START/STOP/STATUS --> manager
first      -- PPC 1 (denied) ----------> manager -- TCB suspend/resume --> first
second     -- PPC 2 (denied) ----------> manager -- TCB suspend/resume --> second
first  RW counter ---------------------> manager RO
second RW counter ---------------------> manager RO
```

The [contract](../../../../kernel/agentos-root-task/include/contracts/arm_admission.h)
uses Microkit channel identity. The [manager](../../../../boards/rpi5/admission.c)
starts at priority 105, ahead of the workers at 103 and 102. It
suspends both in init. The controller at 100 resumes the first
through a call to the manager. Controller execution while that
higher-priority child spins depends on the child's scheduling budget.
Three changing counter samples precede eviction. The manager stops
the first TCB before advancing the epoch. It refuses reuse, an
overlapping request, a stale epoch, malformed length, a wide ID and
two invalid stops. The second child writes its own counter then
faults on a write to the first page. The manager checks sender,
fault type, address and access direction, stops the child and
advances again. The controller checks 4096 consecutive snapshots.

The [debug configuration](config.txt) uses the pinned Microkit 2.3.1
SDK on one CPU. No host RPC, remote issuer, guest VMM, persistent
lease, reboot continuity or cross-machine exclusion is exercised.
No hardware boot, formal guarantee or real-time bound follows.

## Evidence

All measurements ran on madmax in local scratch under
/home/jkh/.cache/agentos/next.ftY9dNpZ/period/preflight. The first two
[version lines](versions.txt) identify the repository parent and
scratch base. The [tested overlay](stable.sha256) records source
inputs before this result writeup. The [commands](../../runbook.md#local-arm-execution-admission)
cover the new suite, original Arm suite and host and repository gates.

| Build | Direct | FAT | Negative | Local evidence under _build/evidence |
|---|---:|---:|---|---|
| [First fixed build](result.json) | 264 ms | 364 ms | [Exposed](exposed.txt) | busy, arm-admission-YOcnQI |
| [Independent rebuild](repeat.json) | 261 ms | 362 ms | Premature execution | cancel, arm-admission-RYAniL |

[Boot events](events.jsonl) include QMP quit. These wall times include
serial polling. Both [direct](node.txt) and [FAT](node-fat.txt) runs
reached the full assertion sequence. Missing, changed and extended
FAT payloads stopped before the kernel. The separate [default profile](default.json)
passed in v5, arm-wZMvwC. Its Pi image compared byte for byte with the
prior desktop-kit-jDGMGk diagnostic. Host results are in [host.txt](host.txt).
The optional remoteos-sdl binary was absent. The ignored desktop SATA
test passed in the separate Make target.

The original compile lacked stdint.h. The first deliberately exposed
worker caused an unexpected fault and a kernel warning about an
unexecuted reply. The handler now suspends the unexpected child and
any other active worker before refusing further requests. The warning
is fatal to the harness even in this negative control. The initial
builds [differed](initial-diff.txt) at the low bytes of the AGENTOS IMG
FAT creation and modification times. Compare [first](initial.sha256)
and [repeat](initial-repeat.sha256). One scratch copy also failed a
documentation checksum check before running and was restored from
the tested overlay. The final staggered builds pinned UTC and the
board build epoch. All four [outputs](SHA256SUMS) compared identical.
The [U-Boot tool warnings](build-warnings.txt) remain.

The private bundle _build/evidence/arm-admission-YOcnQI contains
these four files, compressed disks, build inputs, reports and source
for the board composition. Both compressed disks were decompressed
and compared with the tested originals. Check [media.sha256](media.sha256)
from that directory. See [payload and kernel hashes](inputs-built.sha256).
This is a standalone diagnostic, outside the automatic installer and
its reviewed hash set. No physical media was touched.

The repository [gate](gate.txt) exited zero with 45 board PASS
records on the [first overlay](first.sha256), including two-guest
routing and durable reconciliation. The subsequent timestamp change
is confined to the Arm diagnostic FAT copy outside that gate. Both
final admission runs, the default Arm suite and host checks exercised
the updated harness. The ordinary gate does not exercise this optional
composition. Full logs remain in period/preflight/node-arm.
