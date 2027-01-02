# Diagnosing a refused first Arm admission

[Issue 468](https://github.com/jordanhubbard/agentos/issues/468) · [Criteria](criteria.txt) · [Base](base) · [Operator procedure](../../jan01/pair-receive/OPERATOR.md)

After a failed initial installation from the private PC99 and Arm virt
kit, preserve the entire directory. With PAIR_STATE still set, run

    make -s GUEST_OS=none inspect-qemu-install-refusal

A zero exit means the records agree on a failed installation. The JSON
reports passed=false, resumable=false and fence_required=true. On any
other outcome keep the request fenced and investigate the original logs.
A failed install has no prior installed generation to recover. Never
resubmit this request. A separate disposable installation needs a new
state directory and fresh enrollment. The harness uses fixed test request
IDs under separate journals and manager boots.

## Scope

The journal test deliberately directs receipt output to /dev/full.
Normally it recovers the committed receipt and checks duplicate refusal.
In two [previous installs](../pair-resume/) an actual short Arm run
instead left an unconfirmed intent. Only a nested process error survived.
Both older states fail this new check. Never manufacture missing evidence.

The first journaled Arm submission now uses the same diagnostic path as
a saved boot. Only a short diagnostic for the expected request and boot
triggers the additional read. The pre-existing negative probes and the
normal successful journal path remain. A successful install can still
have a status 1 arm-submission.json due to the intentional output fault.
Use the overall result, journal and preflight.

The check reads private files under the pair lock. It requires six
validated control frames, matching counters and interval from two failed
commands, a completed PC receipt, the PC negative probe, the unconfirmed
Arm request, and four distinct SIGKILL exit records. Conflicting media,
active session markers and altered verdicts are refused. Only run this
after the install process exits. The lock coordinates saved sessions,
and initial creation uses a new directory. This assumes a trusted owner
and parent paths. It cannot establish host integrity, external fencing,
physical device behavior or safe reuse. The QEMU Arm virt disk is not
Pi media.

## Reproduce

Use the [setup environment](../../jan01/pair-receive/OPERATOR.md) through
the audit flags, including AOS_LATE_TX=1. Use two fresh private states.

    export QEMU_PAIR_MEDIA="$kit/media"
    export PAIR_STATE="$(mktemp -d)/failed"
    make GUEST_OS=none test-qemu-install-refusal
    make -s GUEST_OS=none inspect-qemu-install-refusal
    export PAIR_STATE="$(mktemp -d)/normal"
    make GUEST_OS=none install-qemu-pair-media
    make GUEST_OS=none check-qemu-pair
    cargo test --locked --offline -p xtask --test management
    make -j4 GUEST_OS=none test-host BUILD_TMP_DIR="$(mktemp -d)"

The fault target expects Cargo exit 101 from the inner installation and
requires an independently checked refusal plus a measured QMP pause of
at least 480 ms after the third reply. A timeout cannot pass. The
admission threshold stays at 4096 and the manager keeps its normal clock.

## Observations

The [first injected run](refused/install-refusal.json) paused for 480237 us.
The [manager](refused/arm-submission.json) and [lookup](refused/arm-refusal.json)
agreed on 650 to 1590 in 500080127 ns. The replay test uses these records
in private scratch and challenges the lock, result, media, session, wire,
exit, lookup and journal. The first full management suite hit lock
contention in the replay. It passed alone. Explicit unlock on both
verdicts avoids relying on the last close during concurrent forks.
Three subsequent full runs each passed 97 tests with 128 ignored.

The [second injection](final.gz) stopped at 192 to 1211 after a 480307 us
pause. The outer Make target passed. A subsequent read using the explicit
unlock implementation [confirmed the refusal](verified.json) with
[identical hashes](verified.sha256) before and after. The [normal install](control.json)
passed with [178 to 8286](control-placement.json), offline history and
preflight for boot 1. The refusal reader rejected this successful pair.
These independent installs overlapped on one Linux host. Timing is
descriptive only. No cause for the two earlier natural failures follows.

The initial compile error during journal extraction is in compile-error.gz.
The extraction was dropped in favor of the existing saved inventory reader.
The fixture is from the first run before the replay test and pending ID
helper were finalized. The second run used the Make target. The explicit
unlock correction affects offline inspection only. Final test-host exited
zero with 773 passing and 222 ignored in the xtask library suite. Separate
ignored QEMU cases above are the only new live scenarios claimed.
