# Manager loss during an active Arm admission

[Criteria](criteria.txt) · [Fault injector](../../../../xtask/tests/management/primary/loss.rs) · [Journal](../../../../xtask/src/bin/place/journal.rs) · [Issue 468](https://github.com/jordanhubbard/agentos/issues/468)

## Reproduce

Use the [private keyboard kit and manager prerequisites](../primary-placement/#reproduce)
on Linux with KVM, loopback SSH, disposable QEMU processes and no attached
physical drives. Set kit to the trusted private kit directory. Adjust CPU
affinity to match available cores. No device, target PID or remote
hostname is accepted as the fault target.

    set -eu
    umask 077
    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true MGMT_PROFILE=compact
    pins="$PWD/docs/qualification/jan01/primary-install/SHA256SUMS"
    (cd "$kit" && sha256sum --strict -c "$pins")
    export INSTALLER_OUT="$kit" PRIMARY_OUT="$kit"
    export INSTALLER_SHA256=$(head -c64 "$pins")
    unset PC99_ADMIT_DISK USB_ADMISSION_INPUT MGMT_ARM MGMT_PUB
    logs=$(mktemp -d)
    MGMT_RESULT="$logs/loss" taskset -c 8,10,12,14 make GUEST_OS=none test-primary-manager-loss
    MGMT_RESULT="$logs/pair" taskset -c 16,18,20,22 make GUEST_OS=none test-primary-placement
    cargo test --locked --offline -p xtask --test management -- --exact primary::loss::replay_cut
    cargo test --locked --offline -p xtask --test management
    make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

## Protocol under test

The operator journal lives on the trusted host outside the managers.
The fault injector watches the sole target UART for initial status, a
granted START and an active STATUS in epoch one. It terminates the
owned Arm manager with SIGKILL during the progress job. It checks the
operator result, bridge exit, independent target run state and journal.
The live test accepts exactly three replies both at the trigger and after
shutdown. It requires a successful QMP quit and process reap before the
installed disk may move to the fresh boot directory.

The replacement manager receives a new key and boot identity. The test
presents the old key, the stale boot ID and the previously reserved ID
under the new boot. A separate two-member placement uses new identifiers.
Output to /dev/full fails after journaling. Additional requests get
reservations but the already occupied managers refuse admission. Both
replacement managers are killed after recording live witnesses. Offline
queries use only the host journal. There is no inference of completion
from an active status, a disconnected SSH client or manager death.

## Bound the recovery inventory before dispatch

The host listed up to 4,096 distinct requests but published new intent
files without that check. In a [race at 4,095](capacity/before.gz),
both contenders got the last slot. A subsequent inventory could no
longer be read. Reservations now use the same bounded filename index
as listing, under an exclusive lock on an independent descriptor
reopened from the held journal directory. Completion publication takes
the same lock so additions do not race the scan. The lock is dropped
before sending the job. The existing anonymous file, sync and
no-overwrite publication checks remain in place.

Use a local private Linux filesystem supporting directory locks and
O_TMPFILE. Upgrade all writers together with dispatch stopped. Older
writers or other processes ignoring the advisory lock can still break
the bound. Contended writers poll for about one second. A blocked
filesystem operation is not bounded by this retry policy. A failed
completion after dispatch remains uncertain. A full journal still
allows completion of an existing intent. It requires operator attention
before new jobs. Preserve records and fence unresolved jobs before
any change of storage. Do not clear a journal or switch to an empty
one to bypass duplicate protection. The change does not repair an
existing over-limit inventory. Reservation checks names and capacity,
not the integrity of every other receipt. Use journal-list while
quiescent for content validation.

    make GUEST_OS=none test-management-place

[Focused tests](capacity/checked.gz) include contention, interrupted
publication, two contenders for one slot and completion at the limit.
The separate live capacity fixture supplies 4,096 synthetic intents
to a second directory with a real eligible manager. No test record
is inserted in the operator journal. The offline CLI test fills a
copy of the five-record journal with additional test intents, then
checks that the complete inventory retains every original entry.

## Preserved runs and limits

[First injection](first.gz) passed before the capacity fix. Its
[pilot summary](pilot/result.json) still had an empty manager list.
[Next injection](final.gz) passed with three distinct boot IDs and
a specific offline lookup for the interrupted ID. Both are earlier
snapshots. The 4,096-entry guard was added afterwards.

The [first guarded test](guarded.gz) failed. The capacity probe passed
but progress on the later replacement job reached only 2,436 from 80
in a manager interval of 500,106,113 ns. Keep the 4,096 progress floor.
The [journal](short/inventory.json) retained the completed PC job and
three unresolved requests. The [short replay](shorttest.gz) checks
both Arm requests return no success. These are different limits:
the minimum worker count and the maximum number of journal requests
happen to have the same numerical value.

The [paired regression](pair.gz) failed when the second PC submission
timed out at 8,039,256 us. Both the [first](timeout/timeout-0.json)
and [later](timeout/timeout-1.json) inspections recovered the same
32-call receipt. This does not turn the timed-out submission into a
pass. The [unchanged retry](repeat.gz) passed in 119.83 seconds. Those
runs preceded the writer change. No timing guarantee follows.

[Host tests](checkpoint/parallel.gz) passed with 744 focused tests and
211 ignored after [isolating a seal test](checkpoint/). No physical
operation, production OS gate, migration, uninterrupted recovery or
automatic fencing service was exercised. The QMP fence is a test-host
operation on its owned child. It cannot stop a disconnected physical
machine. A running VM reported by QMP does not establish continued
worker progress. No pending intent was marked safe to rerun.

## Final guarded run

The [repeat with capacity enforcement](again.gz) passed in 103.77 s
on CPUs 8,10,12,14. The earlier short run used 24,26,28,30. Different
affinity is a confounder, not proof of cause. No acceptance threshold
changed. The [active admission](runtime/cut/cut.json) was observed
482,662 us after starting submission, before SIGKILL. The [manager](runtime/cut/arm-runtime.exit)
and [target](runtime/cut/fence.json) have different PIDs. The operator
returned failure with no stdout. The target was still running before
shutdown. The [new manager](runtime/result.json) rejected stale identity
and prior reservation. The separate [full journal](runtime/full.stderr)
also rejected submission.

[PC99](runtime/reconciled.json) completed 32 calls. [Arm](runtime/arm-reconciled.json)
advanced from 552 to 14,245 and the stopped count remained 14,892.
After both replacement managers died, [inventory](runtime/inventory.json)
returned two historical completions and three unconfirmed requests.
Only the first unconfirmed Arm request corresponds to an observed
mid-job crash. The other two are deliberate admission refusals.
The [replay](replay.gz) checks the interrupted UART prefix, invalid
lengths, an altered active flag with a repaired checksum, controller
identities and the offline history against a private copy. It cannot
authenticate archived logs or establish the temporal order independently.
[Management tests](tests.gz) passed 44 with 68 ignored, including the
4,096-row CLI replay and the earlier short-run refusal.

The [final host repeat](cleanhost.gz) passed with the same focused counts.
