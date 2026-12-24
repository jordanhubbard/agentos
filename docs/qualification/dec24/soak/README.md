# Arm mixed boot and handoff replay

[Issue 460](https://github.com/jordanhubbard/agentos/issues/460) ·
[Acceptance](../../acceptance.md#december-24--460-retained-evidence) ·
[Earlier interruption](../../dec23/soak/README.md)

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
