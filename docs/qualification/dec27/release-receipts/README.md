# Replay validation and release transactions

[Issue 563](https://github.com/jordanhubbard/agentos/issues/563) ·
[Criteria](criteria.txt) · [Source and archive hashes](versions.txt) ·
[Trust model](../../../TCB.md)

The [old reader](before.log.gz) at 700748d2 reported functional success
after substituting trial two's release.log for trial one's. Both writes
committed at revision 11. The two cluster IDs differed. Only a fixed
unit fixture checked this file. The deadline failure made the command
return 2 even with this substitution. The [same input](after.log.gz)
now fails before the report with a release receipt mismatch.

The [reader](../../../../xtask/src/qualification/receiver_series/fence.rs)
checks that each retired validator has a successful validation.log
put for the recorded cluster and original commit. The release protocol
also requires a release.log put matching the later revision in the
same quorum. Each response must contain exactly one put with the
matching nested revision. One series cannot mix the release protocol,
retirement alone and legacy trials. Legacy validation archives can
omit the log or retain the historical text acknowledgement.

These are cross-checks of trusted lab records. A put reply omits the
actual written key and value. It cannot prove the decision independently
of the event log or detect coordinated rewriting of all evidence.
The live controller, management VMs and deadlines are unchanged.

## Replay

Use a clean environment and the [source cadence archives](../source-cadence/).
Each unchanged [candidate](candidate.log.gz), [control](control.log.gz),
[earlier control](control10.log.gz) and [intermediate control](control50.log.gz)
report matched the saved JSON byte for byte, including the missed deadlines.
The following commands use Bash. Expect Make status 2 for these archives.
Check the report and diagnostic separately.

```sh
set -o pipefail
root=docs/qualification/dec27/source-cadence
for mode in candidate control control10 control50
do
  d=$(mktemp -d)
  tar -xzf "$root/$mode/receipts.tar.gz" -C "$d"
  p="$d/proof"
  export FENCE_PAIRS="$p/t1 $p/t1/guest $p/t2 $p/t2/guest $p/t3 $p/t3/guest"
  make GUEST_OS=none qualification-check-live-fence >"$d/log" 2>&1 || test "$?" = 2
  grep '^{"all_callbacks' "$d/log" | cmp - "$root/$mode/series.json"
  grep 'Error: application deadline missed' "$d/log"
done
```

Repeat with a fresh candidate extraction for each change. All seven
now fail without emitting the series report.

| Change under t1 | Evidence |
|---|---|
| Copy t2/release.log over release.log | [Wrong release quorum](after.log.gz) |
| Copy t2/validation.log over validation.log | [Wrong proposal quorum](swapped.log.gz) |
| Move validation.log aside | [Missing receipt](missing.log.gz) |
| Copy validation.log over release.log | [Stale revision](stale.log.gz) |
| Write not-json into release.log | [Malformed reply](malformed.log.gz) |
| Drop the release field and release/2 challenges from events.jsonl | [Orphan receipt](stripped.log.gz) |
| Also move release.log aside | [Mixed policies](mixed.log.gz) |

## Regression checks

The [Rust suite](xtask.log.gz) passed 665 tests with 61 ignored.
[Host tests](test-host.log.gz), [policy](policy-check.log.gz) and
formatting passed. The [older network series](qualification-check-live-net36.log.gz)
passed all 14 fixture tests and the three original transfers on replay.
No new guest execution or hardware qualification is claimed.

```sh
cargo fmt -p xtask -- --check
cargo test --locked --offline -p xtask
make test-host
make GUEST_OS=none policy-check
make GUEST_OS=none qualification-check-live-net36
```
