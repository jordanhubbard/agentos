# Response rejection and child revocation

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Acceptance criteria](criteria.txt) · [Source and tools](versions)

## Failure before the change

The [parent](../../../../tests/child-spawn/parent_pd.c) already removed
the child's mapping and frame slot before reading its response. The
first five words could still cause a denial of service. On a malformed
word, the parent logged the cause and parked before suspending the
child, revoking its pool or sending the caller a failure.

The original parent received an early signal on board two and logged
a bad magic. No revocation record followed. The gateway exhausted
its own socket deadline. The coordinator eventually verified all six
maps using one retry, but the [test failed](before.log) on missing
reclamation evidence. [Baseline capture](before.tar.gz) includes the
affected board, gateway, coordinator, signed traffic and result.

## Change

The parent preserves the first header error and bypasses tile
acceptance. It executes the normal generation teardown and verifies
absence of stale slots. Only then can the linked board report failure.
The authenticated Ethernet path signs the existing FAILED response
without output. The failed board stops participating. Retrying is
safe here because the operation is a pure stencil calculation.

A notification carries no proof that the contents are correct.
Revocation remains a local check by the trusted parent. A remote
peer can verify the signature and failed request identity. It cannot
attest to local kernel operations or distinguish the two pattern
words from their common error message. The separate generation-zero
fault demonstration still keeps its child alive and stops on an
invalid header.

## Reproduce

Use the initialized submodules, Linux toolchain, OpenSSL, QEMU and
Arm virt SDK in [versions](versions). Set both SEL4_SDK and
MICROKIT_SDK to that SDK. Choose available CPUs on another host.
Generated signing keys stay in private labs.

```sh
umask 077
lab=$(mktemp -d)
timeout -k 20 1500 taskset -c 0-15 make -j2 GUEST_OS=none \
    qualification-cm5-tile-responses CM5_LAB="$lab" BUILD_TMP_DIR="$lab/tmp"
make GUEST_OS=none qualification-cm5-tile-responses-replay
make GUEST_OS=none qualification-cm5-tile-timeout-replay qualification-cm5-tile-retry-replay
```

Run a single pair by replacing the aggregate target with
`qualification-cm5-tile-early`, `qualification-cm5-tile-address`,
`qualification-cm5-tile-pattern0`, `qualification-cm5-tile-pattern1`
or `qualification-cm5-tile-stale`. To reproduce the baseline failure
in a disposable checkout of this revision, use the parent source from
the base commit in versions and run the early pair.

## Fault model

Every pair runs a control and a fault job on six independent Arm virt
seL4 boots per job on one Linux host. Only the latter's slot two runs
the patched child. All faults target the fifth map at offset 192.

* [Early](early.patch) signals without writing the response magic
  and attempts to keep writing to the shared frame. The test checks
  the rejected header. It does not count post-signal stores.
* [Address](address.patch), [first pattern](pattern0.patch) and
  [second pattern](pattern1.patch) flip one bit after computing the
  correct tile.
* [Stale](stale.patch) reports the preceding generation in the common
  header while leaving the current tile intact.

[Initial pilots](pilots.log) tested early and stale cases with the
linked-only fix. The final version routes all replaceable children's
header failures through teardown. No device, capability or wire format
changed. These results cover emulated CPU jobs and exclude physical
CM5, VideoCore and DMA validation.

## Final results

The [aggregate run](final.gz) passed all [ten jobs](results.jsonl).
Each control credited 144 tiles without retry. Each injected fault
required a single retry and credited 144 tiles, with no completion
for the rejected tile on slot two. The harness counts 145 native
attempts in each fault case. An early notification can occur before
any computation, so that count cannot establish that 145 calculations
ran. Elapsed times include boot and contention on a shared Linux host.

| Injected condition | Control ms | Fault ms | Terminal reason on slot two |
|---|---:|---:|---|
| Early signal | 20898 | 30680 | probe1-magic |
| Wrong physical address | 20380 | 31080 | probe1-paddr-mismatch |
| First pattern bit | 20128 | 33627 | probe1-pattern |
| Second pattern bit | 21352 | 31271 | probe1-pattern |
| Previous generation | 19196 | 21795 | generation |

[Image hashes](images.sha256) identify the private builds. The
[archive](links.tar.gz) carries the board and worker logs, public
verification material, link captures and coordinator results. The
[replay log](replay.log) shows 20 expected failures in scratch copies.
For each case the checker rejected an incorrect reason, a missing
revocation, an inserted timeout and a truncated capture. It verified
the intact pair and the restored fault capture. [Previous timeout
and payload replays](history.gz) and [host tests](host.gz) passed.

```sh
timeout -k 20 400 taskset -c 28-31 make -j6 GUEST_OS=none test-host BUILD_TMP_DIR="$(mktemp -d)"
```

The [repository gate](gate.gz) completed with exit status zero and
47 QEMU passes, including the default spawn, late-write, serial RX
and two-guest VNET scenarios. Run
`timeout -k 30 2400 taskset -c 16-27 make -k gate`.
The gate started after the parent change. The expanded native
response tests and their replay ran as separate targets.
