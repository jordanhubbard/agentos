# SSH access to the installer and its observers

[Operator guide](OPERATOR.md) · [Criteria](criteria.txt) · [Starting source](base) · [Versions](versions)

The new [Linux client](../../../../xtask/src/bin/agentos-ssh.rs) uses
an independently supplied SHA-256 of host.pub and a private operator
identity. Tests used only isolated QEMU loopback forwards. The client
and agentos-console share the [bounded decoder](../../../../xtask/src/bin/console_io/wire.rs).
OpenSSH handles authentication. This is a full administrative login
on a separate Linux machine. The diagnostic disks contain no SSH keys.

## Reproduction

Use the [private enrollment prerequisites](../ssh-monitor/) including
MGMT_DEPS, USB_MODULE, MGMT_ARM, PAIR_INPUT or both rebuilt images,
KVM and private local scratch. The menu integration test uses fresh
credentials.

    umask 077
    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true MGMT_PROFILE=compact
    make GUEST_OS=none management-client
    cargo test --locked --offline -p xtask --bin agentos-console --bin agentos-ssh
    cargo test --locked --offline -p xtask --test management
    make GUEST_OS=none test-ssh-menu
    make GUEST_OS=none test-keyboard-menu
    make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

For the independent checks retain a private option 4 enrollment.
Set INSTALLER_OUT to its current directory and SSH_SETUP_RAW to its
ssh-setup.raw. Use trusted base_sha256, host_pub_sha256, sha256 and
setup_bytes for INSTALLER_SHA256, INSTALLER_HOST_SHA256, SSH_SETUP_SHA256
and SETUP_BYTES respectively. Supply PC99_BYTES, PI5B_BYTES and their
PC99_SHA256 and PI5B_SHA256 from the same reviewed run.

    work=$(mktemp -d)
    MGMT_RESULT="$work/login" make GUEST_OS=none test-management-client
    MGMT_RESULT="$work/observe" make GUEST_OS=none test-management-client-handoff

## Evidence

* [Login](client2.gz) booted the pinned read-only manager with zero
  writable disks. [Result](login.json) records installer cancellation,
  interactive root login and repeated status checks. The shell wrote
  its boot ID to RAM. A separate pinned channel read it back. A wrong
  file digest, alternate host key, wrong operator, permissive file mode
  and new login after RAM revocation were rejected.
* [Handoff](monitor3.gz) used a USB setup manager, virtual PC and
  Arm virt target. The client read the same manager boot ID before
  installation and after PC handoff. It matched the independent reader's
  [second display frame](final/usb-runtime-1.frame) and both resumed
  UART responses ([first](final/a1), [second](final/a2)) byte for byte.
  The [PC display](final/display.json) appeared 4667 ms after PC launch.
  Each UART payload matched 3029 independently captured bytes
  ([first](final/arm-1.uart), [second](final/arm-2.uart)). The display
  cursor failed on the UART. Unplugging the display bridge made
  default capture fail. The [client](final/operator.json) and
  [observer](final/observer.json) agree on manager identity and rejection
  of new logins after key removal. Manager root and the QEMU host remain
  trusted. Display data originates from the host QMP bridge.
* [Option 4](menu.gz) exercised fresh credentials and required matching
  operator evidence before publication. That run overlapped the decoder
  extraction. The final client and decoder ran separately in client2
  and monitor3. The first monitor attempt had invalid decimal inputs
  ([failure](invalid-input.json)). The corrected [earlier handoff](monitor2.gz)
  used the sizes from [enrollment](../ssh-menu/answers).
  The first shared-reader build failed on SEG visibility ([log](wire.gz)).
  The corrected [frame tests](frames.gz) passed including stale offsets,
  truncation, oversized input and wrong session using the earlier handoff.
* [Management](management2.gz) passed 39 tests with 64 ignored including
  a local listener check for malformed arguments, terminal requirements,
  FIFOs and symlinks. [Host](host2.gz) passed with 743 xtask library
  tests and 209 ignored. [Menu units](unit.gz) passed five and the
  [keyboard suite](keyboard.gz) passed three.

No physical SSH, Pi execution, USB adapter behavior, HP display capture
or persistence of RAM key removal across reboot was established.

## Installed executable

A stripped Cargo test binary and the packaged executable had [different
hashes](initial-builds.sha256). Both Make targets above select the installed
client directly. The [login](shipped2.gz) and [handoff](handoff2.gz)
checks repeated the live scenarios and checked the executable against
the recorded SHA-256 after each run. Both [login](installed/login.sha256)
and [handoff](installed/client.sha256) hashes matched the private copy.
See the installed [login](installed/login.json), [operator](installed/operator.json),
[display](installed/display.json) and [UART](installed/combined.json)
receipts. This is local build consistency under a trusted operator,
without proof of provenance or tamper resistance.
