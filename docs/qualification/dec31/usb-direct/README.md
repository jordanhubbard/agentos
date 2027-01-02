# Direct Ethernet recovery on the enrolled installer

[Issue 468](https://github.com/jordanhubbard/agentos/issues/468) · [Criteria](criteria.txt) · [Input receipt](../usb-fresh/full/) · [Test code](../../../../xtask/tests/management/usb_boot.rs)

This tests the existing private x86-64 UEFI USB image in two roles.
The first boot gives the installer no writable disks. After recovery,
the operator exercises the [USB console gateway](../usb-pressure/),
including a real Arm virt target in QEMU. A separate boot gives the
same image two disposable USB disks for PC99 and Pi 5B. The operator
uses the SSH installer after link recovery. The Pi image is data here.

```text
private Linux network namespace
  OpenSSH → 10.0.2.1/24 aoslab TAP → QEMU e1000 → 10.0.2.15:22 Dropbear
                                                ├─ read-only UEFI USB
                                                ├─ debug case → USB serial → Arm virt
                                                └─ writer case → two file-backed USB disks
```

No bridge, forwarding, socket proxy, DHCP or shared interface participates.
The new Make targets rely on a trusted caller creating a fresh network
namespace. The harness checks the parent namespace identifier supplied
by that caller, two interfaces, TAP properties and address before boot.
These checks catch setup mistakes. They cannot protect against a
malicious operator controlling the namespace. The operator key grants
a full administrative shell. Keep the image, credentials, temporary
directory and any captured logs private.

The link test checks SSH_CONNECTION on the guest, uid 0, boot ID, carrier
and carrier_down_count. It disables the emulated NIC from the QEMU
monitor, requires a new SSH connection to fail with a network error,
restores the NIC and requires a fresh pinned connection to the original
boot with exactly one new carrier loss. This tests reconnect. It
does not measure TCP session survival or interrupt a write in progress.

## Reproduce

Use a trusted [full private enrollment](../usb-fresh/) and the
[compact Arm lab](../usb-gateway/). Set INSTALLER_OUT to the private
directory. Set INSTALLER_SHA256 and INSTALLER_HOST_SHA256 from the
independently retained image and host.pub pins. Set PC99_SHA256 and
PI5B_SHA256 to the expected whole disk digests from that enrollment's
trusted result. The sizes here are exactly 8000000000 and 16000000000.
Set MGMT_DEPS, MGMT_ARM and USB_MODULE for the lab. Provide private
scratch space for both disks, KVM, OVMF, iproute2, util-linux, tun and
sudo permission for isolated setup. Only namespace setup runs as root.
QEMU, Cargo and all repository programs run as the ordinary user.
Use Bash with the following commands from the repository root.

```bash
umask 077
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true MGMT_PROFILE=compact
work=$(mktemp -d)
direct_lab(){ sudo -n /usr/bin/unshare --net /bin/sh -ec '
uid=$1; gid=$2; shift 2
/usr/sbin/ip link set lo up
/usr/sbin/ip tuntap add dev aoslab mode tap user "$uid"
/usr/sbin/ip addr add 10.0.2.1/24 dev aoslab
/usr/sbin/ip link set aoslab up
exec /usr/bin/setpriv --reuid "$uid" --regid "$gid" --init-groups --no-new-privs /usr/bin/env -i "$@"
' sh "$(id -u)" "$(id -g)" AOS_PARENT_NET="$(readlink /proc/self/ns/net)" HOME="$HOME" USER="$USER" PATH="$PATH" TMPDIR=/var/tmp CARGO_NET_OFFLINE=true MGMT_RESULT="$MGMT_RESULT" MGMT_DEPS="$MGMT_DEPS" MGMT_PROFILE=compact USB_MODULE="$USB_MODULE" MGMT_ARM="$MGMT_ARM" INSTALLER_OUT="$INSTALLER_OUT" INSTALLER_SHA256="$INSTALLER_SHA256" INSTALLER_HOST_SHA256="$INSTALLER_HOST_SHA256" "$@"; };
MGMT_RESULT="$work/debug" direct_lab make GUEST_OS=none test-installer-debug-tap
MGMT_RESULT="$work/write" direct_lab PC99_SHA256="$PC99_SHA256" PI5B_SHA256="$PI5B_SHA256" make GUEST_OS=none test-installer-enrolled-write
MGMT_RESULT="$work/forward" make GUEST_OS=none test-installer-debug-export
cargo test --locked --offline -p xtask --test management
make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
```

The ordinary forwarded writer regression uses the [compact capacity
setup](../usb-capacity/) and test-installer-usb. The host only creates
new regular files in a temporary directory. Neither test accepts a
physical destination path. Every direct invocation gets its own TAP,
which disappears with its namespace.

## Evidence

* [Debug link](final/link.json) and [write link](write/link.json) record
  endpoints, uid, boot UUID, carrier and carrier loss count in that order.
  Each timeout occurred while disconnected. Each reconnect used the same
  pin and boot ID. The two boots have different UUIDs. Port 22 was
  reached directly without the forwarding used in the [pair lab](../placement-address/).
* [Direct debug](final/result.json) captured 3029 bytes in foreground
  and checked three subsequent captures against the Arm UART. Two
  collector sessions covered [2 + 1 boots](final/sessions.json).
  The [pressure test](final/pressure.jsonl) reports an altered archive
  rejection, nine rotations and 8388608 bytes discarded by the last
  sample. The reader reported its gap. Console session IDs differ from
  the Linux boot ID. USB serial removal ended the foreground reader.
* The [initial namespace check](link/result.json) failed because the
  unprivileged caller could not read /proc/1/ns/net. The launcher now
  samples /proc/self/ns/net before unshare. [Second attempt](wire/result.json)
  reconnected but lacked manager inputs in the empty environment.
  [Debug retry](debug/result.json) passed with those inputs. The final
  debug run separately covers the shared staging helper.
* Running in the [parent namespace](refused/result.json) with the
  correct parent ID was refused before QEMU. The [wrong image](badimage/result.json)
  and [wrong host](badhost/result.json) tests each substituted 64 zeroes
  for one pin on the direct writer command. Both failed before QEMU.
  These three expected refusals and both earlier failures retain Make
  status 2. All command logs are gzip files alongside their exit codes.

These results concern Linux management media and a virtual e1000. They
do not establish HP Realtek operation, firmware or physical console
access, Pi boot, DMA containment or post-install resident SSH. No
physical device, shared network, target OS or firmware was changed.

## Full disk results and regressions

The [enrolled writer](write/result.json) reported the menu after 5081 ms
and finished in 116.86 seconds including both targets and host checks.
The [image and host key pins](write/SHA256SUMS) match the prior export.
The queued WRITE and ordinary cancellation both stopped before writing.
The host compared the complete PC disk with zero before proceeding.
After separate fresh confirmations each in-guest verifier passed. After
poweroff the host hashed both files against [independent disk pins](../usb-fresh/full/result.json).
The test recovered the link before target selection.

|Target|Logical bytes|Whole disk SHA-256|
|---|---:|---|
|PC99|8000000000|84431fc58049ba09fc6c677cbfe61d913d129620a6404eaae9ad91b3e309623c|
|Pi 5B|16000000000|492a97559791ea31be34d00caaf527cb798153193de69c83c4028788858b9516|

The [forwarded debug](forward/result.json) and [compact writer](build/result.json)
passed. Management tests passed 21 with 28 ignored. The xtask library
in test-host passed 718 with 195 ignored. No seL4 OS changes or new
kernel claims are involved.

The separate [placement regression](pair/result.json) **failed** after
both [addressed reads](pair/addresses.json). Following intentional
target suspension the [guard](pair/arm-runtime-restart/control-loss.json)
refused a second request. The [late read](pair/arm-runtime-restart/late-read.json)
received 0 of 39 bytes with remote exit 143. This test uses the
[admission pair](../placement-address/), separate from the enrolled USB.
Reproduce with its private namespace command and insert taskset -c
8,10,12,14 before make. Keep the original failure. The uninstrumented
run cannot locate the missing reply.

The [instrumented repeat](recheck/result.json) with AOS_QUEUE_AUDIT=1,
AOS_PORT_AUDIT=1 and AOS_LATE_TX=1 inserted before taskset also failed.
The target socket contained [exactly STATUS 14](recheck/arm-runtime-restart/queue-alarm.json)
while stopped and [no queued bytes](recheck/arm-runtime-restart/queue-after.json)
at the final observation. QEMU logged all 585 expected bytes of the first
15 replies and zero bytes of the next reply. The manager counted eight
more bytes sent, no more received and none discarded. The guard stayed
armed. This narrows this sample to the gap between dequeue and a logged
reply. It does not establish delivery to the guest, an execution failure
or a cause. The queue replay now requires this specific failure as well
as the earlier [separate capture](../arm-control-queue/). Replay success
only checks consistency of the archived observations.

An attempt to add AOS_LATE_UART to those three flags [stopped at the
existing mode check](uart/result.json). PL011 event logging and the
chardev transmit log are mutually exclusive. For the separate PL011
run replace AOS_LATE_TX with AOS_LATE_UART and keep the queue and port
audits enabled. Replay the resulting MGMT_RESULT with
`make GUEST_OS=none test-usb-placement-uart-replay`.

The [separate PL011 run](pl011/result.json) passed in 58.86 seconds.
[Replay](replay.gz) checked 8 pushes, 8 reads and 39 reply bytes for
STATUS 14. To replay the archive, copy pl011 to a private temporary
directory and decompress arm-runtime-restart/target.qemu.gz there.
The event format lacks a UART identifier. The additional instrumentation
can alter timing. This successful sample cannot show where either
failed request stopped. Both placement failures remain open.
The first archive copy lacked late.received. After including that separate receipt, the fresh archived replay passed (archive2.gz).
