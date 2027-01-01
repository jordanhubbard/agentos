# USB console pressure and private image requalification

[Acceptance](criteria.txt) · [Setup and safety](../usb-monitor/) ·
[Test code](../../../../xtask/tests/management/usb_boot.rs) ·
[Issue 468](https://github.com/jordanhubbard/agentos/issues/468)

Use the exported-image test to exercise a previously enrolled USB
installer with its original operator and host identities. It stages
regular files under a private temporary directory, checks the image and
host public key against independent SHA-256 pins before booting, and
attaches the staged image read-only to QEMU. No writable disk is needed.
The operator private key stays on the host. Protect the source, host,
environment, scratch and output. A digest from an untrusted download
cannot establish provenance. Use only your own trusted lab export.

## Run

Use the [compact manager and Arm virt prerequisites](../usb-gateway/).
Set INSTALLER_OUT to the absolute private directory produced by the
[USB monitor procedure](../usb-monitor/). Set INSTALLER_SHA256 and
INSTALLER_HOST_SHA256 from an independently retained test receipt, for
installer.raw and host.pub respectively. Both values are lowercase hex.
The [prior export](../usb-monitor/full/logs.tar.gz) records the pair in
SHA256SUMS. Every fresh enrollment has different pins.

    umask 077
    lab=$(mktemp -d)
    export INSTALLER_OUT INSTALLER_SHA256 INSTALLER_HOST_SHA256
    MGMT_RESULT="$lab/check" make GUEST_OS=none test-installer-debug-export
    jq -e '.passed and .scratch_removed and .writable_disks == 0' "$lab/check/result.json"

The two negative tests each substituted the other digest for the one
being checked. Both [image](bad-image/result.json) and [host key](bad-host/result.json)
checks rejected the substitution before QEMU launched. Both Make exits
were 2 as expected. For a fresh enrollment and two disposable disk writes,
use test-installer-debug instead with the [capacity inputs](../usb-capacity/).

## What crosses the boundary

After the third independent Arm virt boot exits, a host writer connects
to the same QEMU FTDI backend. The already running detached reader
continues through Linux xHCI, usbserial and ftdi_sio. All archived byte
comparisons use the production agentos-console over pinned SSH. This
exercises opaque data including NUL, escape and carriage return. Each
1,024 byte block starts with a little-endian 32-bit block index. Remaining
bytes are the low eight bits of the within-block offset XOR block index.
The writer is a test source. No guest workload rate is implied.

1. Pause the reader with SIGSTOP. Queue 512 bytes and require the live
   socket alone to fail snapshot authorization with no payload. Resume
   the same process and check those bytes. The first timing row begins
   after resume and excludes the original write and pause.
2. Check each byte up to, at and just past the first segment boundary.
   Continue to absolute byte count 3,145,901. The 3,029 original boot
   bytes leave 3,142,872 pressure bytes. All five incremental frames
   must match the generator without skips. A second reader with only
   the boot cursor must skip 2,094,123 bytes and recover 1,048,749.
3. Send a further 6 MiB continuously. A two-sample watcher at a two-second
   interval must see a nonempty intermediate snapshot. Validate every
   returned byte and skipped range through the final suffix. The sum of
   delivered and skipped bytes must cover the burst. No claim is made
   about the contents of overwritten bytes. Audit the live digest offline
   and reject a changed payload. The final test checks a pristine copy
   before the mutation and again after restoring it.

The first [stepped run](fast/result.json) preceded the burst check.
[First burst](burst1/result.json) preceded the extra copy controls.
[Second burst](burst2/result.json) included them. During the first burst
trial one earlier stepped write took 17.182068 seconds, against a
30-second socket timeout. No cause was established. Timings in
pressure.jsonl use host elapsed microseconds. sent_us covers socket
submission and observed_us extends through SSH polling of the expected
offset and active file size. They overlap. QEMU socket backpressure does
not reproduce a physical UART clock or an unthrottled physical sender.
The pressure run cannot qualify electrical behavior, pre-reader drops,
hardware isolation, target availability or a maximum console rate.

## Results

[Previous 128 MiB export](export/result.json) passed with both original
pins unchanged. [Fresh build](final/result.json) repeated the full test
including writes to 136,315,392 and 251,659,776 byte disposable disks.
The previously qualified 8/16 GB targets were not rewritten. These are
Linux management tests in QEMU. No agentOS runtime or image code changed.

| Trial | Watch bytes | First gap | Suffix bytes | Second gap | Total | Observation µs |
|---|---:|---:|---:|---:|---:|---:|
| [Burst 1](burst1/audit.json) | 2,088,301 | 1,048,403 | 1,048,749 | 2,106,003 | 6,291,456 | 4,315,023 |
| [Burst 2](burst2/audit.json) | 1,127,021 | 2,096,979 | 1,048,749 | 2,018,707 | 6,291,456 | 4,494,955 |
| [Private export](export/audit.json) | 2,086,317 | 1,048,403 | 1,048,749 | 2,107,987 | 6,291,456 | 4,432,760 |
| [Fresh build](final/audit.json) | 2,071,437 | 1,048,403 | 1,048,749 | 2,122,867 | 6,291,456 | 4,415,233 |

The [host suite](finalhost.gz) passed 718 focused xtask tests with
195 ignored. The [management test binary](finalunit.gz) passed 18 with
24 ignored by default. Both applicable ignored tests ran separately.
For an offline consistency check from the repository root, use a trusted
checkout and preserve private modes. A pin recovered from the same bundle
checks consistency only. Retain the live digest separately for authenticity.

    root=$(mktemp -d)
    tar -xzf docs/qualification/dec31/usb-pressure/export/logs.tar.gz -C "$root"
    export MGMT_PREVIOUS="$root/pressure/004" MGMT_ARCHIVE="$root/watch" MGMT_SAMPLES=2
    export MGMT_ARCHIVE_SHA256=$(tail -1 "$root/pressure.jsonl" | jq -r .watch.archive_sha256)
    cargo run --locked --offline -p xtask --bin agentos-console -- --audit
