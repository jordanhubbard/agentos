# Source context retries during a fenced transfer

[Issue 556](https://github.com/jordanhubbard/agentos/issues/556) ·
[Acceptance criteria](criteria.txt) · [Versions and hashes](versions.txt)

**All six transfers missed the five-second application target.**
Keep the default drain policy. The [candidate](candidate/series.json)
median receipt was 5.721 s and the [control](control/series.json)
median was 5.376 s. Two trials missed with no requested retry sleep.
Even subtracting every requested sleep from each measured receipt
would leave all six over the limit. This arithmetic does not predict
how the guest or the number of retries would change under a new policy.

## Experiment

The [previous network-first trial](../live-standby-read/candidate/series.json)
spent 549 ms in requested waits after five FP context refusals.
The [new opt-in](../../../../xtask/src/qualification/handoff/checkpoint/fp.rs)
uses 11 ms times the number of context refusals up to eight, then
137, 274 and 411 ms. This places the first eight waits below one
100 ms source period. The count advances only after a context
refusal. The controller still waits for a blocked write to drain,
resumes the source after rejection, preserves timer waits and allows
at most twelve attempts. The existing VMM decides eligibility. No
IRQ is cleared, no guest code is changed and no deadline moves.

The [replay checker](../../../../xtask/src/qualification/receiver_series/context.rs)
uses an independent delay table. It checks the policy against the
receipt and requires the next request after the full delay from
observed resume. The [series](../../../../xtask/src/qualification/receiver_series.rs)
requires a held live-100 source, consistent modes and at least one
actual context wait for the candidate. The Linux host, local logs and
QEMU supervisor are trusted. No physical isolation or timing is inferred.

## Measurements

Both runs used the same executable, seven management VMs, two QEMU
Arm boards and the same 512 MiB Buildroot workload on a shared host.
The candidate ran first. The three withdrawal orders matched.
Times are µs except requested sleeps in ms. First request includes
the wait for a held write. Drain measures polling after resume.
Final stop is the upper bound through dispatch. Application includes
everything from cut-loop entry through callback. See [timing definitions](../../dec26/live-budget/).

| First withdrawal | Attempts | First request | Drain | Sleep ms | Final stop | Cut to submit | FIN to SYN | Application |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Candidate storage | 7 | 773862 | 455203 | 165 | 2933912 | 4517011 | 641772 | 5721091 |
| Candidate network | 8 | 662050 | 361466 | 576 | 2601885 | 4453128 | 1073966 | 6175169 |
| Candidate storage | 2 | 584757 | 459692 | 0 | 2744216 | 3826795 | 746413 | 5250809 |
| Control storage | 2 | 787765 | 455303 | 0 | 2939510 | 4222351 | 472456 | 5375861 |
| Control network | 3 | 445698 | 439545 | 23 | 3288264 | 4282671 | 695335 | 5739347 |
| Control storage | 5 | 701347 | 364816 | 138 | 2847131 | 4193615 | 560217 | 5339347 |

Candidate two requested 165 ms across five context retries and 411 ms
after a virtual timer refusal on attempt six. The next context wait
was 55 ms. Candidate three needed no such wait yet spent 1424014 µs
after submission, exceeding the remaining 1173205 µs. Neither the
source retries nor the FIN to SYN gap alone explains every miss.

All six passed the ownership, storage, duplicate denial, revocation,
retained TCP, clock, retry and atomic readback checks. The largest
disk gap was 5.990070711 s. Both series and all twelve nested
guardians recorded scratch removal and zero remaining children.

## Reproduction

Use [the lab prerequisites](../../dec24/live-fence/#reproduce) and
[storage dependencies](../../dec26/replica-stall/) on matching CPU
topology. Begin without other AOS overrides. Trials reused the guest
cache. Populate it with `cargo xtask fetch-guest --profile buildroot.toml`
if needed. Both live Make commands returned 2 for timing. Run both.

```sh
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
export AOS_LIVE_PERIOD=seven-net20-guest36 AOS_RESERVED_EVENTS=1
export AOS_FP_SOURCE_PERIOD=live-100 AOS_LIVE_BACKOFF=drain
export AOS_LIVE_HOLD=1 AOS_RECEIVER_CPU=1 AOS_LIVE_RESUME_LOG=serial
export AOS_LIVE_VCPU_PAIR=8,10
AOS_LIVE_CONTEXT_STEP=11 timeout -k 25 3400 taskset -c 0-15 make qualification-live-fence-series BUILD_TMP_DIR="$(mktemp -d)"
timeout -k 25 3400 taskset -c 0-15 make qualification-live-fence-series BUILD_TMP_DIR="$(mktemp -d)"
```

Both [candidate](candidate/offline.log.gz) and [control](control/offline.log.gz)
replay returned 1 on the deadline and reproduced live JSON byte for
byte. Archives omit outer commands and preserve guest event reservations.

```sh
cargo build --locked --offline -p xtask
for mode in candidate control
do
  d=$(mktemp -d)
  tar -C "$d" -xzf "docs/qualification/dec27/live-context-step/$mode/receipts.tar.gz"
  _build/cargo/debug/xtask check-live-fence -- "$d"/proof/t{1,2,3}{,/guest}
done
```

Replay rejected separate edits to the first candidate's
[policy](step.log.gz), [first context delay](delay.log.gz) and
[receipt](receipt.log.gz), a [shortened timer delay](timer.log.gz)
in the network trial, and a [mixed series](mixed.log.gz) with the
control replacing candidate two.

[Focused tests](unit.log.gz) passed with
`cargo test --locked --offline -p xtask --lib drain_step`.
[All xtask tests](all.log.gz) passed 654 with 59 ignored via
`cargo test --locked --offline -p xtask`. Formatting, [policy](policy.log.gz)
and [host tests](host.log.gz) passed via `cargo fmt -p xtask -- --check`,
`make GUEST_OS=none policy-check` and `make test-host` with the
[pinned client](../../dec26/cm5-join/remoteos-sdl.digest).
This change affects the host lab only. No new OS gate or hardware test ran.
