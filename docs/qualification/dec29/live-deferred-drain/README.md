# Poll storage after the first busy retry

[Issue 782](https://github.com/jordanhubbard/agentos/issues/782) ·
[Predeclared criteria](criteria.txt) · [Run](result.json) ·
[Full metrics](series.json) · [Archive](receipts.tar.gz)

## Result

One three-transfer QEMU series met the existing timing, integrity,
ownership and retry checks with default source reservations and a
seven-net20 receiver. The retry policy is opt-in. The original
[context](../paired-software/#planned-live-migration-on-separate-emulated-arm-boards)
and [split](../live-default-split/) timing misses remain. The two
earlier policies and this series encountered different busy sequences.
No causal improvement or worst-case bound follows.

| Withdraw first | Busy refusals | Application s | Final stop upper s | Transfer s | Max sampled guest clock gap s | Max disk gap s |
|---|---:|---:|---:|---:|---:|---:|
| Storage | 1 | 4.434250 | 2.729208 | 28.249448 | 0.826 | 5.116 |
| Network | 1 | 4.196667 | 2.674043 | 29.881681 | 1.121 | 5.025 |
| Storage | 4 | 4.637880 | 2.519055 | 26.573652 | 0.697 | 6.111 |

Application time includes retries from the start of the cut loop to
the application response. Final stop through dispatch is an upper
estimate. Each must be strictly below 5 s. Transfer measures copy through
reply excluding setup and must be below 60 s. These intervals overlap.
The smallest application margin was 362120 µs. The guest clock never
went backwards in the samples. Disk progress gaps exceeded five seconds
in every run. This matters for applications with I/O deadlines.

The lab uses two compatible Arm virt machines under QEMU TCG on one
Linux host, the Buildroot profile, a clock and timer workload, dirty
memory, floating-point state, network traffic and writable block
storage. For the topology, transfer semantics, workload and dependencies
see the [resource lab](../../dec24/live-fence/) and [toolchain](../paired-software/versions).
The host, management VMs, relays, private files, clock and QEMU control
channels remain trusted. There is no guest migration agent. These trials
cannot qualify another guest, an ISA change, physical isolation, storage
durability after power loss or uninterrupted execution.

## Control and observation

The [controller](../../../../xtask/src/qualification/handoff/checkpoint.rs)
resumes the source after a busy refusal. With AOS_LIVE_BACKOFF set to
deferred-drain it waits 69 ms on the first such refusal. For subsequent
busy responses it reads the [producer's generation](../../../../platform/blk-virt/vmm_virtio_blk.c)
from the export page, using the existing [bounded poll](../../../../xtask/src/qualification/handoff/checkpoint/fp.rs).
An odd value means a busy observation. The next even value records
completion. The first unpolled refusal still advances the generation.
Only a new successful export authorizes the handoff. A poll cannot
substitute for it. The attempt limit remains twelve. Omitting the
override restores the original context policy.

In trial three the second and third refusals timed out with values 3
and 5 after 201118 and 201261 µs. The fourth observed 7 then 8 after
195017 µs. The 200 ms budget is checked between reads. Host scheduling
and the 2 ms polling interval can extend elapsed time. The three polls
totalled 597396 µs across 294 reads. A fifth cut succeeded. All three
trials recorded shortened busy retries. None observed an FP refusal.
The original checker requires a completed poll for a fenced drain
series. First waits alone would fail that gate.

The [independent reader](../../../../xtask/src/qualification/receiver_series/context.rs)
checks policy identity, offsets the expected generation without
counting a fictitious poll and requires the next request to follow
the wait. It rejects mixed policy series. This changes host qualification
code only. Local evidence is trusted. Replaying it checks consistency,
not authenticity.

## Reproduction

Use commit 338b1c8933b1ec9abb5c19d840050517d8b7e84b, a private Linux
checkout and the [prerequisites](../../dec24/live-fence/#reproduce).
Set MGMT_DEPS and the four-board SDK. Clear other AOS overrides.
Use the pinned Buildroot kernel and initrd. The host also ran the
host regression suite during part of trial one.

    umask 077
    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true SEL4_SDK="$MICROKIT_SDK"
    cargo xtask fetch-guest --profile buildroot.toml
    export AOS_RECEIVER_CPU=1 AOS_LIVE_PERIOD=seven-net20
    export AOS_FP_TARGET_SCAN=planned-parallel AOS_LIVE_BACKOFF=deferred-drain
    timeout -k 10 3400 taskset -c 0-15 make qualification-live-fence-series BUILD_TMP_DIR="$(mktemp -d)"

Use this branch for archived replay. The archive omits management
commands and retains the console and gateway observations from the
transfer logs. A [fresh extraction](archive.gz) reproduced the
[online verdict](online.gz) exactly after sorting JSON keys.

    dir=$(mktemp -d)
    tar xzf docs/qualification/dec29/live-deferred-drain/receipts.tar.gz -C "$dir"
    p="$dir/proof"
    FENCE_PAIRS="$p/t1 $p/t1/guest $p/t2 $p/t2/guest $p/t3 $p/t3/guest" make GUEST_OS=none qualification-check-live-fence

Each negative used a fresh extraction. In t3/guest/events.jsonl change
the fp-retry initial value [7 to 5](stale.gz), end_us
[362841 to 361722](late.gz), or each polling budget
[200 to 1500](budget.gz). In t3/guest/result.json change
[first_busy_wait_ms from 69 to 70](receipt.gz). Each failed with
Make status 2. The [default](default.gz), [single-guest](candidate.gz)
and [split](split.gz) archives retained their original sorted JSON
and failure status.

## Interrupted ownership transfer

Use the same environment as the online run. Kill only the disposable
arbiter VM through the lab's interruption setting.

    for point in before during after
    do
      first=storage
      if test "$point" = during; then first=network; fi
      AOS_RESOURCE_INTERRUPT=$point AOS_FENCE_FIRST=$first timeout -k 20 1050 taskset -c 0-15 make qualification-live-fence BUILD_TMP_DIR="$(mktemp -d)"
    done

| Interruption | Quorum owner | Active services | Transfer |
|---|---|---|---|
| [Before owner change](before.json) | Alpha | Neither | [Aborted](before-guest.json) |
| [After owner change, before start](during.json) | Beta | Neither | [Aborted](during-guest.json) |
| [After both grants](after.json) | Beta | Beta | [Aborted](after-guest.json) |

The [before](before-events.gz), [during](during-events.gz) and
[after](after-events.gz) journals each record the frozen source hash
and matching remote guest volume. Guest dispatch was withheld and
the inner transfer failed with remote release interrupted. All three
outer checks passed with no remaining children. In the last case
services have advanced farther than the guest. Keep the workload
fenced until ownership is reconciled. These tests establish no
automatic restart following loss of the common host.

## Regression checks

Use a clean environment without live overrides. [Host](host.gz)
passed 662 with 144 ignored in the xtask library. The focused
[migration](cli.gz) and [fence](fence.gz) suites passed 19 and 14 tests.
The [initial unit run](unit.gz) preceded the additional storage-mode
guard. The full host run includes the guard.

    make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
    cargo test --offline -p xtask --test live_migration
    cargo test --locked --offline -p xtask --test live_fence
    timeout -k 10 3600 taskset -c 24-31 make gate QEMU_TEST_TIMEOUT=300

The [full gate](gate.gz) ran from a separate clean clone of 338b1c893
with the same pinned submodules and the Ubuntu guest inputs from the
[paired lab](../paired-software/). It [exited zero](gate.rc) with
47 board PASS records, 27 Arm virt, 10 RISC-V virt and 10 x86 generic,
including two-guest VNET routing and reconciliation. It overlapped
the interruption drills after the timed series had finished.
