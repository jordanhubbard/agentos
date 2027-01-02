# Private control station clients

For a trusted Linux x86-64 workstation with glibc, GNU timeout and
OpenSSH. Authenticate operator.tar against a separately retained digest
before extraction. Extract under a fresh private parent. Run
`sha256sum --strict -c SHA256SUMS` before use. Keep the two clients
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
