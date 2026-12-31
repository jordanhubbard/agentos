# HP and Pi diagnostic media preflight

[Hardware acceptance #468](https://github.com/jordanhubbard/agentos/issues/468)
is deferred. This check identifies a private QEMU diagnostic kit. It
cannot install an operational cluster. **Keep the automatic EFI writer
off physical machines.** No target device argument is accepted.

## Frozen inputs

The [previous build](../../dec29/paired-software/) produced the compact
PC99 and Pi 5B archives. The software reference for this recheck is
9e8171aaeab597dbe38f26fbc251642cf957ff6e. This reuses enrolled artifacts.
It does not claim a fresh build from that commit. The following source
comparison was empty for the listed paths.

    git diff --name-only 44eb775c4 9e8171aae -- kernel platform services boards tools/management tools/efi tests/child-spawn

[Exact image and writer identities](preflight.json) include the
manifest hash. Do not change pins to accommodate a new GPT identifier.
Rebuilds with different bytes require a new reviewed enrollment.
The [source](../../../../xtask/tests/compact_media.rs) checks a fixed
manifest before using its filenames, stages its four members and the
separate EFI writer as private regular files, and checks their hashes.
It streams each decoded image into SHA-256 with a one-byte overrun
check. Geometry is 8,000,000,000 bytes for PC99 and 16,000,000,000
for Pi 5B. No expanded output file is needed. The pass concerns those
private copies only. It assumes trusted directories, host and tools.
Do not rely on the result if files change before later use.

## Reproduce on Linux

Use the [previous build inputs](../../dec29/paired-software/#build-and-test),
with build and install_dir referring to the reviewed private evidence
directories. Supply a local Cargo cache and the pinned SDK. The first
command group requires no QEMU or device access.

    export CARGO_NET_OFFLINE=true TMPDIR=/var/tmp
    export BOOT_KIT="$build/boot-kit" MGMT_WRITER="$install_dir/install.img"
    make GUEST_OS=none qualification-compact-preflight

[Preflight](final.gz) passed all three tests. The private substitution
test rejects a changed manifest, provision receipt, either compressed
disk, a different writer, a final manifest symlink and a writerless
FIFO. Small-stream tests reject truncated compressed input, wrong
decoded lengths and a wrong digest. The [independent check](hashes)
used sha256sum on the manifest, its members and writer, then streamed
zstd -dc into sha256sum for each raw image. [Host](host.gz) passed with
666 focused tests and 152 ignored. [Unit tests](unit.gz) passed after
restoring an import lost while extracting the shared input helpers
([initial compiler failure](unit-initial.gz)).

For end-to-end rechecks, supply [EFI dependencies](../../dec21/admission-efi/)
and [management dependencies](../../dec21/management/). Keep VM drives
on private scratch space. MGMT_RESULT must be a new absolute path.

    export BOOT_KIT_SHA256=18b79f73d8693d388d16e5cad86e24da93e0e5123a44e7427e8cf07041890ee0
    make GUEST_OS=none qualification-efi-verify
    export MGMT_ARM="$build/pair/arm" MGMT_PROFILE=compact
    MGMT_RESULT="$(mktemp -d)/result" make GUEST_OS=none qualification-management
    cargo test --locked --offline -p xtask --test management --test compact_media
    make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

## Criteria for entering physical testing

1. Resolve [#492](https://github.com/jordanhubbard/agentos/issues/492).
   The [latest private schedule](../../dec30/trace-request100/) missed
   all three screens. Require the unchanged 30-boot gate. Finish the
   software portion of [#516](https://github.com/jordanhubbard/agentos/issues/516)
   before declaring feature completion. Keep native DMA, physical
   VideoCore and hardware fencing claims open until measured.
2. Freeze the actual release source, toolchain, manifest, board inputs
   and recovery artifacts. Repeat the OS gate, media preflight, EFI and
   SSH checks for that exact candidate. This rehearsal grants no waiver.
3. Prepare independent management power, network and console capture.
   On the [HP 24-cb1xxx Ryzen 3 5425U](../../followup.md), check UEFI
   and Full HD output. Assume no working firmware COM path until measured.
   Arrange display capture and local recovery if USB serial misses early boot.
   For Pi 5B separately verify firmware, board revision, debug connector
   and UART wiring. The Arm virt runtime is a surrogate. Never substitute
   the Pi 4 negative-control DTB on the Pi 5.
4. Before any change, identify the exact removable device by stable ID,
   capacity, serial and physical port. Record existing mounts, backup and
   verified restore path, expected downtime, proposed command, readback
   plan, power recovery and rollback. Obtain approval for that exact
   operation. Never infer approval from a preflight receipt.
5. Capture power-on through restart, record console gaps and independently
   verify the machine behind SSH. Check key withdrawal and collector loss,
   then test isolation and DMA with real devices. HP plus Pi tests mixed
   placement. Same-ISA migration requires a second compatible host.

## Console reconnect during rotation

The [first management run](mgmt.log.gz) passed before the shared
input helper extraction. [All four roles](initial-roles.json) obtained
a privileged shell on the separate Linux service processor. In the
[repeat](recheck.log.gz), [the role test](recheck-roles-only.json)
passed, but the separate reenrollment test stalled 4,096 bytes short
of the second 1 MiB boundary. Make exited 2. A successful result.json
alone therefore cannot establish full management qualification.

The expanded [test](../../../../xtask/tests/management.rs) sends four
4,096-byte chunks on separate connections immediately after byte
1,048,577. It confirms each length over SSH before closing the socket,
reconnects to send the rest and checks the full byte pattern at the
original boundary. The [old collector](old-pages.log.gz) saw each
increment but stalled 8,192 bytes short after the next reconnect.
The test neither resends the data nor extends the original boundary
deadline.

[Linux virtio console](https://github.com/torvalds/linux/blob/master/drivers/char/virtio_console.c)
distinguishes a host disconnect from device removal in port_fops_read.
The [collector](../../../../tools/management/init.c) used to close the
guest descriptor on EOF and wait one second before reopening. It now
keeps the port open across host disconnects and backs off for 50 ms on
EOF. Read errors other than EINTR retain the old reopen path. This
removes a window in which newly arriving data could be discarded.
The observed shortfalls do not identify which component lost each byte.
No reliable delivery guarantee is inferred for arbitrary disconnects,
VM crashes, hardware UARTs or loss before the first port open.

Run the isolated regression with MGMT_DEPS as above.

    timeout -k 10 650 cargo test --offline -p xtask --test management -- --ignored --exact management_reenrollment --nocapture

[EFI verification](verify.json) passed in 276.928 seconds with no
remaining child processes. [PC99](verify-pc99.log.gz) and
[Pi 5B](verify-pi5b.log.gz) matched the enrolled disks on the
[QEMU devices](events.jsonl.gz). The verifier ran independently
of the management change. Physical durability remains untested.

Both isolated reruns ([first](fixed1.log.gz), [second](fixed2.log.gz))
and the [full run](fixed-full.log.gz) passed the expanded test. Each
verified the second segment boundary and the retained stream through
byte 3,145,901, reporting 2,097,152 bytes discarded by normal rotation.
The final [management result](management.json) matches both disk pins
and the writer checked by preflight. [All four roles](roles.json)
confirmed root on the dedicated management machine, denied wrong host,
wrong key, reverse forwarding and enrollment replay, and tested key
revocation. The role summaries replace the SSH identity output with a
root-shell boolean and omit local ports. The [final host suite](host-final.gz)
passed with 666 focused tests and 152 ignored. This change is confined
to the Linux management environment and qualification tools. No new
seL4 OS gate or physical hardware claim follows.
