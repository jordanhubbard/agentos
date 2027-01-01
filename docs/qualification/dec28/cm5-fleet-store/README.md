# Worker admission during majority loss and full voter restart

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Base revision and versions](versions.txt) ·
[Harness](../../../../xtask/src/qualification/quorum/cm5/worker_race.rs)

## Reproduce

Use the [worker loss setup](../cm5-fleet-cut/#run) with private lab
directories, KVM, ARM TCG and etcd 3.5.16. The three voters and all
VMs run on one Linux host. The test uses direct child handles for
SIGKILL and disposable credentials and data directories.

```sh
export CM5_QEMU_CPUS="0,1 2,3 4,5 6,7 8,9 10,11 12-15"
timeout -k 10 350 taskset -c 0-23 make GUEST_OS=none qualification-cm5-fleet-cpu-cut CM5_LAB="$(mktemp -d)"
```

## Result

The [verified run](verified-qualification-cm5-fleet-cpu-cut.gz) took
26.23 seconds inside the Rust test. Six Linux workers consumed separate
grants and verified five CPU steps. ARM 0 recomputed the interrupted x86
tile and the [coordinator](verified-coordinator.log.gz) refused step six.

1. Read the six committed start records and resolve the elected leader
   by endpoint. Kill that process and one follower. The remaining voter
   served a serializable local read identical to slot 2's original record.
2. Boot the same slot 2 image against that voter. Its [transaction](verified-minority.log.gz)
   timed out. The worker reported an unconfirmed start and exited 2.
   It made no claim that the grant had already been used.
3. Kill the last voter. Restart all three from their own data directories.
   Check all [member and cluster IDs](verified-voters.jsonl) and require
   a common leader in a higher term. The term advanced from 2 to 3.
   Compare all six key records including values, versions and revisions.
4. Boot the same image again. The [eighth boot](verified-reboot.log.gz)
   reported a spent grant and exited 2. Recheck all six records. Both
   denied boots sent TLS handshake bytes to the voter relay and zero
   bytes to the job relay. Neither reached a policy exchange or probe.

Use `gzip -dc` for compressed logs. The pilot counted seven boots in
its summary because it included the minority attempt and excluded the
last reboot. The final checker counts initial boots and all distinct IDs
separately and requires the transaction timeout. Voter excerpts retain
startup, restart, publication and readiness events grouped by process.
The .sha256 files identify the guest executables. No boot images,
credentials or voter directories are included.

## Scope

This exercises an already committed grant. A timeout on a fresh grant
can still leave a committed transaction. Preserve the records and fence
potential owners before authorizing replacement. Process death cannot
establish resilience to stale storage, power loss or compromised voters.
The Linux lab does not qualify physical CM5, VideoCore, DMA or seL4
isolation. No VM state moved between machines.

## Independent client deadline

The [repeat](repeat-qualification-cm5-fleet-cpu-cut.gz) failed before
restart. The [worker console](repeat-minority.log.gz) showed a safe
denial but no etcd timeout line. The worker's independent ten-second
watchdog killed and reaped the child first. The original checker had
only accepted a server timeout or client context deadline. It now also
accepts the exact post-waitpid message from
[permit_finished](../../../../tools/cm5-pool/permit.h). A generic
unconfirmed denial alone still fails. The worker continues to require
a confirmed transaction for admission. No production timeout changed.

For the second CPU placement use the same Make invocation with
`taskset -c 16-31` and
`CM5_QEMU_CPUS="16,17 18,19 20,21 22,23 24,25 26,27 28-31"`.

Both reruns exercised the watchdog and passed. The [first placement](final-qualification-cm5-fleet-cpu-cut.gz)
took 27.62 seconds and the [second](fixed-qualification-cm5-fleet-cpu-cut.gz)
took 32.27 seconds inside the Rust test. Both had eight distinct boot
IDs, six admitted workers and unchanged records across the restart.
These times include VM boot and fault injection. The [host log](host.gz)
covers the exact-message test, formatting, policy, make test-host and the
offline xtask suite with 688 passed and 83 ignored.

The final [software Vulkan interruption](final-qualification-cm5-fleet-cut.gz)
and [duplicate-start race](final-qualification-cm5-worker-race.gz) passed
without voter loss. Reproduce them with the first placement and fresh
lab directories using `qualification-cm5-fleet-cut` and
`qualification-cm5-worker-race`.
