# Private control station clients

For a trusted Linux x86-64 workstation with glibc, GNU timeout and
OpenSSH. Authenticate operator.tar against a separately retained digest
before extraction. Extract under a fresh private parent. Run
`sha256sum --strict -c SHA256SUMS` before use. Keep all three clients
together. Neither needs the checkout. Never install setuid.

The installer runs on a separate Linux manager. Its SSH login grants
full root access. Keep the operator key off the boot media and use a
dedicated management link. These clients cannot authenticate the board
on the other end of a serial cable. Anyone on the Pi debug UART can
issue commands. Use the isolated QEMU lab only. There is no SSH server
inside either diagnostic target.

## Confirm the manager

Supply MGMT_ENROLLMENT as the canonical absolute private directory with
operator and host.pub. Obtain MGMT_HOST_SHA256 independently from the
reviewed host.pub file digest. Protect both files and every parent from
other writers. Set MGMT_LOOPBACK_PORT to the lab SSH forward, with the
QEMU host as the workstation.

    set -eu
    umask 077
    export PATH=/usr/bin:/bin
    unset MGMT_POOL
    export MGMT_ENROLLMENT MGMT_HOST_SHA256 MGMT_LOOPBACK_PORT
    MGMT_MANAGER=$(./agentos-ssh --loopback "${MGMT_LOOPBACK_PORT:?}" \
        "${MGMT_ENROLLMENT:?}" "${MGMT_HOST_SHA256:?}" status)
    export MGMT_MANAGER
    printf '%s\n' "$MGMT_MANAGER"

Check the returned management boot UUID against the intended session.
For emergency administration replace status with shell in the SSH
invocation at a local terminal. Never derive approval from a boot UUID.
A key rotation requires new trusted credentials. A reboot changes the UUID.

To open a root terminal or installer only on the reviewed boot, pass the
UUID you just checked. Run one command at a time from a local terminal.

    ./agentos-ssh --loopback "$MGMT_LOOPBACK_PORT" "$MGMT_ENROLLMENT" "$MGMT_HOST_SHA256" shell-reviewed "$MGMT_MANAGER"
    ./agentos-ssh --loopback "$MGMT_LOOPBACK_PORT" "$MGMT_ENROLLMENT" "$MGMT_HOST_SHA256" install-reviewed "$MGMT_MANAGER"

Both modes check UID 0 and the boot UUID inside the SSH session before
executing the action. A mismatch reports "different management boot"
and exits 73. Recheck the intended machine and enrollment before doing
another status review. Keep the expected UUID fixed through a retry.
The existing shell and install modes accept the current boot.

## Installed QEMU pair

Run the unpacked client on the supervisor host while serve-qemu-pair
is active. Use the same absolute private PAIR_STATE. No checkout is
needed in the client directory. Do not copy session.json or private
credentials to another host. Choose pc-runtime or arm-runtime.

    export PAIR_ROLE=pc-runtime
    ./agentos-ssh --pair "$PAIR_STATE" "$PAIR_ROLE" status
    export PAIR_BOOT='replace-with-reviewed-boot-id'
    ./agentos-ssh --pair "$PAIR_STATE" "$PAIR_ROLE" shell-reviewed
    PAIR_OFFSET=0 ./agentos-ssh --pair "$PAIR_STATE" "$PAIR_ROLE" console-next

Use the next byte offset in the header to resume. Check skipped bytes.
These root sessions belong to separate ephemeral Linux managers. The
credentials expire with the supervised session. With all shells closed,
the following requests shutdown of both managers. Check supervisor exit
and the next preflight before trying to use the saved pair again.

    ./agentos-ssh --pair "$PAIR_STATE" "$PAIR_ROLE" stop

### Retain console output across disconnects

Keep the verified clients together in a private directory. The console
watcher starts its sibling agentos-ssh for each sample. With the same
PAIR_STATE, PAIR_ROLE and reviewed PAIR_BOOT as above, select a new
absolute directory under a private parent. Run separately for each role.

    unset MGMT_PREVIOUS MGMT_PREVIOUS_SHA256 MGMT_USB PAIR_OFFSET MGMT_ARCHIVE_SHA256
    export MGMT_ARCHIVE="/absolute/private/path/first"
    export MGMT_SAMPLES=3 MGMT_INTERVAL_SECONDS=2
    ./agentos-console --pair-watch

Choose 1–256 samples spaced 1–60 seconds apart. Each connection has
a 15 second timeout with a two second kill grace period. The process
stops on error. Each success prints one JSON line after saving a raw
frame. Keep the last archive_sha256 separately along with the role and
reviewed boot. Raw frames may include secrets and terminal controls.
Do not print them. Check skipped for discarded bytes.

After completion or interruption, set MGMT_SAMPLES to the number of
complete frames with receipts. Keep the archive path and any predecessor
settings unchanged. Audit offline using the digest from the last receipt.

    export MGMT_ARCHIVE_SHA256='replace-with-last-archive_sha256'
    ./agentos-console --audit

Require pin_verified, the expected boot_id and acceptable skipped count.
If a receipt is missing or the audit fails, preserve the files and
investigate before continuing. For a successful audit, use its last
filename and last_sha256 to start a new segment on the same boot.

    export MGMT_PREVIOUS="$MGMT_ARCHIVE/000"  # substitute the audited last filename
    export MGMT_PREVIOUS_SHA256='replace-with-audited-last_sha256'
    unset MGMT_ARCHIVE_SHA256
    export MGMT_ARCHIVE="/absolute/private/path/second" MGMT_SAMPLES=3
    ./agentos-console --pair-watch

Retain all earlier segments and receipts. Each digest covers the direct
predecessor frame and current segment. A reboot requires a fresh review
and a new initial capture. An archive proves consistency with the saved
digest under a trusted account. It cannot authenticate the attached board.

## Submit one option 5 Arm diagnostic

Use a private absolute MGMT_JOURNAL directory on trusted local Linux
storage with O_TMPFILE and directory locking. Select a fresh 32-digit
lowercase hexadecimal MGMT_REQUEST. Retain it with the manager UUID,
serial and journal. The lab must attach the FTDI adapter as ttyUSB0,
load its driver, release other collectors and start the matching fresh
Arm virt target only after WAITING FOR PRIMARY. The helper waits up to
30 seconds. The PC diagnostic is outside this placement protocol.

    export MGMT_USB_SERIAL=AOS-LAB MGMT_JOURNAL MGMT_REQUEST
    ./agentos-place usb-progress

If the response is lost, keep the original identity and request.
Use `./agentos-place usb-reconcile` to inspect without resubmitting.
If inspection fails, fence the target independently before reuse.
A manager reboot loses the manager claim. Never redirect the request
to a replacement boot. `./agentos-place usb-history` reads the completed
journal offline. It cannot establish current idleness.
