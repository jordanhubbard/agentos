# Arm mixed boot and handoff replay

[Issue 460](https://github.com/jordanhubbard/agentos/issues/460) ·
[Acceptance](../../acceptance.md#december-24--460-retained-evidence) ·
[Earlier interruption](../../dec23/soak/README.md)

## Verdict for the pinned source

**Passed** on madmax, December 23 22:17:26 to December 24 22:31:09 UTC.
The [result](result.json) covers 91 complete pairs over 87,222,927 ms.
[Events](events.jsonl) and [replay](replay.json) show a clean
[6ec8036387](https://github.com/jordanhubbard/agentos/commit/6ec80363878f3f0b6bce95bd99c9835635fd5d0d)
throughout, with no partial pair. Pair 90 ended 157.221 s short of
24 hours. Pair 91 crossed the limit and finished successfully.
No time from the earlier 27-pair interruption or 48-pair modified
control was included.

Each pair ran native workloads alongside Ubuntu live AArch64,
including three interleaved network checks and functional SSH.
A separate volatile Buildroot board then underwent a local QEMU
stop-and-copy handoff. This covers repeated boots and transfers.
It does not demonstrate one continuously running workload, per-guest
live migration, durable writes, cross-host fencing, physical isolation
or endurance of subsequent changes. All 91 mixed logs contained the
Ubuntu warning “Timed out while waiting for udev queue to empty”
before eventual successful checks. No root cause was established.

|Measurement|Minimum|Median|Maximum|
|---|---:|---:|---:|
|Mixed command, ms|727898|854326|1427910|
|Ubuntu authenticated boot, ms|555611|658269|1187588|
|Handoff command, ms|51038|56794|73063|
|Stop to destination running, ms|1651|1668|1722|
|Request to payload, ms|2482|3563|4704|
|QMP RAM bytes transferred|216615870|216734643|216824715|
|Volatile writer samples|5|6|7|

The stop interval ends at QMP running status. The application witness
comes later. These are distinct measurements. [Service start](running.txt),
[terminal journal](finished.txt) and [cleanup](cleanup.txt) agree with
the final receipt. Each handoff reported zero remaining children.
After exit the service was inactive, no recorded process remained,
no scratch directory remained and TCP 12748 had no listener.

The private archive on madmax is under
`$HOME/.local/state/agentos/qualification/soak-ztnXGi`.
All 2641 file digests matched both the originals and the archived
copies. Replaying the archive reproduced the original report exactly.
[Manifest digest](private.sha256) identifies that file set. The
public summaries alone cannot rerun the evidence checks.

For a new run use a dedicated clean checkout at the pinned commit,
SDK 2.3.1-agentos-e60776ac-cr2, QEMU 10.2.1 TCG, the Ubuntu live and
Buildroot bundles and a free loopback port. Follow the [runbook](../../runbook.md).
Allow 26 hours for the final pair. Use the newer reader for replay.

```sh
make qualification-soak QEMU_TEST_SSH_PORT=12748
```

## Verification changes

The [reader](../../../../xtask/src/qualification/soak.rs) now checks
each Ubuntu terminal's six nonce-bound responses against the session
identified in the mixed log. It requires a unique local session directory,
the same account and forwarded port, a passing session result and a
matching serial footer. The session transcript digest identifies the
bytes replayed. It does not authenticate a malicious evidence producer.
A contradictory failure in the host assertions or step record invalidates
the pair.

Each subsequent Buildroot board must retain one image digest throughout
the history. Check the console login, the QMP RAM byte count against the
transfer record, the nested timer bounds, the Wget request and the digest
line followed by the completion marker. These checks depend on this
specific image and protocol. Neither the HTTP file nor the numbered
writer is persistent storage.

## Negative controls

Take the first nine event rows and the logs and referenced files for
pairs zero and one. Omit the terminal result. The [original reader](before.jsonl)
counted both pairs in every copy. The [updated reader](after.jsonl)
counted both in the unchanged copy and rejected each individual alteration.
Both readers returned nonzero on every copy because a prefix is incomplete.

|Copy|Single change in pair one|
|---|---|
|terminal|Delete the terminal package response|
|profile|Change SSH port to 12345|
|status|Write FAIL as the SSH result|
|repeated|Reference the first session again|
|image|Change the leading digit of the handoff image hash|
|bytes|Increment the QMP transfer count|
|timer|Set request to payload time to 1 ms|
|payload|Delete the transfer completion line|
|request|Keep only the HTTP request line|
|failed|Insert an SSH network failure beside the pass|
|contradictory|Add a failure field to the mixed completion|

## Replay

Retain the [previous layout](../../dec21/soak-boots/README.md) and the
referenced sibling guest-session-* directories including profile.txt,
terminal.log and result.txt. Older archives without these sessions
require the old reader at 5a0c62305a. Keep the raw files private because
they contain console and management traffic. The command resolves local
siblings by basename even when the archived build directory has moved.

```sh
make qualification-check-soak SOAK_RUN="$ARCHIVE/_build/evidence/soak-ztnXGi" \
  SOAK_REVISION=6ec80363878f3f0b6bce95bd99c9835635fd5d0d
```

## Reader regression checks

The [host tests](host.log.gz), [Rust tests](xtask.log.gz) and
[standard gate](gate.log.gz) passed with 478 Rust passes, 10 ignored
tests and 47 QEMU board passes. The optional RemoteOS SDL binary was
absent. [Host](checks.gz) and [gate](gate.gz) used the same 1885
selected build inputs. The [second gate](../serial-reply/README.md#regression-checks)
includes the additional timing test. Neither gate changes the source
revision of the running soak.
