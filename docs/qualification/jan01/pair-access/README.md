# Separate SSH access for the installed QEMU pair

[Checks](criteria.txt) · [Source](../../../../xtask/tests/management/saved.rs) · [Session setup](../usb-persist/) · [Physical scope](https://github.com/jordanhubbard/agentos/issues/468)

The earlier debug session exposed the same private key paths as the
workload coordinator. The session file could disappear while a copied
key still authorized a new connection. Each boot now generates a separate
Ed25519 operator identity per manager. The session publishes only those
paths and copies of the host pins. Manager keys stay in their own scratch.
The installed media never receive the SSH material.

The harness checks denial before enrollment, successful root access
through a PTY with the expected role and manager boot ID, then denial
on the other manager. The manifest appears only after those checks.
On expiry the harness removes discovery, then uses independent manager
sessions to remove the exact operator grant from each authorized_keys.
It tests fresh login refusal with each still-present private key and
requires the original management connections to reconnect to unchanged
boot IDs. The scratch keys and pins are then discarded.

The recorded removal time starts after leaving the publication loop.
There is a gap between discovery ending and both removals completing.
The interval uses a host monotonic clock with 100 ms polling. Failed
checks fail the boot and trigger VM cleanup. This is not an atomic
cross-host lease. Established shells may continue until VM teardown.
Full administrative access allows changes to the SSH daemon or keys.
Only trusted operators and a trusted host account are in scope.
An abrupt host kill still requires external fencing and credential
inspection. Stale session names, including dangling links, now block
both preflight and launch without automatic cleanup.

## Repeat

Follow the [installation prerequisites](../usb-persist/) and use the
[coordinated timing profile](../usb-recover/) with the same environment
for installation and both boots. These tests use the QEMU-only PC99
and Arm virt admission pair, separate from the Pi diagnostic kit.

    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
    export AOS_PAUSE_TRIAL=coordinated AOS_LATE_TX=1 AOS_PORT_AUDIT=1
    export AOS_QUEUE_AUDIT=1 AOS_LATE_FLAGS=1
    export PAIR_STATE="$(mktemp -d)/state"
    make GUEST_OS=none install-qemu-pair
    make GUEST_OS=none check-qemu-pair
    make GUEST_OS=none debug-qemu-pair PAIR_SECONDS=20
    make GUEST_OS=none check-qemu-pair

During publication use the same PAIR_STATE from another terminal.
Run each command separately and exit before the interval expires.

    PAIR_ROLE=arm-runtime make -s GUEST_OS=none pair-shell
    PAIR_ROLE=pc-runtime make -s GUEST_OS=none pair-shell

Read id -u, /etc/stage and /proc/sys/kernel/random/boot_id and compare
with the per-boot operator.json. Keep session.json and all keys private.

## Validation and failures

The first installation passed. Its [first debug attempt](debug.gz)
reported a terminal control prefix before the root identity and refused
publication. The [incomplete generation](partial.gz) remained ineligible
for ordinary preflight. Keep failed installations offline. The corrected
probe prints a separate identity line and checks the exact trimmed line
against the expected role and boot ID. A fresh pair was installed for
the next tests. The [second install](retry-install.gz) started before
the extra preflight checks were compiled. Both subsequent boots and
preflights used those checks.

The [first shell automation](one-arm-runtime.gz) timed out with status
137 when the host timeout wrapper failed to forward input. Piped plain
SSH runs also closed without command output. Both roles were then
exercised with a controlling terminal using GNU timeout explicitly.
For example, with PAIR_ROLE exported during publication use Bash

    { sleep 0.5
      printf 'id -u\ncat /etc/stage /proc/sys/kernel/random/boot_id\nwc -c /run/*.claim\nexit\n'
      sleep 0.3
    } | /usr/bin/timeout 8 script -qefc 'make -s GUEST_OS=none pair-shell' /dev/null

[Concurrent preflight](active.gz) refused the held lock. After expiry,
[pair-shell](absent.gz) refused the absent manifest. Private scratch
roots with a stale [session file](refuse-file.gz) or [dangling pending
link](refuse-link.gz) failed preflight before reading history. Both
entries survived inspection. The [management suite](unitfinal.gz)
passed 37 with 54 ignored. The [host suite](host.gz) passed 726
library tests with 201 ignored. Only the harness changed. No new
kernel build, OS gate or physical acceptance.

## Two installed boots

| Boot | Published seconds | Both grants removed (ms) | All checks done (ms) | Shell transcripts |
|---|---:|---:|---:|---|
| [First](boot-1/operator.json) | 20 | 481 | 1171 | [Arm](real-arm-runtime.gz) / [PC](real-pc-runtime.gz) |
| [Second](boot-2/operator.json) | 14 | 467 | 1216 | [Arm](two-arm-runtime.gz) / [PC](two-pc-runtime.gz) |

All four shells returned UID 0, the correct stage and the corresponding
manager boot ID. Both IDs changed on reboot. The Arm progress claim was
266 bytes and the PC claim 48 bytes on each boot. The [second result](boot-2/result.json)
and independent journal listing showed eight records. The timings are
cumulative from the end of publication and come from two observations.

To challenge credential rotation, during the first interval only, save
private copies of the two disposable operator identities from session.json
in a mode 0700 temporary directory. Repeat debug-qemu-pair with
PAIR_SECONDS=14 on the same state. For each role set old to its first
key copy and pin and port to the second session's known_hosts and port.
Index 0 is Arm and 1 is PC. Run during publication before using pair-shell.

    /usr/bin/timeout 6 ssh -T -F /dev/null -o BatchMode=yes \
      -o IdentitiesOnly=yes -o IdentityAgent=none -o GlobalKnownHostsFile=/dev/null \
      -o StrictHostKeyChecking=yes -o "UserKnownHostsFile=$pin" \
      -i "$old" -p "$port" root@127.0.0.1 id

Both [Arm](old-arm-runtime.gz) and [PC](old-pc-runtime.gz) returned
255 with explicit public-key denial. Discard the two private copies
immediately after testing. No key or session manifest is archived.

    make GUEST_OS=none check-qemu-pair
    MGMT_JOURNAL="$PAIR_STATE/journal" make -s GUEST_OS=none management-journal-list | jq length
    cargo test --locked --offline -p xtask --test management
    make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

For typed pair-status checks and optional inspection before PC power-on
during installation or a subsequent boot see [the operator client](../../jan02/pair-ssh/).
