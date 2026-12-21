# Supervisor death around installed disk publication

[Issue 436](https://github.com/jordanhubbard/agentos/issues/436) ·
[Acceptance](../../acceptance.md#supervisor-loss-at-installed-disk-publication) ·
[Runbook](../../runbook.md#supervisor-death-during-release) ·
[Decision](../../decisions.md#reconcile-release-before-granting-another-publisher)

## Method

One Linux x86-64 host runs three local mTLS voters, a supervisor under
an observer, PC99 and AArch64 virt QEMU boards, and their gateways.
Use the same pinned desktop and managed ARM disks as the
[prior run](../managed-release/README.md). Build on local storage.
[Versions](versions.txt) starts with the parent revision and the local
build base. Apply the [overlay](final.sha256) to the base and remove
the retired tracker configuration as in the parent. The [kit build](packaged.sha256)
also updates LAB.md. The lab archive is private and intended for QEMU.

```sh
cargo test --offline -p xtask
make test-host policy-check qualification-desktop-write
make qualification-portable-kit
```

[Host checks](checks.txt) include the separate SATA run. Optional
remoteos-sdl was absent. No target change or new OS gate claim.
Verify [archive digest](archive.sha256) for portable-YRQYlE before
extracting and checking [contents](verify.txt). The portable repeat
uses the extracted runner and managed profile plus the previously
expanded, pinned PC disk. Use the commands in the runbook.

## Results

| Fault | Scenario ms | Decision |
|---|---:|---|
| [Before submission](before-release.jsonl) | 123586 | No release found. Published once at revision 16. |
| [Reply discarded](after-release.jsonl) | 122484 | Reused revision 15 without a new publisher. |
| [Recreated claim](release-claim.jsonl) | 65842 | Expected failure. Original reservation retained. |
| [Changed pin](release-pin.jsonl) | 65721 | Expected failure. No attachment or replacement. |
| [Earlier supervisor loss](restore.jsonl) | 123679 | Seven children adopted and cold restart passed. |
| [Standalone reply discarded](portable.jsonl) | 112112 | Reused revision 15. Cold guest readback passed. |

The first four cuts occur after ARM gateway loss and emulator exit.
The observer reaped the other five children. Both submission cases
persisted the same intent format before dispatch. After submission,
etcdctl stdout went to /dev/null. The observer used quorum records
after a new election to determine the result. Both successes denied
republication, verified the original 64 MiB disk before and after
supervisor death, then verified the three-record successor. Conflict
tests intentionally returned a failing result and proved that the
peer retirement transaction was rejected. These times include initial
boot, injection, cold restart where applicable and teardown. No VM
execution state or connection survives the cold restart.

[Run index](runs.txt) lists mode, directory, elapsed milliseconds and
count of retired client denials. JSON files contain the original guardian
results. JSONL excerpts preserve integer IDs and append order across
different clock origins. The .in excerpts are retirement comparisons
and operations with the last blank separator omitted. The controller
retains administrative authority over all keys and guest data. No
physical failure, arbitrary mid-RPC loss or distributed fence is proven.

All six local overlays matched their manifests after execution. The
decision and results pages were appended after those snapshots. Use
the parent versions of those pages and the pre-packaging LAB.md for
the checkout manifest. The acceptance text is from this change.
