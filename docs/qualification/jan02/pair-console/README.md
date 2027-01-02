# Read the target consoles on a saved QEMU pair

Use the [pair operator setup](../pair-ssh/) and keep the same private
PAIR_STATE directory. During a published window on that Linux host run

```sh
umask 077
for role in pc-runtime arm-runtime; do
    PAIR_ROLE="$role" make -s GUEST_OS=none pair-status
    PAIR_ROLE="$role" make -s GUEST_OS=none pair-console
done
```

Status checks the Linux manager. Console returns a single snapshot of
its target UART. Compare collector to the boot ID from status. The
manager verifies its UID, boot ID and role on the same SSH connection
that executes aos-capture. The client requests offset zero with that
boot ID and validates the framed response before printing escaped bytes.
First and next are byte offsets. Skipped reports bytes no longer retained.
An empty frame is valid and establishes no target activity. The command
has a 15 second watchdog after compilation. Keep output private.

The [operator](../../../../xtask/src/bin/console_io/pair.rs) uses the
same pinned endpoints and separate per-role root credentials as pair-shell.
This command issues no workload requests. The credentials still authorize
full administration on the management VM. Treat the host account,
management environment and enrollment as trusted and target output as
untrusted. Console data cannot authorize placement. Revocation denies
new connections. Open shells can survive until shutdown. No persistent
agent, physical serial adapter, guest memory inspection, installed SSH
service or target OS change is involved.

## Reproduce

Use the [saved pair dependencies](../../jan01/usb-persist/) and
[driver bundle](../installer-drivers/) with compact admission inputs.
Use an empty private parent on the TMPDIR filesystem. These commands
refer to the original host CPU numbering.

```sh
umask 077
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true MGMT_PROFILE=compact
export AOS_PAUSE_TRIAL=coordinated AOS_LATE_TX=1 AOS_PORT_AUDIT=1
export AOS_QUEUE_AUDIT=1 AOS_LATE_FLAGS=1
export PAIR_STATE="$(mktemp -d)/state"
taskset -c 0,2,4,6,8,10,12,14 make GUEST_OS=none install-qemu-pair
PAIR_DEBUG_PHASE=before taskset -c 0-11 make GUEST_OS=none debug-qemu-pair PAIR_SECONDS=40
```

Use a second terminal for status and console while session.json exists.
For a negative test use a private copy with the first boot UUID set to
all zeros, keeping the original keys and pins. Point only the Arm
console command to the copy. Expect nonzero exit and empty stdout.
Repeat with the original directory after discovery disappears.

## Results

[Base](base) · [Criteria](criteria.txt) · [Install](install.json)

The [early Arm snapshot](arm-runtime.text.gz) contained 3029 bytes
through UART readiness. The [PC snapshot](pc-runtime.text.gz) was
empty. The [launch order](../../../../xtask/tests/management/installed_pc.rs#L287-L291)
places the early window before PC startup. Both collector IDs matched
the respective manager status. A second read during the window was
byte-identical for each. The [stale boot](stale.err.gz), [absent](inactive.gz)
and [expired](expired.gz) session checks all failed without console output.
[Revocation](operator-before.json) recorded removal at 355 ms and both
new login refusals checked by 940 ms after the window loop.

The [first saved boot](boot.json) failed after inspection. Arm advanced
187 to 3323, below the required increment of 4096. The [second](boot2.json)
used the default post-placement window and explicit cold recovery. It
advanced 40 to 2892, so the pair was fenced again before the window.
Both failures recorded all four exits. The preceding early and default
attempts used the new console client with the original window positions.

## Inspect both targets before Arm submission

For saved boots only, PAIR_DEBUG_PHASE=after-pc now opens the window
after PC admission and reconciliation. Both targets have started and
the Arm job has yet to be submitted. The default still waits until both
jobs pass. This extra diagnostic interval changes scheduling and gives
the operator root access before Arm submission. Use it on trusted labs
only. It cannot inspect an earlier failed PC admission. The lab rejected
[invalid settings](invalid), including first installation with after-pc.

On a healthy saved pair use

```sh
PAIR_DEBUG_PHASE=after-pc make GUEST_OS=none debug-qemu-pair PAIR_SECONDS=30
```

The two fenced attempts above instead required [explicit recovery](../../jan01/saved-short-fence/).
Use this only for an eligible verified fence. Generation 2 omitted
PAIR_DEBUG_PHASE. Generation 3 used

```sh
PAIR_DEBUG_SECONDS=30 PAIR_DEBUG_PHASE=after-pc taskset -c 0,2,4,6,8,10,12,14 make GUEST_OS=none recover-qemu-pair
```

The first local output redirection referenced an unset variable before
invoking the client. Correcting the filename allowed both reads within
the same window. [PC](pc-runtime3.text.gz) contained 10973 bytes through
parking and [Arm](arm-runtime3.text.gz) contained 3029 through readiness.
The [PC receipt](reconciled.json) reported 32 calls. [Removal](operator-after-pc.json)
took 437 ms and both fresh logins were denied by 1007 ms. The subsequent
[Arm submission](placement.json) advanced 426 to 5894. This single
measurement cannot establish reliable progress or a benefit from delay.

To [compare](comparison) the escaped output to the binary UART evidence
without printing untrusted control bytes, run in this directory

```sh
set -eu
work=$(mktemp -d)
rustc --edition 2021 verify.rs -o "$work/verify"
for role in pc-runtime3 arm-runtime3; do
    file=pc.serial
    test "$role" = pc-runtime3 || file=arm-runtime.console
    gzip -dc "$file.gz" >"$work/raw"
    gzip -dc "$role.text.gz" >"$work/text"
    "$work/verify" "$work/raw" "$work/text" "$(jq -er .boot "$role.json")"
done
```

[Generation 3](boot3.json) completed recovery of generation 2 with the
same installed files, 10 journal records and no physical or Pi execution.
After withdrawal, session.json was absent and
`make GUEST_OS=none check-qemu-pair` [accepted boot 4](check.gz).
Boot 4 was not launched. [Host](host2.log.gz), [management](mgmt.gz)
and [SSH](ssh-final.gz) regressions passed. Repeat with
`make GUEST_OS=none test-host`, `cargo test --locked --offline -p xtask --test management`
and `make GUEST_OS=none test-management-ssh`. Host focused xtask tests
had 766 passes and 219 ignored. Management had 86 passes and 107 ignored.
The live commands above explicitly ran selected ignored scenarios.

For incremental reads after a snapshot see [pair-console-next](../pair-resume/).
