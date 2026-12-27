# Ordered workload start decisions

[Issue 593](https://github.com/jordanhubbard/agentos/issues/593) ·
[Criteria](criteria.txt) · [Tools and digests](versions.txt) ·
[Campaign](series.log.gz) · [Replay archive](receipts.tar.gz)

## Review of the historical alerts

[Check 161082343460](https://github.com/jordanhubbard/agentos/runs/161082343460)
reported 25 high-entropy values across 16 historical files.
For every [commit, path and line](locations.txt), the reported value
matched the sole remote-cut instance in that revision of the transcript.
The [supervisor](../../../../xtask/src/qualification/quorum/remote.rs)
formats the Unix nanosecond timestamp as 16 hexadecimal digits.
The [owner](../../../../tools/management/owner.c) also writes the ID
into sector records. The [transaction client](../../../../tools/management/fence_txn.h)
uses a separate private key and client certificate for authentication.
The timestamp alone confers no grant. This review covers only those
25 reported values. No scanner exclusions or history changes were made.

To verify from the repository root with the original commits available,
each comparison must print true. The line numbers are one-based.

```sh
while read -r commit path line
do
  git show "$commit:$path" | jq -es --argjson n "$line" '
    map(.event) | .[$n-1] as $r |
    [.[] | select(.phase=="remote-cut") | .instance] == [$r.token]
    and ($r.token | test("^[0-9a-f]{16}$"))
    and ($r.transaction | test("^(permit-1|duplicate-[12]|wrong-port-2)$"))' || exit 1
done <docs/qualification/dec27/start-replay/locations.txt
```

## Replay contract

Launch evidence now calls the supplied identifier attempted_instance.
The [reader](../../../../xtask/src/qualification/receiver_series/fence/starts.rs)
also accepts the legacy token field in an entirely legacy transcript.
Both fields together, mixed formats, malformed IDs, missing or extra
transactions, wrong roles, reordered decisions and changes to the
reserved service port fail replay. The six challenges must use their
exact expected IDs and ports, including the adjacent wrong port.
The previous check only required a different destination port and
omitted the source start challenges. These checks validate local
evidence consistency. They cannot authenticate a rewritten transcript.

The [six negative replays](mutations.txt) changed the first control
transfer from [the previous campaign](../source-refills/) one way at
a time. The changes were a denied source permit, a zero ID for its
duplicate, wrong port 1234, one renamed field, both fields on one
record and an extra destination duplicate. Each failed before timing
evaluation. The unchanged [control](control.log.gz) and
[candidate](candidate.log.gz) reproduced the archived series JSON
byte for byte and retained their application deadline failures.

## Fresh integrated runs

The [series](series.json) on one Linux host used seven KVM management
VMs and two emulated Arm boards with the Buildroot workload. All three
guest checks and functional replay passed. All three application
replies missed five seconds. [The campaign](result.json) failed and
reported zero remaining children. Keep [issue 556](https://github.com/jordanhubbard/agentos/issues/556)
open. These figures do not measure physical downtime.

|First withdrawal|Attempts|Dispatch ms|Final stop through dispatch upper bound µs|Application µs|
|---|---:|---:|---:|---:|
|Storage|2|4452|2945478|6048038|
|Network|4|4600|2987555|5723068|
|Storage|5|4146|2560276|5507225|

Follow [the live setup](../source-refills/) with the default source
schedule. The first starts.rs hash covers the live build before
appending the unit test. The last includes the test. The archive
omits outer command records and retains the guest event reserve.

```sh
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
export AOS_LIVE_PERIOD=seven-net20-guest36 AOS_RESERVED_EVENTS=1
export AOS_LIVE_BACKOFF=drain AOS_LIVE_HOLD=1 AOS_RECEIVER_CPU=1
export AOS_LIVE_VCPU_PAIR=8,10 AOS_LIVE_RESUME_LOG=serial AOS_FP_SOURCE_PERIOD=live-100
cargo xtask fetch-guest --profile buildroot.toml
timeout -k 25 3400 taskset -c 0-15 make qualification-live-fence-series BUILD_TMP_DIR="$(mktemp -d)"
```

The [offline replay](replay.log.gz) from a fresh extract returned
the same series JSON and exited 1 on the application deadline.

```sh
d=$(mktemp -d)
tar -C "$d" -xzf docs/qualification/dec27/start-replay/receipts.tar.gz
cargo build --locked --offline -p xtask
_build/cargo/debug/xtask check-live-fence -- "$d"/proof/t{1,2,3}{,/guest}
```

[Host tests](host.log.gz) passed with `make test-host`.
[xtask](all.log.gz) passed 649 tests with 59 ignored using
`cargo test --locked --offline -p xtask`. The
[policy check](policy.log.gz) and `cargo fmt -p xtask -- --check`
passed. This increment changes the host recorder and replay checks.
The prior integrated OS gate is documented [here](../integration/).
