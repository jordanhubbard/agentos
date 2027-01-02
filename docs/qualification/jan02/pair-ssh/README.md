# Inspect both runtime managers after a saved-pair installation

Use [the private pair setup](../../jan01/pair-access/) and keep its
PAIR_STATE. In the operator terminal, during a published debug window:

```sh
for role in arm-runtime pc-runtime; do
  PAIR_ROLE="$role" make -s GUEST_OS=none pair-status
done
PAIR_ROLE=arm-runtime make -s GUEST_OS=none pair-shell
PAIR_ROLE=pc-runtime make -s GUEST_OS=none pair-shell
```

Each status checks UID 0, the manager role and its current boot ID over
the pinned SSH connection. Expect a single JSON object and exit zero.
The status process has a 15 second watchdog after compilation. The shell
checks the same fields on the connection that opens the interactive PTY.
Keep the session file and all operator keys private.

The [placement inventory](../../../../xtask/src/bin/place/inventory.rs)
is now shared with the [operator](../../../../xtask/src/bin/console_io/pair.rs).
The latter restricts it to the two local runtime managers, distinct boot
IDs and ports, and the role-specific operator paths issued by the saved
pair. The operator reuses the installer client's private-file check,
host pin handling and SSH options. Placement still accepts its existing
private IPv4 pools. The saved manifest format is unchanged.

Trust the host account, build tools, session publisher, ancestor directories
and key paths through the OpenSSH reopen. A successful status describes
one manager at that instant. It grants no assurance about the target OS
or later liveness. The shell grants full administrative access on the
manager. Removing a key blocks new logins and leaves existing sessions
until they exit or the VM shuts down. There is no physical Pi, HP,
network service deployment or guest isolation test here.

## Failure checks

The former pair-shell blocked in jq on a private FIFO. With a warm build
the [old command](before.gz) hit the 3 second watchdog (124). The [new
one](after.gz) exited 2 with a private regular file error. The Rust tests
also exercise duplicate, incomplete, reordered and nonlocal endpoints.

```sh
bad=$(mktemp -d)
mkfifo "$bad/session.json"
PAIR_STATE="$bad" PAIR_ROLE=pc-runtime /usr/bin/timeout -k 2 3 make GUEST_OS=none pair-shell
```

## Repeating the live check

Use a fresh installation per the [saved pair instructions](../../jan01/usb-persist/).
Keep MGMT_DEPS, MGMT_PROFILE=compact, USB_MODULE, PC99_ADMIT_DISK, MGMT_ARM
and the [pinned inputs](versions). Use private storage on the TMPDIR
filesystem. Do not replace disk files with copies. The [copied state](check.gz)
failed preflight with "installed disk replaced" as intended. All tests
use QEMU PC99 and Arm virt admission images.

```sh
umask 077
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
export AOS_PAUSE_TRIAL=coordinated AOS_LATE_TX=1 AOS_PORT_AUDIT=1
export AOS_QUEUE_AUDIT=1 AOS_LATE_FLAGS=1
export PAIR_STATE="$(mktemp -d)/state"
taskset -c 0,2,4,6,8,10,12,14 make GUEST_OS=none install-qemu-pair
taskset -c 0,2,4,6,8,10,12,14 make GUEST_OS=none debug-qemu-pair PAIR_SECONDS=65
make GUEST_OS=none check-qemu-pair
```

Use the same PAIR_STATE from another terminal. During the operator window,
run the status and shell commands above. In each shell run id -u, then
cat /etc/stage /proc/sys/kernel/random/boot_id and wc -c /run/*.claim.
Exit and compare the results to boot-1/operator.json after teardown.
For the negative check make a private directory, set the Arm boot ID
to all zeros in a copy of session.json there and point only the status
command at the copy. Expect failure. Discard the copy after testing.

## Earlier failures

* The first extraction omitted the journal's import of valid_boot.
  [Build error](client.gz) corrected by sharing that function.
* The [first installation](install.gz) and [preflight](preflight.gz)
  passed. The [first boot](debug.gz) on CPUs 0–11 measured
  [57 to 2617](failed-1.json) against the unchanged 4096 increment
  requirement. The harness fenced the pair and [refused](refuse.gz)
  ordinary preflight.
* [Cold recovery](recovery.gz) on 8,10,12,14 also stopped short
  [39 to 2900](failed-2.json). [Recovery on 16–23](next.gz) then
  left a PC submission unconfirmed and the generation [incomplete](incomplete.json).
  No operator session was available in any of these attempts. This
  installation remains offline. No cause or CPU recommendation follows.

## Inspect before submitting work

A [new installation](reinstall.gz) again passed. Its [first](fresh.gz)
and [recovery](reboot.gz) attempts measured 92 to 2512 and 421 to 3664.
Both failed and fenced before publishing the ordinary operator window.
The second attempt used unrestricted host affinity. The two short
receipts are [here](fresh-1.json) and [here](fresh-2.json).

To inspect a saved pair before the first workload submission, set
PAIR_DEBUG_PHASE=before with an explicit debug interval. This changes
boot timing and grants root before the jobs. Use only on a trusted
diagnostic pair. The default debug command still opens after placement.
On a healthy saved installation use

```sh
PAIR_DEBUG_PHASE=before make GUEST_OS=none debug-qemu-pair PAIR_SECONDS=50
```

For this run, the new installation instead had a verified [terminal
short-progress fence](../../jan01/saved-short-fence/). Its third boot
used the explicit recovery command with the new client and phase:

```sh
PAIR_DEBUG_SECONDS=50 PAIR_DEBUG_PHASE=before taskset -c 0,2,4,6,8,10,12,14 make GUEST_OS=none recover-qemu-pair
```

During the window the [Arm status](arm-runtime.json) and [Arm PTY](arm-runtime.gz)
agreed on the role and boot ID. The [PC status](pc-runtime.json) and
[PC PTY](pc-runtime.gz) did too. Both returned root UID 0. We listed
/run rather than counting claims since jobs had not yet been submitted.
The [stale boot](stale.log.gz) failed the remote identity check.
[Concurrent preflight](active.gz) refused the held lock.

The [initial early-window trial](early.gz) exposed a timing error. Both
[grants were removed](expired-operator.json) in 384 ms and new logins
failed, but the [PC console](expired-pc.gz) recorded "PC99 admission
expired" before submission. The [result](early.json) remains incomplete.
Both the [absent manifest](expired.gz) and [retired credentials](retired.gz)
blocked fresh status. That pair remains offline. No unconfirmed request
was resubmitted.

### Corrected order

The final implementation waits for both management VMs and the Arm
target, then runs the optional window **before powering on the PC
target**. This lets the operator inspect the waiting PC manager while
the PC admission clock has not started. The PC target console will be
empty during this window. The harness monitors the PC manager and Arm
target, revokes both grants, checks both manager boot IDs and starts
the PC with the original challenge deadline. A shell can change the
manager, so use this mode only for debugging, never as evidence of
unassisted workload latency.

For a fresh PAIR_STATE and the same installation command above, use

```sh
PAIR_DEBUG_PHASE=before taskset -c 0,2,4,6,8,10,12,14 make GUEST_OS=none debug-qemu-pair PAIR_SECONDS=40
```

Repeat the shell test with ls /run in place of claim counts, exit both
shells before expiry, and compare boot IDs with boot-1/operator-before.json.
Neither [missing duration](empty.gz) nor [unknown phase](wrong.gz)
can enable the window.

### Regression commands

```sh
make GUEST_OS=none test-management-ssh test-management-place
cargo test --locked --offline -p xtask --test management
make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)/host"
```

[SSH and placement](final.gz) passed 5 and 15 tests. The
[installer client](login.log.gz) also passed a separate real [SSH
login and revocation](login.json) against the [retained option 4
inputs](../ssh-menu-verify/OPERATOR.md) using test-management-client.
The [management regression](reg.gz) passed 79 with 102 ignored.

## First installation boot

Two attempts to prepare another saved pair stopped **during installation**
with short Arm progress ([31 to 2669](power-install.gz) and
[39 to 2660](last-install.gz)). Saved disks had not been published, so
waiting for a later debug boot could not resolve this access gap.

To inspect immediately after both USB writes have been verified, use
the same private inputs and environment with another new PAIR_STATE:

```sh
PAIR_DEBUG_PHASE=before PAIR_DEBUG_SECONDS=30 taskset -c 0-11 make GUEST_OS=none install-qemu-pair
```

No debug credentials are issued by default. Use the same pair-status
and pair-shell commands while session.json is present. Compare against
operator-before.json directly under PAIR_STATE. A successful inspection
is independent of the Make verdict. Require successful installation and
preflight before ordinary boots. If an install fails keep that directory
offline. Do not import it into a working pair.

The implementation retained the normal journal and added an explicit
first-boot scenario for inspection. An [initial compile error](type-error.gz)
was fixed by dereferencing the borrowed saved root. [Final host](host5.log.gz)
and [management](mgmt-final.gz) tests passed with 766/219 and 79/102
passed/ignored respectively. No OS gate or physical test was run.

## Final first-boot result

[Installation](first.log.gz) completed in 105.23 seconds on CPUs 0–11.
[Both disks](result.json) persisted with verified offline history. The
[Arm](first-arm-runtime.gz) and [PC](first-pc-runtime.gz) PTYs returned
UID 0 and matched the respective [Arm status](first-arm-runtime.json)
and [PC status](first-pc-runtime.json). The [phase observation](power-order)
precedes PC target launch. A [wrong boot](stale-first.log.gz) failed.
The [operator receipt](operator-before.json) reports both removals in
448 ms and fresh login denial checked by 1218 ms. A later [status](offline.gz)
refused the absent manifest. The [PC](pc.serial.gz) granted admission
and the [Arm receipt](placement.json) advanced from 38 to 6390.
[Preflight](newcheck.gz) accepted those exact installed files.

An additional [retained-media installation](media-install.gz) on the
intermediate build stopped at 334 to 2473. The early-window timing can
alter scheduling. No reliability or improvement in Arm throughput follows
from the successful first boot.

## Separate saved boot

On the same PAIR_STATE we ran

```sh
PAIR_DEBUG_PHASE=before taskset -c 0-11 make GUEST_OS=none debug-qemu-pair PAIR_SECONDS=30
```

Both boot IDs changed. [Arm](saved-arm-runtime.gz) and
[PC](saved-pc-runtime.gz) root shells again matched the
[Arm](saved-arm-runtime.json) and [PC](saved-pc-runtime.json)
status objects. The [stale ID](stale-saved.gz) failed.
[Removal](saved-operator.json) took 395 ms and both fresh logins were
denied by 1167 ms. These timings start after the window loop.

The [PC granted admission](saved-pc.gz) after inspection. The overall
[saved boot failed](saved.gz). Arm advanced by only 2658 counts
(33 to 2691). The [fence](saved-result.json) records four exits and
[ordinary preflight](offline-check.gz) refused reuse. This demonstrates
access while diagnosing a failing boot. It does not qualify repeatable
job progress or successful recovery. Use [explicit recovery](../../jan01/saved-short-fence/)
only on an eligible fenced state.
