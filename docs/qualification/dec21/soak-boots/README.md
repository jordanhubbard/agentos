# Mixed boot evidence for issue 460

The [replay command](../soak-reader/README.md) checks each completed
pair while a run is active. Missing terminal results still fail
qualification. Retain these paths together when moving a run.

```text
_build/evidence/soak-*/{events.jsonl,mixed-*.log,move-*.log,result.json}
_build/evidence/handoff-*/
_build/tmp/agentos-qemu-*.boot-timing.json
_build/tmp/agentos-qemu-*.log
```

Only retain the relevant files in a private directory. Logs can
include privileged console output and host paths. The checker uses
the recorded names to identify siblings within this layout. It
never follows the absolute path printed in the boot log.

The [reader](../../../../xtask/src/qualification/soak.rs) verifies
the forwarded port, Linux identity, terminal, file and process,
network and package checks, and three interleaved NIC exchanges.
It compares the console bytes printed by the harness to the retained
serial capture. The native checks cover isolated network queues,
async task budgets and cancellation, allocation and reuse, and IPC
recovery. The timing record must agree on duration, source revision,
worktree state and serial identity. A run must keep the same SSH
port, agentOS image, guest bundle and QEMU configuration hashes.
Boot IDs must be unique. A PID alone cannot prove process lifetime
or cleanup. Check the service and its control group separately.

## In-progress evidence on madmax

At 04:42 UTC on December 22 the [clean run](soak-7qAVVg.json)
had seven completed pairs. Authenticated boot times ranged from
600842 to 693704 ms. The [older control](soak-BbufAN.json) had 29
completed pairs with a different revision and local changes. These
are distinct runs. Neither replay returned success. The active
workspaces were read only. The [initial checker](initial.json)
incorrectly required root completion before native output. Both
orders occurred. Only the native checks have a fixed order relative
to one another.

## Reproduction of denials

In a disposable directory with the layout above copy the first
nine event rows, the first two mixed and move logs, their handoff
directories and both timing and serial pairs. Use the same expected
revision as the clean run. Unmodified and restored copies must report
two complete cycles and terminal false. Apply each change separately
to the second pair and restore it before continuing.

* [Mixed controls](mutations.jsonl) remove the packages line,
  duplicate the files-processes line, change the SSH forward port,
  or reuse the first boot name. Independently change elapsed_ms,
  clean status, revision or each recorded artifact hash. Remove the
  serial file, replace it with a symlink, append text, or remove
  the allocator assertion from both copies of the serial bytes.
* [Handoff and ordering controls](regressions.jsonl) replace each
  named file with the text changed, repeat either first log in the
  second slot, or change mixed-1 to mixed-2 in the event stream.

All 24 changed copies failed replay. The [component results](checks.txt)
cover cargo test --offline -p xtask, make test-host policy-check and
make qualification-desktop-write. The [reader hash](source.sha256)
was verified on the 22737f39fc source content before these checks.
This change only affects host evidence validation.
