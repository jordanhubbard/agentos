# Connect to the dedicated setup manager

Use [menu option 4](../ssh-menu/) for diagnostics or [option 5](../control-menu/) for unauthenticated Pi UART control on a trusted cable. Both enroll a private management image.
The login grants **full root on the manager**. It can bypass installer
checks. The PC and Pi diagnostic disks contain no SSH server. Keep this
machine online separately when observing a reboot. No physical deployment
has been tested. Do not attach real targets or run an installation without
approval for the specific devices, impact and recovery.

On a trusted Linux x86-64 workstation build the client with
`make GUEST_OS=none management-client`. It uses /usr/bin/ssh. Keep
current/operator and current/host.pub in a private owned directory,
with mode 0700 for the directory and 0600 for both files. No symlinks,
spaces or expansion characters in the absolute credential path. Protect
the whole enrollment and its ancestors. Only the workstation needs
the operator private key. Keep it separate from the manager disk.

For authorized isolated management use the dedicated link to 10.0.2.15
on port 22. Do not use an overlapping routed network. Independently
authenticate the SHA-256 **of the complete host.pub file** recorded at
enrollment. A digest read from the same untrusted copy cannot establish
identity. Set HOST_PIN to that digest. The following are separate actions.

    tool=$PWD/_build/tools/agentos-ssh
    keys=$SSH_MENU_OUT/current
    "$tool" "$keys" "$HOST_PIN" status
    "$tool" "$keys" "$HOST_PIN" install
    "$tool" "$keys" "$HOST_PIN" shell

Status checks UID zero and prints the manager's current Linux boot UUID.
Install enters the menu without selecting a drive. Return at the first
prompt cancels with exit 2. Shell starts an interactive login. Both
require a local terminal. Stop on unexpected boot identity or key errors.
Removing authorized_keys in RAM blocks fresh logins until reboot. Existing
sessions and other media copies remain a separate concern. Replace the
enrolled disk and trusted pins when rotating credentials.

## Read a running collector

Follow the [collector setup](../usb-two-tty/) to identify the adapter,
load its drivers and start the collector on the manager. The local
client reads an already running collector. Protect console content,
including any credentials printed by target software. The target can
emit arbitrary bytes. Never display the raw frame on a terminal.

    umask 077
    work=$(mktemp -d)
    "$tool" "$keys" "$HOST_PIN" capture --usb 1 AOS-LAB >"$work/initial"
    "$tool" "$keys" "$HOST_PIN" capture --usb 1 AOS-LAB "$session" "$offset" >"$work/next"

Use the actual slot (0 or 1) and verified serial. Omit --usb and its
arguments for the legacy default collector. Require exit zero. Discard
partial output on error. The first line is JSON, followed by exactly
length binary bytes. For continuation use the collector's boot_id,
distinct from the manager boot ID, and the next absolute byte offset.
For the initial frame use capture.discarded_bytes plus length as
the next offset. For subsequent frames use offset plus length. Record
skipped bytes as data loss. The client verifies length and continuity
before output. It cannot make a redirected file atomic. Use
[agentos-console](../usb-two-tty/) to maintain private archives. A
changed collector requires a fresh capture. Raw retrieval does not
authenticate the device behind the cable.

The optional prefix `--loopback PORT` before the private directory
addresses only 127.0.0.1 for VM tests. OpenSSH uses a temporary host file
and a fixed alias with strict checking, no ambient SSH config, no identity
agent and no forwarding. See [OpenSSH client settings](https://man.openbsd.org/ssh_config).
