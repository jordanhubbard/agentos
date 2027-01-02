# SSH setup with local HP startup

[Criteria](criteria.txt) · [Source baseline](base) · [Hardware gate](https://github.com/jordanhubbard/agentos/issues/468)

Choose **7** for a dedicated Linux SSH management environment that can
prepare the HP diagnostic and ordinary Pi 5B diagnostic. Keep this station
running on a separate machine while observing the PC. Only the management
environment offers the full administrative shell. Protect it as root on
every attached writable disk. An administrator can bypass the installer
checks. The targets contain no SSH server. Pi UART control is disabled.

The PC operator must press **F10 then F6 within 12 seconds** of the
firmware prompt on every boot. This checks local intent. A console
controller or replacement firmware can bypass it. The SSH client can
receive display captures from the separate bridge. It cannot supply
keystrokes through this interface. The lab host controls QMP, the display
bridge and both VMs. It can synthesize every observation.

## Build a private rehearsal

Use the [option 6 inputs](../keyboard-consent/) with the wrapper as
PC_REBUILT and ordinary PI_REBUILT, plus the [SSH dependencies](../../jan01/ssh-menu/)
including MGMT_ARM. Keep mtools on PATH. All paths must be trusted
private locations. The [answers](answers) are for small, synthetic
capacities only. For interactive use omit redirection. Use **i7** for
a reviewed [inventory](../usb-plan/OPERATOR.md). Verify roles and sizes
before entering `BUILD SSH LOCAL KEYS`.

    set -eu
    umask 077
    unset PAIR_INPUT MGMT_PUB INSTALLER_PRIVATE_EXPORT MEDIA_INVENTORY
    export TMPDIR=/var/tmp MGMT_PROFILE=compact CARGO_NET_OFFLINE=true
    export MGMT_ARM MGMT_DEPS USB_MODULE PC_REBUILT PI_REBUILT
    work=$(mktemp -d)
    export SSH_MENU_OUT="$work/setup"
    make GUEST_OS=none install-media <docs/qualification/jan02/ssh-local-keys/answers
    result="$SSH_MENU_OUT/result.json"
    jq -e '.passed and .pc_local_keys and (.pi_uart_control == false) and (.installed_ssh == false)' "$result"

Review the receipt, then save its digest and the separate host public
file pin through a trusted channel. Follow the [SSH operator instructions](../../jan01/ssh-access/OPERATOR.md).
The setup disk contains a private host credential. Keep current/operator
and all enrollment material separate from the disk. Keep both the
original and any recovered setup copies confidential. Do not run two
copies with the same identity. Revoke and rebuild after loss.

For [private transfer](../ssh-transfer/) select SSH_MENU_PROFILE=local-keys.
Verify with the [standalone receiver](../ssh-receive/). With the same
environment as the [monitored test](../ssh-menu-verify/OPERATOR.md),
use your own sizes, pins, enrollment and Pi reader. Set SSH_SETUP_RAW
to the recovered file and run `make GUEST_OS=none test-ssh-local-keys-targets`
with a fresh MGMT_RESULT. These procedures operate on files and QEMU.
Physical disks, display adapters, HP firmware behavior, Pi execution,
proprietary guest support and installed cluster membership remain untested.

## Measured behavior on madmax

[Menu receipt](menu.json) · [Provisioning](provision.json) · [Rotation](rotation.json) · [Separate debug session](debug.json) · [Private file pins](retained.sha256) · [Exit codes](exits)

The initial [unmodified menu](before.log.gz) rejected option 7.
The first [build](a.log.gz) stopped before enrollment because
[mmd was missing](missing.gz). Adding the staged GNU mtools 4.0.49
directory to PATH allowed the [second build](b.log.gz) to pass.
The live runs used taskset -c 8,10,12,14 with /usr/bin/timeout -k 20
2400 around Make. The [old confirmation](cancel.log.gz) canceled
before creating files and the [automatic PC input](swap.log.gz)
was refused before enrollment.

The original setup and [decoded transfer](receive.log.gz) matched by cmp.
Only [local-keys](local-keys.log.gz) exported it. Both [diagnostic](diagnostic.log.gz)
and [uart-control](uart-control.log.gz) failed before publishing.
The test capacities were 136315392 PC, 251659776 Pi and 201327104 setup
bytes. These are regular files, with the two written targets held open
through verification. The separate root station and target have no COM1.
The display test uses QEMU USB storage, keyboard and simulated FTDI.
The host sends the keys through QMP after retrieving the first packet
over a pinned SSH session. The extra independent marker sample precedes
the last two transfers. All three packet digests must differ.

| Setup | Prompt sample through SSH verification | Display packets in bytes | Disk checks | Replay |
|---|---:|---|---|---|
| [Original](clean/display.json) | 591 ms | [30371, 40027, 40027](clean/frames.json) | [passed](clean/targets.json) | [passed](saved-clean.log.gz) |
| [Recovered](recheck/display.json) | 753 ms | [30371, 40027, 40027](recheck/frames.json) | [passed](recheck/targets.json) | [passed](saved-recheck.log.gz) |

These elapsed times include packet construction and validation. They
do not measure physical capture latency or a human response. Both
[original](clean/observer.json) and [recovered](recheck/observer.json)
runs verified station root access across disk release and denied a new
login after revocation. The [Arm session](recheck/combined.json) used
a separate virt guest. After shutdown each run rechecked both disks,
the incorrect and correct key sequences, and the Pi payload as data.
The installed target receipts matched byte for byte.

### Replay the retained evidence

Use a trusted checkout with the [toolchain](../keyboard-consent/versions).
These records can check consistency. They cannot establish live timing,
the honesty of the host or physical operation.

    set -eu
    umask 077
    e=docs/qualification/jan02/ssh-local-keys
    export AOS_EXPECT_PROMPT=1 PC99_BYTES=136315392 PI5B_BYTES=251659776
    export PC99_SHA256=$(jq -er .pc99_sha256 "$e/menu.json")
    export PI5B_SHA256=$(jq -er .pi5b_sha256 "$e/menu.json")
    export INSTALLER_HOST_SHA256=$(jq -er .host_pub_sha256 "$e/menu.json")
    export SSH_SETUP_SHA256=$(jq -er .sha256 "$e/menu.json")
    for name in clean recheck; do
        export MGMT_RESULT=$(mktemp -d)
        cp "$e/$name/"*.json "$e/$name/SHA256SUMS" "$MGMT_RESULT/"
        for file in "$e/$name/"*.gz; do
            gzip -dc "$file" >"$MGMT_RESULT/$(basename "$file" .gz)"
        done
        make GUEST_OS=none check-installer-monitored
    done

Fresh copies refused [an altered prompt byte](mutated.log.gz),
[truncation](truncated.log.gz), [a substituted frame](swapped.log.gz),
[duplicate pin](duplicate.log.gz), [10-second boundary](late.log.gz)
and [an ordinary startup expectation](ordinary.log.gz). The older
two-frame recording [passed](stock.log.gz) and [failed](stock-wrong.log.gz)
when incorrectly offered as a keyed recording.

The [automatic SSH regression](normal.log.gz) used make GUEST_OS=none
test-ssh-menu with PAIR_INPUT and no rebuild overrides. The [host run](host.log.gz)
used make GUEST_OS=none -j4 test-host and private BUILD_TMP_DIR.
[Cargo tests](suite.log.gz) with --locked --offline -p xtask --lib
--bin agentos-menu-kit --test management passed 768 library, 2 export
and 88 management cases. The library ignored 219 and management ignored
115. Live scenarios ran separately. Changes here affect host preparation
and rehearsal. The earlier kernel gate was not rerun for this work.

The older [standalone display check](../pc-consent/OBSERVER.md)
first [failed](standalone.json) because I omitted GNU_EFI_SOURCE.
With that pinned archive restored, make GUEST_OS=none
test-pc-consent-display [passed](standalone2.log.gz) with the original
[two-frame contract](standalone2.json).
