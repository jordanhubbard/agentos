# Local NBD identity during ownership transfer

[Issue 512](https://github.com/jordanhubbard/agentos/issues/512) ·
[Acceptance criteria](criteria.txt) · [Recovery](../../volume.md) ·
[Provider](../../../../tests/platform/epoch_provider.c) ·
[Fault injector](../../../../tests/platform/test_epoch_identity.c)

The controller used a lock file to serialize grants. Replacing that file
could leave two groups locking different inodes. Replacing the disk could
split clients across two histories under one grant. The provider now holds
both original files open from configuration to unload. Clients still open
independent lock descriptors. Each must refer to the pinned objects.
The grant and writer files can still rotate.

## Failure and regression

On Linux with nbdkit 1.46.2, libnbd, OpenSSL and a local filesystem
supporting sparse files and RENAME_EXCHANGE, run from the repository root.

```sh
make test-epoch-identity
make test-efi-fence
make test-host
cargo test --locked --offline -p xtask
```

In each fresh export the test exchanges the gate or disk with an otherwise
valid file before the first connection, restores it, exercises real I/O,
rotates the owner under lock and rejects the old grant. It then exchanges
files again with a valid connection retained. The original provider
[accepted all 12 substitutions](original.log) and changed the protected
sector. The [fixed provider](identity.log) rejected early and fresh opens,
retained reads, writes and flushes in all 12 cases. Direct descriptor
readback confirmed the targeted sector on the original and, for disk
swaps, the alternate file. Both EFI sizes use sparse files. This test
does not boot an EFI guest.

Reproduce the negative control with the final test and the old provider.
Expect exit 1 with twelve failed cases.

```sh
d=$(mktemp -d)
git show 4cd5ff31:tests/platform/epoch_provider.c > "$d/original.c"
cc -std=c11 -O2 -Wall -Wextra -Werror -shared -fPIC "$d/original.c" -lcrypto -o "$d/old.so"
cc -std=c11 -O2 -Wall -Wextra -Werror tests/platform/test_epoch_identity.c -lnbd -o "$d/identity"
timeout -k 5 90 "$d/identity" "$d/old.so"
```

The first harness crashed on the default mode (initial.log, status 139
inside Make). The null argument check was fixed before comparison.
Before and after logs cover the earlier retained-client test. Extended
and identity logs include startup. The remote replica variant only
compiled. The private directory, controller and local host remain trusted.
A rename that races an operation can be missed or detected after a write.
No rollback, remote fencing, hardware isolation or new seL4 proof follows.

## Local Arm transfer regression

Use the [same setup](../../dec24/callback511/README.md) on an otherwise
idle host. Each trial uses two local emulated Arm boards and local etcd.
Keep the qualification evidence directories printed by Make.

```sh
export TMPDIR=/var/tmp AOS_LIVE_PERIOD=seven-net20-guest36 AOS_RESERVED_EVENTS=1
export AOS_FP_SOURCE_PERIOD=live-100 AOS_LIVE_BACKOFF=drain AOS_LIVE_HOLD=1
export AOS_RECEIVER_CPU=1
for i in 1 2 3; do
  timeout -k 15 600 taskset -c 0-15 make qualification-live-migration || break
done
# Replay the retained series
base="$PWD/docs/qualification/dec25/storage-identity"
FP_RUNS="$base/run1 $base/run2 $base/run3" make qualification-check-live-migration
cargo test --locked --offline -p xtask --test epoch_identity
```

|Trial|Acknowledged records|Dispatch ms|Callback µs|Final stop bounds µs|Maximum record visibility gap ns|
|---|---:|---:|---:|---:|---:|
|[1](run1/result.json)|33|3720|4665034|2467284–2590192|4930933107|
|[2](run2/result.json)|34|3453|4208708|2507981–2615569|4767055737|
|[3](run3/result.json)|28|3476|4191428|2310821–2431807|3676818485|

The [series](series.log) passed including retry coverage. The callback
interval starts at cut-loop entry. The final stop bounds bracket suspension
through activation. Neither interval measures the full experiment. The
guest clock probes reported zero backwards samples. All three guardians
reported zero remaining children and scratch removal. Only this local
profile was exercised. No cross-ISA migration or uninterrupted service
claim follows.

The [receipt test](../../../../xtask/tests/epoch_identity.rs) matches
denied writes to actual QEMU peer IDs, requires destination withholding
before successful writes and rejects writes after either final fence.
It also checks all twelve negative controls against their fixed cases.
The first reader failed to compile because it borrowed temporary JSON
strings (replay.log). Owning the keys fixed [both tests](replay-fixed.log.gz).

The scratch build used a local copy with its own Git metadata. Use the
compressed source lists for file identity. They record Git blob IDs for
C, assembly, headers, Rust, TOML, Make and linker inputs. Run 1 used
live-source.gz, runs 2 and 3 used host-source.gz. The fault injector
changed between these lists and is separate from the live path.
The provider was identical throughout. The new receipt reader first
appears in replay-source.gz and its correction in fixed-source.gz.
Each run directory keeps the journal, serial, provider and result files
with ancillary logs and transaction inputs in supporting.tar.gz.

[Host tests](host-final.log.gz) and the [EFI fence](efi-final.log.gz)
passed. The [final Rust suite](xtask-final.log.gz) passed 542 tests
with 14 ignored. These are Linux qualification tool changes. No target
kernel or protection domain was changed and no release gate was run.
