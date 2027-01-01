# A COM-free PC display and an Arm UART on one management station

[Predeclared checks](criteria.txt) · [Test and reader](../../../../xtask/tests/management/stay.rs) · [Issue 468](https://github.com/jordanhubbard/agentos/issues/468)

The [two UART rehearsal](../usb-two-tty/) required serial consoles on
both targets. The [first-screen rehearsal](../usb-first/) used a PC
without a serial port. This test combines the latter PC and an Arm
console on one private Linux manager. The operator has administrative
SSH access to that manager throughout both target boots. A TAP link
failure and recovery take place earlier during setup.

    Q35 PC survivor (TCG, no NIC or COM)
        VGA -> trusted host QMP -> display packets -> USB serial 0
                                                       |
                                           Linux manager (KVM) -> pinned SSH
                                                       |
    Arm virt (TCG, Cortex-A57) -> PL011 log -> USB serial 1

The host holds QMP and both USB socket endpoints. It records the Arm
stream independently at the QEMU chardev. The manager sees two receive-only
FTDI paths. The display collector uses the legacy slot zero interface
with serial AOS-DISPLAY. The second adapter is hotplugged afterwards.
The host checks that requesting the display serial on slot one fails
before starting the Arm collector there with serial AOS-LAB. Both
directions of cursor substitution must fail with empty output.

The Arm machine must reach admission and management readiness before
the PC launches and remain alive until both PC frames have been
recovered. Its UART is idle while it awaits management. This checks
overlapping machine and collector lifetimes. It does not load both
serial links to saturation. The display is then disconnected and its
collector must refuse capture. The harness reaps the Arm VM, removes
the previous host UART file and boots the same read-only media in
a fresh VM. The original Arm collector must deliver just the second
boot at the expected offset. No manager restart or new session may
bridge that gap. This is a fresh boot, without a state transfer.

## Reproduction

Follow the [private setup](../usb-stay/) and [Arm inputs](../../dec31/usb-gateway/).
Use a separate trusted Linux host, short private paths, isolated direct_lab
network namespace, disposable keys and a fresh result directory. MGMT_ARM
must contain the [two pinned files](../../../../boards/qemu-aarch64/admission.sha256).
The same SSH setup and disk pins as the PC-only rehearsal apply.

    MGMT_RESULT="$work/combined" direct_lab PC99_SHA256="$PC99_SHA256" \
        PI5B_SHA256="$PI5B_SHA256" SSH_SETUP_RAW="$SSH_SETUP_RAW" \
        SSH_SETUP_SHA256="$SSH_SETUP_SHA256" SETUP_BYTES="$SETUP_BYTES" \
        make GUEST_OS=none test-installer-combined

The hardware assumptions for Pi 5 and the HP remain untested. The
Pi diagnostic disk is a separate installer output. Only the Arm virt
image can be executed in this test. This lab does not prove physical
USB identity, crash recovery, independent fencing or a resident cluster.
A privileged host or manager can fabricate evidence. Preserve independent
copies of trusted expected hashes.

## Observations

The [live test](live.gz) on these [versions](versions) reached the
menu in 5.252 seconds and finished in 158.964 seconds. Both [target
digests](live/result.json) passed full readback. The PC displayed
[64 bars](live/display.json) at 6.205 seconds including polling. The
two 53,420-byte captures matched the full initial raster, with different
packet digests and zero skipped bytes. The [manager](live/observer.json)
retained its boot ID and rejected a new login after operator key removal.

Both [Arm captures](live/combined.json) matched the corresponding host
log exactly, 3,029 bytes each, with distinct log hashes. The monitor
and admission messages precede management readiness. Arm offsets are
0 then 3029 after the empty opening frame. Display removal denied
further display capture while the second Arm boot remained readable.

The offline Arm reader was added while the live test was running.
The [separate replay](replay.gz) executed both archive tests against
the retained subset. Run from the checkout without private keys.

    MGMT_RESULT="$PWD/docs/qualification/jan01/usb-combined/live" make GUEST_OS=none check-installer-combined
    cargo test --offline --locked -p xtask --test management
    make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

The [management suite](unit2.gz) passed 32 tests with 49 ignored.
The [host run](host.gz) passed including 718 xtask library tests with
195 ignored. The [PC-only replay](prior.gz) passed on usb-first/live.
No native OS changes.

Each of these changes to a separate scratch copy returned Make exit 2.

| Change | Failure |
|---|---|
| Copy a1 over a2 and arm-1.uart over arm-2.uart | [Repeated offset](stale.gz) |
| Append X to arm-2.uart | [Different serial bytes](corrupt.gz) |
| Replace the Arm session with the display session in combined.json | [Invalid session](crossed.gz) |

The archive verifies byte correspondence and receipt consistency.
The ordered launch, live disconnect and authorization errors are
assertions in the live harness. Offline replay cannot recreate them.
