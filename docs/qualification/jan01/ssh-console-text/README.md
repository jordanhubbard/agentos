# Console text during the monitored USB install

[Usage](OPERATOR.md) · [Criteria](criteria.txt) · [Starting revision](base) · [Versions](versions) · [Installed client digest](client.sha256)

The [SDK display checks](../sdk-display/) found literal terminal codes
surviving plain rendering. The management client now offers a text
projection of one validated collector frame without a renderer dependency.
It regenerates the header, prefixes rows with byte offsets and escapes
device content before writing to stdout. It reuses the same SSH pinning,
selector grammar, cursor checks and two-segment input limit as capture.
SSH diagnostics, the administrator shell and the installer PTY remain
trusted channels. This does not prevent deceptive text or redact secrets.

## Results

* [Loopback QEMU handoff](result.json) passed in 28.623 s with two
  disposable disks. The PC display and Arm virt UART used distinct
  collectors on the Linux manager. [Both reads](operator.json) used
  the installed executable. The independent integration decoder
  reconstructed [first](a1.txt.gz) and [second](a2.txt.gz) views at
  offsets 0 and 3029. The corresponding [first UART](arm-1.uart.gz)
  and [second UART](arm-2.uart.gz) each matched all 3029 bytes.
  [Collector mismatch and disconnected display](combined.json)
  failed closed for raw and text. No actual Pi boot or device access.
* [Login](login.json) verified PTY root, menu cancellation, wrong
  host and operator refusal and revocation with no writable drive.
* [First build](unit.gz) failed on a missing test trait import.
  [Corrected](corrected.gz) passed 9 console, 2 SSH and 39 management
  tests with 64 ignored, including a 1 MiB loss-reporting input with
  all byte values. [Host](host.gz) passed with 744 xtask tests and
  210 ignored. No target OS code changed.

Follow the [pinned manager setup](../ssh-access/#reproduction).
Use private temporary storage and only disposable virtual disks.

    work=$(mktemp -d)
    cargo test --locked --offline -p xtask --bin agentos-ssh --bin agentos-console --test management
    MGMT_RESULT="$work/handoff" make GUEST_OS=none test-management-client-handoff
    MGMT_RESULT="$work/login" make GUEST_OS=none test-management-client
    make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
