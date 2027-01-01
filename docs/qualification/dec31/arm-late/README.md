# Preserve the abandoned Arm STATUS reply across SSH

[Issue #468](https://github.com/jordanhubbard/agentos/issues/468) ·
[Criteria](criteria.txt) · [Parent](base) · [Versions](versions)

The [single24 failure](../paired-tcg/single24/result.json) returned
OS error 11 after a guarded retry. Its byte count is unknown. The old
reader took exactly 39 bytes before parsing a shell exit line. If the
control port supplied fewer bytes, the shell's status could be read
as payload. A failed read discarded the prefix. On a fresh manager
we [reproduced](before.gz) the error with ten injected bytes and
confirmed the prefix was unavailable. This does not establish what
happened to the historical reply.

## Change and boundaries

The [test harness](../../../../xtask/tests/management/reboot.rs) still
opens the independent control reader before resuming the target.
The first helper must time out, the next attempt must be locked out
and no new control request may be sent. Only then does the privileged
test shell read up to 39 bytes using the same three-second timeout.
It stages them in a private mktemp file in the disposable manager's
/run, sends status and size before the binary payload, removes the
file and sends a fixed trailer. Failed shell execution can leave
the temporary file until manager teardown. No target data becomes a
shell command. Only trusted management code constructs the envelope.

The local reader bounds the header, body and trailer at 32, 39 and
5 bytes. The eight-second socket read timeout and outer scenario
limits remain in force. A partial transport record can contain 39 bytes
if the trailer or exit status failed. The harness saves the available
bytes separately from the trusted envelope fields. It accepts only
a zero-status 39-byte record with an exact trailer for further checks.
The real target test requires an exact match with STATUS 13's terminal
state, updated sequence and checksum before publishing late.bin.
Root on the dedicated manager is trusted. No new manager binary,
seL4 image, recovery authority or physical device access is involved.

## Reproduce

Use the [installed pair prerequisites](../paired-tcg/#reproduction).
The standalone fragments test only needs the pinned management
dependencies, QEMU, SSH and KVM. For the baseline, apply the decompressed
[patch](baseline.patch.gz) in a separate checkout of the parent and
run qualification-management-late with fresh output. Expect failure.

```sh
umask 077
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true MGMT_PROFILE=compact
d=$(mktemp -d)
MGMT_RESULT="$d/final" taskset -c 16-19 make GUEST_OS=none qualification-management-late
MGMT_RESULT="$d/ordinary" taskset -c 0-7 make GUEST_OS=none qualification-management-pc
MGMT_RESULT="$d/single" taskset -c 8-15 make GUEST_OS=none qualification-management-pc-single
MGMT_RESULT="$d/single24" taskset -c 24-27 make GUEST_OS=none qualification-management-pc-single
make GUEST_OS=none test-management-reboot qualification-management-pc-replay
cargo test --locked --offline -p xtask --test management
taskset -c 16-23 make -j4 GUEST_OS=none test-host BUILD_TMP_DIR="$d/build"
```

## Results

Both [initial](after.gz) and [final](final.gz) SSH runs used a real
isolated manager with injected bytes at the QEMU control socket.
No target was attached. The [final captures](final/) show exit 143
for 0, 10 and 38 bytes and exit 0 for 39. Every byte was preserved,
including a NUL, a fake success line and a non-UTF-8 byte. The same
remote shell survived all cases. None was accepted as target evidence.
Local tests exercised every truncation of a valid frame, malformed
headers and a stalled Unix socket with four payload bytes received.

The three installed-pair trials ran concurrently. [Default](ordinary.gz)
and [single-thread TCG](single.gz) passed in 104.97 and 106.73 s.
Each verified the interrupted command guard and captured 39 bytes
with reader exit 0 on the restarted Arm target. The [default](ordinary/arm-runtime-restart/late-read.json)
and [single-thread](single/arm-runtime-restart/late-read.json)
captures matched the respective terminal counters. [Paired replay](replay.gz)
checked both again, including truncated and altered replies.

The [third trial](single24/result.json), on the CPU group that saw
the prior missing frame, missed the PC submit deadline at 8,047,902 µs
and stopped before Arm restart. Two inspections confirmed PC retirement
with a growing console. Keep that run failed. The historical byte count
remains unknown and the earlier single-thread screen remains failed.
No changes to the helper alarm, authority, retry guard or time limits.

The [focused tests](reboot.gz) passed all three cases. The [management
binary](full.gz) passed 15 with 14 ignored. The [host suite](host.gz)
passed 716 focused tests with 195 ignored. No OS gate or physical
installation ran. The changes are confined to tests, evidence and
operator guidance.
