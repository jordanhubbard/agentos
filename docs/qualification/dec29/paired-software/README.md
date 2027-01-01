# Paired diagnostic media and management regression

[Issue 780](https://github.com/jordanhubbard/agentos/issues/780) ·
[Toolchain and inputs](versions) · [Trust boundaries](../../../TCB.md) ·
[Prior enrollment](../../dec28/compact-rebuild/)

## Source and scope

Merge 44eb775c4e1066a433f7120a3425e906b62875f4 combines #779
and #778. Its tree is 9b300b6e33bd309b5ba1523ce43425bd2c0f8f0d.
The [snapshot](heads.tsv) has PR number, head commit, branch and
base branch for 237 open heads after v0.9.0. All were ancestors
of the merge. This checks history only. It cannot show that every
change survived later edits. No preservation branch was closed.
The only subsequent code delta is the Linux management test in
e3712e163372e5033eb8aa7cbfb5bc9c2152a375. The OS gate used a separate
clean clone of the merge. Builds ran concurrently on a shared Linux
machine. Times describe this lab.

    while read -r number oid branch base; do
      git merge-base --is-ancestor "$oid" 44eb775c4 || exit 1
    done < docs/qualification/dec29/paired-software/heads.tsv
    git diff --stat 44eb775c4 e3712e163

## QEMU management

The [harness](../../../../xtask/tests/management.rs) opened Arm port
files with fs::copy. A FIFO could block before the first VM even though
the eventual copy would refuse nonregular files. The old PC path also
checked system OVMF files then let QEMU reopen them by name.

The harness now opens one descriptor per input, uses nonblocking
open, rejects final symlinks for writer and Arm data, checks type and
size, and copies at most the observed length plus one byte into a new
private file. It resolves package firmware links before opening and
checks the staged bytes against existing pins. QEMU reads those same
copies. Limits are 64 MiB per firmware or writer and 96 MiB per Arm
input. Regular file I/O can still stall. This test depends on a
trusted host, private scratch, local tools and accessible package paths.

* The first [before](before.gz) and [after](after.gz) full Make probes
  both timed out at 10 seconds (124). The [patched result](after.json)
  had already refused the FIFO. The other test was still running.
* Running only management on the old source left an [incomplete
  result](waiting.json) until a writer opened the FIFO at three
  seconds. The [old copy](old.gz) then refused it. The [patched
  run](isolated.gz) exited 101 in 0.19 seconds of test time with
  [invalid input](isolated.json), with no writer. The [normal timeout
  rerun](bad-full.gz) exited 2 as expected and re-enrollment passed.
* [Three component checks](inputs.gz) and [both full tests](mgmt.gz)
  passed on valid inputs. All [four roles](roles.json) reached UID 0
  in the dedicated Linux management VM. Wrong keys, host key
  mismatches, reverse forwarding and replay were denied. Revocation
  succeeded. The [disk pins](management.json) match the paired images.
  This used the previous compact writer identified in [versions](versions)
  and the freshly built Arm port files. SSH uses loopback and a
  host-supplied console. No key material or shell transcripts are needed
  to replay the evidence.

## Build and test

Use the [media prerequisites](../../dec28/compact-rebuild/#reproduction)
and [management dependencies](../../dec21/management/). Use local private
storage, the four-board SDK and checked-out submodules. Keep the
[CM5 tools](../cm5-native-publication/) and guest assets available.
Set build to the printed boot-kit evidence directory and install_dir
to the successful EFI writer evidence directory. Run from repository root.

    umask 077
    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true SEL4_SDK="$MICROKIT_SDK"
    make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
    timeout -k 10 3600 taskset -c 24-31 make gate QEMU_TEST_TIMEOUT=300
    make GUEST_OS=none qualification-trace-retained-burst-replay qualification-trace-yield-words-replay qualification-trace-bounded-replay
    make -j4 GUEST_OS=none qualification-cm5-tile-reply qualification-cm5-native-staging qualification-cm5-native-services QEMU_TEST_TIMEOUT=300 CM5_LAB="$(mktemp -d)"
    make -j4 GUEST_OS=none qualification-cm5-native-auth CM5_LAB="$(mktemp -d)"
    timeout -k 10 1800 make GUEST_OS=none qualification-compact-kit
    export BOOT_KIT="$build/boot-kit"
    export BOOT_KIT_SHA256=18b79f73d8693d388d16e5cad86e24da93e0e5123a44e7427e8cf07041890ee0
    (cd "$BOOT_KIT" && echo "$BOOT_KIT_SHA256  SHA256SUMS" | sha256sum -c - && sha256sum --strict -c SHA256SUMS)
    AOS_SD_DTB="$build/pair/arm/raspi4b.dtb" BOOT_KIT_EXPORT=sd make GUEST_OS=none qualification-rehearse
    make GUEST_OS=none qualification-efi-install
    make GUEST_OS=none qualification-efi-verify
    unset BOOT_KIT_SHA256
    lab=$(mktemp -d)
    export MGMT_PROFILE=compact MGMT_WRITER="$install_dir/install.img" MGMT_ARM="$build/pair/arm"
    cargo test --offline -p xtask --test management
    MGMT_RESULT="$lab/good" make GUEST_OS=none qualification-management
    mkdir "$lab/bad" && mkfifo "$lab/bad/port.raw"
    MGMT_RESULT="$lab/refusal" MGMT_ARM="$lab/bad" timeout -k 3 10 cargo test --offline -p xtask --test management -- --ignored --exact management
    MGMT_RESULT="$lab/full" MGMT_ARM="$lab/bad" make GUEST_OS=none qualification-management

The last two commands deliberately fail. Check the error and exit
code individually. Warm the test binary before the short timeout.
For the old-source experiment open the FIFO from a second terminal
using a bounded writer after observing the pending result.

## Evidence ledger

[Initial host](host.gz) and [final host](host-final.gz) both passed
with 660 xtask tests and 144 ignored. [Trace replay](trace.gz) includes
an intentional endowment refusal. The [cost gate](../trace-retained-burst/)
remains open. [Native fault tests](native.gz) passed all ten cases
including overlap, late corruption, denied staging access and service
checks. Corresponding serial logs use the reply, stage and service prefixes.

The [kit](kit.json) completed in 236.456 s. The [export](sd.json)
completed in 86.142 s. Both raw disks passed [independent checks](raw.verify)
with sha256sum and sgdisk -v on PC99 and sfdisk --verify on Pi.
QEMU raspi4b read the matching Pi 5B payload, refused execution
and recorded zero writes. Do not connect clones with repeated disk
GUIDs as independent machine identities. These are private diagnostic
images. No physical installation, USB serial route, Pi 5 boot, power
loss recovery or independent host isolation was tested.

The [membership test](membership.json) took 88.197 s, denied cloning and
completed two restarts. The [guest I/O test](guest.json) took 142.830 s.
Normal creation and lost create reply both denied a busy slot and
released it. These tests use the exported kit as input for the PC
and separate [checked](media-inputs) Arm virt archives with a local
three-voter etcd quorum. Follow the [installed setup](../../runbook.md#rehearse-disk-membership-gateway-rotation-and-cold-recovery).
Set media to the directory containing both archives.

    export ARMVIRT_BOOT_DIR="$media/armvirt-zpq2Mm"
    make GUEST_OS=none qualification-installed-compact
    export ARMVIRT_BOOT_DIR="$media/armvirt-managed-NBWfvm"
    make GUEST_OS=none qualification-installed-compact-guest-io
    make GUEST_OS=none qualification-compact-publication

The [publication suite](publication.gz) passed both interruption cases
in 267.94 s. The [before](before-release-damage.json) and
[after](after-release-damage.json) damage tests deliberately failed
disk validation. Both [intact](before-release.json)
[restarts](after-release.json) passed.

The QEMU [EFI writer](efi.json) and [verifier](verify.json) passed in
779.681 and 438.919 s respectively. The rebuilt install.img compared
byte for byte equal to the management input with cmp. See
[hashes](firmware.sha256) and [writer](efi-events.gz) and
[verifier](verify-events.gz) events. Virtual blank disks and injected
interruptions cannot establish physical durability.

The [gate](gate.gz) exited zero with 47 board PASS records, 27 Arm
virt, 10 RISC-V virt and 10 x86 generic. It includes two-guest VNET
routing and reconciliation. [Authenticated native runs](auth.gz) used
six emulated Arm boards per case. Each credited 144 tiles. Normal,
loss, requests and padding executed 144. [Lost acknowledgment](auth-unacked.json)
required 145 executions. Do not assume exactly-once execution or infer
VideoCore or DMA containment.

## Planned live migration on separate emulated Arm boards

The installed guest I/O tests above do not migrate guests. For this
separate Buildroot lab follow the [storage and management setup](../../dec24/live-fence/#reproduce).
The source and destination are on the same Linux host. The host,
management VMs, local files, storage and network gateways, QEMU and
control channels are trusted. The transfer moves guest state and
storage within a specific compatible machine profile. No heterogeneous
ISA handoff, physical fencing, uninterrupted service or crash recovery
is established. A sample showing zero backward clock steps gives no
bound on unsampled behavior.

| seven-net20 withdrawal order | Application s | Stop through dispatch upper s | Transfer s | Max guest clock gap s | Max disk gap s |
|---|---:|---:|---:|---:|---:|
| storage | 5.114695 | 2.634474 | 29.757502 | 0.990 | 5.929 |
| network | 4.716784 | 2.821455 | 25.970569 | 0.756 | 5.493 |
| storage | 3.861472 | 2.548717 | 27.033557 | 0.632 | 4.848 |

[Default profile results](default.json) and [replay](replay.gz) show
functional completion, zero sampled clock reversals, a 114,695 µs
application miss on trial one and no shortened context retry. The
series fails. Both the upper stop estimate and application interval
must be below five seconds. Transfer through reply must be below 60 s.
Setup is separate. Application time includes retries and network
response. These intervals overlap. Different results on the two
storage-first trials preclude attributing the miss to order alone.
An initial [incomplete archive](series.gz) omitted guest launch records.
Restoring those records allowed replay without changing the reader.

    cargo xtask fetch-guest --profile buildroot.toml
    for order in storage network storage
    do
      AOS_RECEIVER_CPU=1 AOS_LIVE_PERIOD=seven-net20 AOS_FP_TARGET_SCAN=planned-parallel AOS_FENCE_FIRST=$order timeout -k 10 1800 taskset -c 0-15 make qualification-live-fence BUILD_TMP_DIR="$(mktemp -d)"
    done

Run each trial even after a miss. For offline replay use the
[default archive](default.tar.gz). Management command events are omitted.
Keep each pair in order. This is a consistency check of trusted local
evidence and cannot establish authenticity.

    dir=$(mktemp -d)
    tar -xzf docs/qualification/dec29/paired-software/default.tar.gz -C "$dir"
    p="$dir/proof"
    FENCE_PAIRS="$p/t1 $p/t1/guest $p/t2 $p/t2/guest $p/t3 $p/t3/guest" make GUEST_OS=none qualification-check-live-fence

### Opt-in single-active-guest repeat

The [previously qualified profile](../../dec28/receiver-block2/)
uses live-100-share45 and seven-net20-guest56-blk2. It draws on
idle secondary guest capacity. Keep it opt-in and do not generalize
these timings to a multi-guest configuration. The three measurements
ran sequentially after the default trials. Publishing the preceding
documentation commit changed the revision recorded during the series
from e3712e163 to e91ec8b7e. No executable source changed. Both series
used the same shared machine. They are not a controlled comparison.

| Withdrawal order | Application s | Stop through dispatch upper s | Transfer s | Max guest clock gap s | Max disk gap s |
|---|---:|---:|---:|---:|---:|
| storage | 4.704467 | 2.488376 | 23.667771 | 1.161 | 4.623 |
| network | 4.587043 | 2.582543 | 23.802631 | 1.384 | 4.817 |
| storage | 4.356593 | 2.473607 | 27.165703 | 0.910 | 4.377 |

The [series](candidate-result.json) failed. All callbacks, dispatch
bounds and transfer times passed. None of the three runs exercised
a shortened floating-point context retry. A busy operation retry is
a different path. The [online verdict](online.gz) and [offline
replay](candidate-replay.gz) agree on [all three trials](candidate.json).
No sample was replaced. The failures do not establish a cause.

Use a fresh shell with the same toolchain and MGMT_DEPS. Clear any
other AOS overrides. The Linux host provided CPUs 0–31, KVM for
management and TCG for Arm. Use the same task affinity for reproduction.

    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
    export AOS_RESERVED_EVENTS=1 AOS_LIVE_BACKOFF=drain AOS_LIVE_HOLD=1
    export AOS_RECEIVER_CPU=1 AOS_LIVE_VCPU_PAIR=8,10 AOS_LIVE_RESUME_LOG=serial
    export AOS_FP_SOURCE_PERIOD=live-100-share45 AOS_LIVE_PERIOD=seven-net20-guest56-blk2
    cargo xtask fetch-guest --profile buildroot.toml
    timeout -k 10 3400 taskset -c 0-15 make qualification-live-fence-series BUILD_TMP_DIR="$(mktemp -d)"

For offline checks substitute [candidate.tar.gz](candidate.tar.gz)
in the default replay command. Fresh extraction of [each](default-archive.gz)
[archive](candidate-archive.gz) reproduced its own sorted JSON with
Make exit 2. [Issue 782](https://github.com/jordanhubbard/agentos/issues/782)
tracks the default timing and retry gap.
