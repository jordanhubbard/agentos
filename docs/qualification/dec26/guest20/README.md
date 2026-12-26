# Checking both guest schedulers before live import

[Issue 556](https://github.com/jordanhubbard/agentos/issues/556) ·
[Criteria](criteria.txt) · [Checks](checks.txt) · [Control](../live-destination/)

The root task configures guest reservations during startup. The
[VM manager](../../../../services/vm-manager/vm_manager.c) can configure
them again during lifecycle operations. Root serial output alone cannot
detect a manager built with different flags.

For the QEMU AArch64 seven-net20-guest36 lab profile both components
emit their effective constants into .aos_guest_schedule. The
[importer](../../../../xtask/src/qualification/handoff/checkpoint/import.rs)
uses llvm-objcopy with a separate temporary output to extract the section
from rt_main.o, vm_manager.o, root_task.elf and vm_manager.elf before
receiver launch. Each record has seven little-endian u32 fields. The role
is 1 for root and 2 for manager. Primary budget and period are 3600 and
10000 µs, secondary 25000 and 100000 µs, scheduling context size bits
10 and priority 150. No CPU allocation changed in the retained code.

[Replay](../../../../xtask/src/qualification/receiver_series.rs) checks
the event against all four records. It rejects mixed generations.
Historical archives without the event or any sections retain their
previous coverage. Build and evidence directories are trusted. This
checks constants in build products. It cannot authenticate the packed
image, detect coordinated replacement of all evidence or measure CPU
service, isolation or formal assurance.

## Two storage-first trials

One Linux host ran seven management VMs and two emulated Cortex-A57
boards with the Buildroot workload and held source write from the
[lab setup](../live-budget/#reproduce). All times below are µs.
Transfer excludes setup. Application starts at cut-loop entry.

|Trial|Application|Stop through dispatch upper bound|FIN to SYN|Transfer|
|---|---:|---:|---:|---:|
|[Prior 10 ms control](../live-destination/transfer.json)|6424676|2715040|1398016|28582730|
|[20 ms experiment](transfer.json)|6163509|2736048|1009553|26442455|
|[10 ms with compiled records](contract.json)|6224313|2870749|719631|27231432|

Both new transfers exercised the ownership and denial checks, disk
readback, clock sampling and TCP workload. Neither clock sample series
went backwards. Maximum disk record gaps were 6066240881 and 6259445630
ns respectively. Both commands exited 2 on the five-second application
deadline. No causal attribution or timing qualification follows from
these individual runs. The 20 ms variant retained 36% with 7200 µs
per period and 56 extra refills. It remains an experiment only.
Promotion requires at least three fresh matched runs with both
withdrawal orders and offline replay. Physical performance is unknown.

## Reproduce

Use the linked lab prerequisites, a clean build directory per variant
and the same CPU topology. For the experiment only, start at 656365e7
and apply the decompressed experiment.patch.gz with git apply, then
set AOS_LIVE_PERIOD to seven-net20-guest36-p20 in place of the value
below. For the compiled checks use this revision without that patch.

```sh
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
export AOS_LIVE_PERIOD=seven-net20-guest36 AOS_RESERVED_EVENTS=1
export AOS_FP_SOURCE_PERIOD=live-100 AOS_LIVE_BACKOFF=drain
export AOS_LIVE_HOLD=1 AOS_RECEIVER_CPU=1 AOS_FENCE_FIRST=storage
cargo xtask fetch-guest --profile buildroot.toml
make GUEST_OS=none test-guest-scheduling-host
timeout -k 20 1050 taskset -c 0-15 make qualification-live-fence
```

The period20 and contract archives include the serial streams, provider
logs, compiler lines and selected events. Management commands are
omitted. To check the first contract receipt and demonstrate rejection
of duplicate transfers, expect a reused-resource error from the last
command.

```sh
out=$(mktemp -d)
tar -xzf docs/qualification/dec26/guest20/contract.tar.gz -C "$out"
p="$out/proof/contract"
FENCE_PAIRS="$p $p/guest $p $p/guest $p $p/guest" make GUEST_OS=none qualification-check-live-fence
```

## Live mismatch injection

In a separate build with the same exports, remove the profile flag
only for the manager. The initial include changed the Make source root
and failed at SDK lookup. Clearing MAKEFILE_LIST at the end of this
test include restored the source lookup.

```sh
tmp=$(mktemp -d)
printf '%s\n' '#undef AGENTOS_RECEIVER_GUEST10' >"$tmp/mismatch.h"
printf '%s: CFLAGS += -include %s\nMAKEFILE_LIST :=\n' \
  "$PWD/_build/qemu_virt_aarch64/vm_manager.o" "$tmp/mismatch.h" >"$tmp/mismatch.mk"
MAKEFILES="$tmp/mismatch.mk" timeout -k 15 600 taskset -c 16-25 make qualification-live-migration BUILD_TMP_DIR="$tmp/tools"
```

The [launch sequence](mismatch/sequence.jsonl) stops after the source
boot and root record extraction at the [missing manager section](mismatch/schedule-vm_manager.o.log).
There was no receiver launch, source withdrawal or destination grant.
The [guardian](mismatch/result.json) reported zero remaining children.
Discard the injected build directory or rebuild the ordinary Buildroot
profile before rebuilding the receiver to avoid cached flags.
