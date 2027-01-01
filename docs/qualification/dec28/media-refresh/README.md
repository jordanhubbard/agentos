# Paired diagnostic media after scheduling changes

[Issue 591](https://github.com/jordanhubbard/agentos/issues/591) ·
[Criteria](criteria.txt) · [Base revision and environment](versions.txt) ·
[Changed build inputs](changes.sha256) · [Trust model](../../../TCB.md)

## Guest budgets

[Four direct compiler combinations](before.txt) bypassed the board
Makefile. For instance, CM5_WORKER_SPLIT and RECEIVER_SHORT_VMM could
request 15 ms in a 10 ms period in the root task. The shared header
now rejects mixed worker, source and receiver schedules. Root can still
select group 4 for the export block services. The VM manager receives
no such group argument. The [host check](schedule-after.gz) exercised
both slots, 12 valid cases and 14 expected compiler refusals. This is
a build guard. No scheduling parameters changed.

[Eight extracted records](schedules.txt) matched trial 1 in the
[previous transfer](../receiver-block2/candidate/receipts.tar.gz) byte
for byte. This checks compatibility of the emitted records only.
There was no new live migration measurement.

Use the four-board SDK and pinned Buildroot profile from the
[transfer experiment](../receiver-block2/). Run in a private tree.
Extract proof/t1/guest from the archive to a separate temporary directory.
After each build use llvm-objcopy --dump-section with a distinct output
ELF to avoid changing developer files. Compare each record with the
corresponding file under proof/t1/guest using cmp.

```sh
set -eu
make GUEST_OS=none test-guest-scheduling-host BUILD_TMP_DIR="$(mktemp -d)"
cargo xtask fetch-guest --profile buildroot.toml
scratch=$(mktemp -d)
tar xzf docs/qualification/dec28/receiver-block2/candidate/receipts.tar.gz -C "$scratch" proof/t1/guest
for side in source receiver
do
    if test "$side" = source
    then
        set -- GUEST_SOURCE_BLOCK_TEST=share45
        prefix=source-
    else
        set -- GUEST_IMPORT_TEST=1 AOS_RECEIVER_PERIOD=seven-net20-guest56-blk2 GUEST_EXECUTE_TEST=1 NATIVE_RUST_TEST=receiver AOS_RECEIVER_RESUME_RING=0 AOS_RECEIVER_STANDBY_READ=0
        prefix=
    fi
    timeout -k 20 450 make build TARGET_ARCH=aarch64 GUEST_OS=buildroot GUEST_EXPORT_TEST=1 GUEST_FP_TEST=7 "$@"
    for file in rt_main.o vm_manager.o root_task.elf vm_manager.elf
    do
        record="$prefix$file.schedule"
        llvm-objcopy --dump-section ".aos_guest_schedule=$scratch/$record" "_build/qemu_virt_aarch64/$file" "$scratch/$side-$file"
        cmp "$scratch/$record" "$scratch/proof/t1/guest/$record"
    done
done
```

## Build and readback

Use the [integrated build and SD commands](../../dec27/integration/)
with the [pinned Pi inputs](../../runbook.md#hp-and-pi-admission-media).
The [SDK checks](sdk.gz) exercised probe and admission with a conflicting
outer SDK and missing explicit SDK. The [first attempt](build-failure.json)
failed because relocated Arm binutils could not load their
[shared libraries](prepare-failure.log.gz). For unpacked Ubuntu packages
set LD_LIBRARY_PATH to the unpacked usr/lib/x86_64-linux-gnu containing
libbfd and libopcodes before invoking make.

The [retry](retry.json) and [build with the guard](final.json) used
8,000,000,000 and 16,000,000,000 byte disposable disks. Both source
pairs matched the prior compact build by cmp. The [checks](compare.txt)
include strict kit checksums, sgdisk verification and the 64 MiB ESP at
offset 1 MiB. BOOTX64.EFI matched the standalone executable. See the
[PC99 tests](pc99.jsonl.gz) for optical, port, USB and nameserver
tamper checks, [Arm tests](arm.jsonl.gz) for QEMU virt and
[paired rehearsal](rehearse.jsonl.gz) for service IPC. The
[SD test](sd.json) used an emulated Pi 4 to read the Pi 5 payload
and refuse execution. No physical board ran.

Resizing changes GPT identities and the receipt contains elapsed time.
Neither new manifest is enrolled. The EFI [installer](unreviewed-install.json)
and [verifier](unreviewed-verify.json) refused the retry manifest even
when supplied its own digest. Both also refused a private copy of the
enrolled kit with the first compressed PC99 byte zeroed
([install](damaged-install.json), [verify](damaged-verify.json)).
Keep the original kit intact. Never pass a device to these tests.

## Storage regression

The [lost acknowledgement scenario](../../dec27/replica-lost-ack/)
ran separately on local Linux with nbdkit 1.46.2. The previous
Make fragment hash changed for other targets. The four C and Rust
[source hashes](nbd.sha256) still match. Unpacked dependencies needed
C_INCLUDE_PATH for system headers ([CPATH failed](nbd-first.gz)),
LIBRARY_PATH and LD_LIBRARY_PATH for libnbd, PATH for nbdkit and
NBD_FILE_PLUGIN and NBD_DELAY_FILTER pointing at the packaged shared
objects ([missing delay filter](nbd-second.gz)).

    timeout -k 10 240 taskset -c 20-27 make GUEST_OS=none BUILD_TMP_DIR="$(mktemp -d)" test-epoch-replica test-epoch-identity test-epoch-owner test-epoch-lost-ack

[All four targets passed](nbd.gz). In both roles a remote write
was visible while the local sector remained unchanged. Retained and
fresh clients, provider restart and ownership advance were denied.
This covers provider loss on one running host.

## Migration regression

Following the [three-pair replay commands](../receiver-block2/),
the [candidate](replay-candidate.gz) returned zero and the
[control](replay-control.gz) returned 2 on the application deadline.
Both reports matched their original series.json after jq -S formatting.
The [older series](replay-net36.gz) also passed with
`make GUEST_OS=none qualification-check-live-net36`.

## EFI and management

Only use disposable QEMU targets in a private lab. Use the original
[compact inventory](../../dec27/integration/kit.sha256) and
[EFI commands](../../dec27/integration/#exact-efi-enrollment). For
the earlier profile follow the [v0.9.0 procedure](../../dec26/efi-management/).
The previous v0.9.0 writer was reused for the SSH checks. Its original
installation, cold readback and injection results remain in that report.
These are diagnostic kits. No cluster installation, physical write,
power loss test, Pi 5 execution or physical HP console is demonstrated.

The compact [writer](install.json) completed in 733.408 s. Its
[events](install.jsonl.gz) include aborted copies, lost flushes,
retry refusal and complete readback on the disposable targets. The
[cold verifier](verify.json) completed in 289.988 s. Both PC99 and
Pi disk identities matched after VM restart. The [verifier events](verify.jsonl.gz)
show transport and ambiguous target refusal and detection of header,
gap and tail changes. Writer and verifier times measure the whole
fault suite, including emulation and validation.

For compact use the installation evidence directory from the enrolled
kit and the matching Arm inputs from the paired build. Use a fresh
private MGMT_RESULT directory for each profile. For release09 use the
corresponding older writer and Arm inputs. The operator needs the
[management dependencies](../../dec21/management/).

```sh
export MGMT_PROFILE=compact MGMT_WRITER="$install_dir/install.img"
export MGMT_ARM="$build/pair/arm" MGMT_RESULT="$lab/compact"
timeout -k 20 710 make qualification-management
```

## Ownership and guest packet evidence

The [etcd 3.5.16 test](retire.gz) rejected a recreated validation key
with identical bytes. The original revision check and all 14 live_fence
fixtures passed, including quarantine after arbiter loss. Follow the
[validator commands](../../dec27/validator-retirement/) with the private
loopback quorum. See the prior [both-order disk injections](../../dec26/quarantine/)
for the guest and external services. The operator and Linux test host
remain trusted. The new quorum test did not boot those guests again.

The same log records two passing FreeBSD echo capture tests with
`cargo test -p xtask --locked --offline --test freebsd_echo`. The live
recorder was ignored. The [five cold boots](../../dec27/freebsd-icmp/)
bound one missing request to before net0. The precise internal drop
point is unknown. This is separate from the [Buildroot relay
admission failure](../../dec27/live-election-contact/).

The two management tests passed in 132.89 s for
[compact](compact.log.gz) and 137.54 s for [release09](release09.log.gz).
The [compact identities](compact.json) and [release identities](release09.json)
bind the writers and disks. The [compact roles](roles-compact.json)
and [release roles](roles-release09.json) show UID 0 inside the
dedicated management VM for installer and runtime on both architectures.
Replay, reverse forwarding, revoked keys, wrong keys and wrong host
pins were refused. In the rotation stress test the watcher reported
2,097,152 lost bytes, stopped on missing pin and resumed from the
last frame. Normal role snapshots did not rotate. No keys, full
console streams, automatic writers or media are included.

## Local regression

[Host](host.gz), [management unit](unit.gz), [policy](policy.gz)
and formatting passed. The [Rust suite](xtask.gz) passed 679 tests
with 69 ignored. The [gate excerpts](gate.txt) record 27 Arm,
10 x86-64 and 10 RISC-V QEMU passes including two-guest VNET
reconciliation. The gate exited zero. Use the pinned SDL consumer
from the [join experiment](../../dec26/cm5-join/) and adjust CPU
affinity for the lab host.

    cargo fmt -p xtask -- --check
    taskset -c 20-27 cargo test --locked --offline -p xtask
    taskset -c 20-27 make test-host BUILD_TMP_DIR="$(mktemp -d)"
    taskset -c 20-27 make GUEST_OS=none policy-check
    timeout -k 30 2000 taskset -c 0-15 make gate

These are local results. On the [parent hosted job](https://github.com/jordanhubbard/agentos/actions/runs/52281148432/job/161682870851)
three archive.freebsd.org connections timed out. The fallback
Buildroot probes passed. Hosted FreeBSD staging remains open in #528.
