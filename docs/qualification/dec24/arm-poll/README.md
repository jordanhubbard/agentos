# ARM installer startup without monitor wakeups

[Acceptance](../../acceptance.md#arm-installer-event-loop-496) ·
[Issue 496](https://github.com/jordanhubbard/agentos/issues/496) ·
[Versions and base commit](versions.txt) · [Source overlay](sources.sha256)

The [original 431 s timeout](../arm-startup/README.md) lacked an event
loop trace. Its 150-byte firmware prefix recurred in 25 of 40 disposable
starts under syscall tracing at a 19 s cutoff. In one such run the
[host waited 18.19 s](waits.txt) in a poll with nearly 600 s requested,
until interrupted. The timer log ended with IRQ asserted. The two logs
lack a common clock. Probing the monitor could wake a delayed start.

[QEMU 10.2.1](https://github.com/qemu/qemu/blob/v10.2.1/util/aio-posix.c#L731-L763)
selects an event monitor at initialization. A
[reported rearming race](https://patchew.org/QEMU/20261124010351.3166118-1-ken@kenjo.org/)
in the [io_uring path](https://github.com/qemu/qemu/blob/v10.2.1/util/fdmon-io_uring.c#L333-L386)
is consistent with this sensitivity. We cannot attribute the original
timeout to an exact instruction. Tracing perturbs the timing. These
short experiments do not estimate the incidence of untraced timeouts.

On the pinned Linux host, [the launcher](../../../../xtask/src/arm_efi.rs)
returns ENOSYS for io_uring_setup through an inherited seccomp filter.
It sets no_new_privs in the child and fails launch if setup fails.
Scope includes the AAVMF emulator and its descendants in standalone EFI
and management tests. Host configuration, x86, management Linux and the
installed image remain unchanged. This switch grants no isolation credit.
Recheck both profiles when updating QEMU before removing it.

## Comparison

Four concurrent QEMU virt TCG Cortex-A57 VMs each use one vCPU, 1 GiB,
AAVMF, a writer and a private sparse target. No monitor or NIC is present.
An exploratory strace ENOSYS injection reached the scan in 20/20 starts
versus 6/20 defaults. The [initial filter trial](pilot.json) saw 20/20
versus 8/20. That trial lacked explicit waitpid accounting for tracees.
The [final harness](../../../../xtask/tests/arm_efi_timers.rs) alternates
mode by lane and round, verifies syscall results and reaps each tracee.
It samples serial at the 11 s deadline. A missing scan at cutoff is
censored. A scan alone says nothing about completion of the write.

## Reproduction

Use the [management prerequisites](../../dec21/management/README.md)
through the exported input paths, local scratch and the
[lockfile](../../dec23/guest-disk/qualification.lock) as Cargo.lock.
The comparison requires Linux with working io_uring for the control,
seccomp, strace with kill-on-exit, and permission to trace child processes.
Use the [inventory setup](../../runbook.md) for AAVMF_DIR and
GNU_EFI_SOURCE. Start with a fresh output parent.

```sh
set -eu
out=$(mktemp -d /var/tmp/startup.XXXXXX)
unset AOS_TEST_MGMT_PAUSE BOOT_KIT BOOT_KIT_SHA256
MGMT_RESULT="$out/timers" timeout -k 15 440 make qualification-arm-efi-timers
if AOS_TEST_MGMT_PAUSE=1 MGMT_RESULT="$out/paused" timeout -k 10 1200 make qualification-management
then exit 1
fi
jq -e '.passed == false and .error == "injected ARM prelaunch pause"' "$out/paused/result.json"
for trial in A B C
do
    MGMT_RESULT="$out/$trial" timeout -k 10 1200 make qualification-management
    jq -es 'length > 0 and all(.qmp == false) and any(.writer)' "$out/$trial/startup.jsonl"
done
timeout -k 20 300 make qualification-efi-inventory
cargo test --locked --offline -p xtask
make test-host policy-check
```

## Observations

[All 40 starts](starts.jsonl) sampled at 11,000 ms. The [final comparison](result.json)
reached the writer on 20/20 fallback starts and 5/20 default starts.
All 15 remaining controls had 150 serial bytes and a final poll asking
for 599 whole seconds plus a fraction. The harness reaped all 40 QEMU
processes. Only the final poll and timer trace sizes are retained for
each start. The [earlier trace excerpt](waits.txt) shows the IRQ state.

The [forced pause](paused.jsonl) reported prelaunch, PC zero, two USB
disks and zero serial bytes and [failed as intended](paused.json).
The [standalone run](inventory.json) observed [inventory completion
and shutdown](inventory.jsonl) on AAVMF and both PC paths. The
[host run](host.txt) includes repeated tests across Cargo and Make.
Ignored integration cases receive no credit from the default suite.

Trials [A](A.json), [B](B.json) and [C](C.json) passed all four
management roles. Both writers returned the expected disk hashes.
All 12 sessions checked rejection of a wrong server key, a wrong
client key and revoked access. No successful start used the monitor.
Session identifiers and forwarded ports are omitted. These results
cover disposable QEMU targets with a separate administrative VM.
Physical boot, power-loss persistence and installed SSH reachability
on the HP and Pi still require hardware acceptance.
