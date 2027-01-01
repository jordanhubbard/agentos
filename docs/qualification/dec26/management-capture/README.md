# Management console retention over SSH

[Issue 543](https://github.com/jordanhubbard/agentos/issues/543) ·
[Criteria](criteria.txt) · [Build inputs](versions.txt) ·
[Trust boundary](../../../TCB.md#dedicated-management-guest)

## Reading the offsets

After logging in to a dedicated management VM, use
`cat /run/capture.json` and `wc -c </run/target`. The report contains
only counters derived by the collector. No target text enters the JSON.
Report absence means the collector is starting, rotating, unavailable
or running older code. Never substitute zero for missing data.

* `rotations` increments on the first byte beyond each full 1 MiB.
* `target_start` is the zero-based position of the first byte of
  /run/target in this boot's captured stream. Add the current file
  length for the end position, exclusive.
* `discarded_bytes` counts the prefix overwritten on this VM. It is
  also the offset of the oldest locally retained byte. After the first
  rotation, /run/previous contains exactly 1 MiB immediately preceding
  /run/target.

To copy a consistent prefix, record the management boot ID from
/proc/sys/kernel/random/boot_id and the report. Read the current length.
Copy /run/previous if rotations is positive and exactly that many bytes
from /run/target. Use SSH without a PTY and direct the untrusted bytes
to a private file. Check lengths and reread the report and boot ID.
Discard the copy and retry on any mismatch, missing file or failed read.
The collector withdraws the report before renaming segments and
publishes the complete replacement by rename. New bytes within the
current segment may arrive during the copy. A writer that continually
outruns a reader can prevent a consistent copy.

There are at most two named raw segments. Long-lived open descriptors
can keep unlinked files alive. Both offsets and files reset with the
management VM. A target reconnect appends to the same stream. Offsets
cannot prove target identity, distinguish a restart or measure upstream
serial loss. Preserve evidence externally before destroying this VM.
The trusted operator can modify logs. A collector failure shuts down
management and says nothing about target state.

## Pressure and failure tests

The [baseline](before.log.gz) could not supply an offset report after
one full segment. The [initial fixed run](first.log.gz) and
[extended test](fault.log.gz) booted a real diskless x86 Linux VM
under KVM. A host Unix socket supplied deterministic binary data via
QEMU's diagnostic virtio port. SSH retrieved the raw bytes without a
PTY and compared the entire retained suffix. The harness disconnected
the sender after the second checkpoint and opened a new connection.

| Bytes sent | Rotations | Discarded | Previous | Current |
|---:|---:|---:|---:|---:|
| 1,048,576 | 0 | 0 | absent | 1,048,576 |
| 1,048,577 | 1 | 0 | 1,048,576 | 1 |
| 3,145,901 | 3 | 2,097,152 | 1,048,576 | 173 |

After reenrollment the operator made /run/capture.next a directory
in the disposable VM. After denying login with the removed key, the
harness sent 1 MiB plus one byte. Offset publication failed with
EEXIST and PID 1 powered down the VM. Replay remained denied.
This injects a path conflict, not a physical storage fault.

## Reproduce

Use the [pinned dependencies](../../dec21/management/) and
[private writer setup](../efi-management/) on Linux with KVM.
Set MGMT_DEPS and MGMT_ARM as described there. Use only the isolated
QEMU lab. Neither profile needs a physical disk.

    cargo test --locked --offline -p xtask --test management --bin agentos-management
    timeout -k 10 150 cargo test --locked --offline -p xtask --test management management_reenrollment -- --ignored --nocapture
    make test-host
    lab=$(mktemp -d)
    MGMT_RESULT="$lab/full" MGMT_PROFILE=release09 MGMT_WRITER="$install_dir/install.img" make qualification-management
    env -u MGMT_PROFILE MGMT_RESULT="$lab/legacy" MGMT_WRITER="$legacy_writer_zst" make qualification-management

Require successful exits for both ignored tests and verify each
result.json has passed and scratch_removed set to true. The stage
JSON covers the short boot sessions. The separate reenrollment test
covers rotation and failure. Keep generated images and private logs
out of source control.

## Regression results

[Component tests](unit.log.gz) covered boot snapshots, manifest
validation, writer admission and the concurrent enrollment race.
The [host suite](host.log.gz) and `cargo fmt -p xtask -- --check`
passed. The workspace-wide formatting check reported differences in
[38 unchanged files](fmt-unrelated.txt). Each matched the parent
revision and was left untouched.

The [v0.9.0 rehearsal](full.log.gz) completed in 137.71 seconds.
Its [writer and disk digests](full.json) matched the
[previous run](../efi-management/results.json). All [four roles](full-roles.json)
reported no overwritten bytes, rejected unrelated keys, an incorrect
host binding and reverse forwarding, and denied new logins after
revocation. The harness also checked UID 0 and refused enrollment
replay. Role summaries omit the identity string and loopback port.

The manager runs on x86 KVM for all roles. PC99 cold-boots the
installed disk under TCG. AAVMF writes the Pi diagnostic disk.
Arm runtime exercises the separately pinned Arm virt image. This
does not establish physical target boot, real UART transport, power
loss durability or direct SSH into seL4.

The [legacy rehearsal](legacy.log.gz) passed in 160.11 seconds.
Its [hashes](legacy.json) matched the [prior profile](../efi-management/legacy.json).
The [four legacy roles](legacy-roles.json) passed the same access
controls and capture checks. The two runs overlapped on this host.
Elapsed times are observations only.
