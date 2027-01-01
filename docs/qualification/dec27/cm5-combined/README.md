# Pool startup with quorum grants and synchronized worker policy

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Original criteria](criteria.txt) · [Parents, tools and input digests](versions.txt) ·
[Operator guide](../../../../tools/cm5-pool/README.md#one-start-per-issuer-epoch-on-linux)

The integration combines [quorum admission](../../dec26/cm5-quorum/)
and [Arm restart policy](../../dec26/cm5-arm-disk/). The three labs
below use separate processes and credentials on one Linux host. Only
the first runs etcd. Only the last uses native seL4 compute children.
None exercises physical CM5s, VideoCore or DMA containment.

## Failures and corrections

* The [first revocation run](initial.log.gz) lost the worker state
  variable between assignment and exec. The [first quorum attempt](initial-quorum.log.gz)
  sent a coordinator to worker policy validation. Both roles had
  independently adopted CM5_CRL_STATE. The launcher now clears it
  once before setting role-specific values. The coordinator checks its
  separate revision directory during checkpoint open. Each v3 worker
  loads two signed DER files and refuses coordinator credentials and
  checkpoint options. The [next test](revocations.log.gz) attempted
  to create a second state directory with the same name. The fixtures
  now give the coordinator and each worker distinct private paths.
* An authorized v3 coordinator could [consume the resume epoch and
  listen](before-wire.log) for a job enrolled under v2. The
  [negative test](wrong-wire.log.gz) failed before launching workers.
  List mode now selects a separate roster filename and checksum domain
  before the start transaction. Both [v2 to v3](v2/changed-wire.log)
  and [v3 to v2](v3/changed-wire.log) fail. Renaming either roster
  [also](v2/renamed-wire.log) [fails](v3/renamed-wire.log). The test
  checks the start key is absent after each refusal and subsequently
  uses the same authorized epoch with the original mode.
  Existing synchronized jobs with ambiguous v2 filenames need fresh
  enrollment after fencing. Never rename records to bypass the check.

## Linux quorum and workers

The [test](../../../../xtask/src/qualification/quorum/cm5.rs) starts
three etcd voters and two contenders with separate TLS identities,
checkpoint directories and policy directories for each protocol.
[Both races](quorum.log) selected left. In each race the winner
verified nine maps and the loser never listened. On authorized
restart all nine maps were verified with zero pending tiles. An
observer, missing grant profile, wrong grant mode, future or stale
epoch, repeated start and loss of two voters all denied admission.
All previous compute processes exited before the operator regranted.

The synchronized case delivered issuer revision 18 to six workers
initialized at 17. Each worker restored local 17 and received 18 on
restart. The test compared all twelve files with the corresponding
signed lists after each run and checked for pending records. Each
[initial](v3/left.log) and [restored](v3/resume.log) job required
54 acknowledgements. To clarify the wording in the original criteria,
the issuer signs the list. Workers acknowledge its digest, slot and
map over mutual TLS. The acknowledgements carry no independent
signature. [Rollback](v3/rollback.log) was refused before consuming
the grant. The worker refused inherited [permit](v3/CM5_PERMIT_DIR.log),
[checkpoint](v3/CM5_CHECKPOINT.log) and [job](v3/CM5_CHECKPOINT_JOB.log)
options before restoring state.

Cooperating clients, intact quorum history and trusted local state
are assumptions. A start key cannot fence an already running owner.
The tests use Mesa lavapipe and Linux loopback. The quorum has no
authority over physical device DMA or the scheduler.

## Reproduce

Install OpenSSL and Vulkan development files, Mesa lavapipe, SPIR-V
tools, etcd and etcdctl 3.5.16. Use disposable output directories on
a filesystem supporting O_TMPFILE. Set PATH for the tool versions above.

```sh
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
for target in qualification-cm5-quorum test-cm5-revoke test-cm5-jobs test-cm5-requests test-cm5-members
do
  timeout -k 10 350 taskset -c 16-25 make GUEST_OS=none "$target" CM5_LAB="$(mktemp -d)"
done
```

[Quorum command](final.log.gz), [82 revocation](test-cm5-revoke.log.gz),
[18 checkpoint](test-cm5-jobs.log.gz), [two request](test-cm5-requests.log.gz)
and [12 membership](test-cm5-members.log.gz) cases passed.

## Arm cold boots

Use the [cross toolchain setup](../../dec26/cm5-input/#arm-guest-regression)
and the pinned Ubuntu Arm kernel. The [pilot](pilot.json) preceded
the separate roster domains. The [final run](verified.log.gz) rebuilt
the worker program and used fresh disposable ext4 files for each slot.

```sh
export CM5_QEMU_CPUS="0,1 2,3 4,5 6,7 8,9 10,11 12-15"
timeout -k 20 1100 taskset -c 0-15 make -j6 qualification-cm5-six-disk CM5_LAB="$(mktemp -d)"
make GUEST_OS=none qualification-cm5-six-disk-replay CM5_DISK_PROOF="$PWD/docs/qualification/dec27/cm5-combined/six-disk"
```

Each round booted six Ubuntu workers behind independent agentOS
VMMs plus one directly emulated Linux coordinator. The first round
verified six maps. All six workers restored received revision 18
and refused 17 in the cold round. Recovery at 18 verified six maps.
[21 boots](six-disk/result.json), 18 filesystem checks and
[offline replay](replay.log.gz) passed. Orderly unmount and host
readback cannot establish power-loss durability or prevent whole
volume rollback.

## Native compute regression

Use the [native authenticated setup](../../dec26/cm5-auth/).
Five [six-board QEMU scenarios](native.jsonl) verified 144 tiles
each. Loss retried one tile. The unacknowledged case recorded 145
executions for 144 tiles, so jobs must remain retry-safe. These runs
exercise authenticated gateway traffic and CPU children. The first
[archive attempt](omitted-first.log) omitted the signed first request
needed to verify cross-boot replay. The corrected [archive](native.tar.gz)
includes these packets and public keys. [All five replays](native-replay.log)
passed. The [build and execution log](native.log.gz) records the image
and runner checks.

```sh
export CM5_LAB=$(mktemp -d)
timeout -k 10 350 taskset -c 0-15 make -j6 GUEST_OS=none qualification-cm5-native-auth
d=$(mktemp -d)
tar xzf docs/qualification/dec27/cm5-combined/native.tar.gz -C "$d"
for mode in normal loss unacked requests padding
do
  (cd "$d/$mode" && "$CM5_LAB/native-auth/run" --verify "$mode") || exit 1
done
```

[Host suite](host.log.gz) passed with `make test-host` and the
[pinned SDL client](../../dec26/cm5-join/remoteos-sdl.digest).
[Full Rust suite](all.log.gz) passed 605 with 47 ignored using
`cargo test --locked --offline -p xtask`. The quorum and Arm disk
tests use explicit Make targets to select ignored tests.
Formatting and [policy](policy.log.gz) passed.

## OS regression

The [gate transcript](gate.log.gz) records 27 Arm, 10 x86-64 and
10 RISC-V QEMU passes. The command exited zero, including two-guest
routing and durable reconciliation. Use the four-board Microkit SDK
identified in versions.txt and set REMOTEOS_SDL_BIN to the pinned
client above.

```sh
unset VK_DRIVER_FILES
timeout -k 30 2000 taskset -c 16-27 make gate
```
