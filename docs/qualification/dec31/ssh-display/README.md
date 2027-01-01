# Full HD snapshots via the management VM (#468)

The HP has no confirmed firmware console over USB. This exercises a
display-only alternative under QEMU. See [operator commands](../../runbook.md)
and the predeclared criteria, base revision and versions in this directory.

A trusted host obtains each completed 1920×1080 P6 via a separate QMP
connection. Only a salted, compressed packet enters the manager's existing
diagnostic stream. Reserve that stream for one display sender, without
UART traffic. The operator needs the sender's SHA-256 independently and
the expected pinned SSH manager boot ID. Reject gaps, stale pins, wrong
boots, malformed or oversized input and existing destinations. The 1 MiB
packet limit can exclude complex screens. Salt distinguishes identical
submissions. Neither pixels nor sender receipts prove target liveness.
The authorized shell has full manager root access. QMP remains on the
trusted host. No capture adapter, keyboard, general UART replacement,
physical persistence or hardware qualification is established.

## Reproduction

Use the [compact kit](../compact-media/), [inventory](../efi-console/)
and [management dependencies](../manager-history/). Export absolute
MGMT_DEPS, MGMT_ARM, MGMT_WRITER (compact install.img), MGMT_INVENTORY
(inventory.img) and MGMT_PC_PACK (boot-kit/agentos-pc99.raw.zst).
Keep disk paths private. The install test creates its own regular file.

```sh
umask 077
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true MGMT_PROFILE=compact
out=$(mktemp -d)
make GUEST_OS=none test-management-display
MGMT_RESULT="$out/view" make GUEST_OS=none qualification-management-display
MGMT_RESULT="$out/installed" make GUEST_OS=none qualification-management-display-install
make -j4 GUEST_OS=none test-host BUILD_TMP_DIR="$out/build-host"
cargo test --locked --offline -p xtask --bin agentos-console --test management
```

Extract a saved runtime screen offline using the trusted test manifest.

```sh
source=docs/qualification/dec31/ssh-display/installed
work=$(mktemp -d)
install -m600 "$source/runtime-0.frame" "$work/capture"
MGMT_ARCHIVE="$work/capture" MGMT_MANAGER=$(jq -r '.frames[2].received.boot_id' "$source/result.json") \
MGMT_DISPLAY_SHA256=$(jq -r '.frames[2].sent.packet_sha256' "$source/result.json") \
MGMT_PPM="$work/screen.ppm" make -s GUEST_OS=none management-extract-display
```

## Observations

Both runs used x86 q35 TCG without target serial, debugcon or networking.
Each phase used a fresh manager and two independent snapshots. All eight
SSH extractions matched the original files. The inventory run (view,
53.01 s) used 41,732-byte inventory packets. The writer run (installed,
53.49 s) captured EFI readback success with persistence explicitly
unverified (32,365 bytes each). The same 8,000,000,000-byte disk retained
its inode and full compact PC99 digest through a separate cold boot in
snapshot mode. Both runtime runs showed the PC99 striped progress marker
(53,441 bytes per packet). Firmware console text ends at handoff.

The .frame files, result.json and launcher arguments preserve both runs.
Pilot reused one capture twice per phase. Fresh replaced that shortcut.
Replay checks all eight final packets and rejects damaged archives.
Final passed 7 console and 13 management tests with 9 opt-in cases
skipped. Host passed 716 focused tests with 195 ignored.

The former management filter selected six tests sharing one output
directory (selection.gz). The generic target now selects exactly the
four-role and reenrollment tests. Run the specialized targets separately
with fresh MGMT_RESULT paths and the existing PC99_ADMIT_DISK fixture.
Concurrent runs used taskset CPUs 0–7 for qualification-management
(roles, passed), 8–15 for qualification-management-history (history,
passed), 16–23 for qualification-management-pc-reconcile (reconcile)
and 24–31 for view. Reconcile failed at 86.95 s. The eight-second SSH
wrapper returned 124 while deliberately discarding a submission reply.
The job outcome is unknown. No timing limit was increased.

A fresh run on the same CPUs (repeat, 87.64 s) failed at the same
command with the same timeout. Both results preserve the wrapper status
and both pc.qemu logs include TCG feature warnings. The helper's own
13-second alarm can outlast the test client's timeout. A timeout never
authorizes a second submission. The original [reconciliation
procedure](../pc-reconcile/) assigns CPUs 8–15. The two CPU sets
have different reported maximum frequencies (cpu-max-khz), which
does not establish why the deadline was missed.

A new isolated run on CPUs 8–15 (original, 108.51 s) passed under the
same eight-second SSH bound. The PC launch through inspection took
5,308,748 µs. Inspection recovered the retired 32-call job after its
reply was discarded. Duplicate submission was refused and the key
revoked. This establishes the scenario on that run only. Reliability
on CPUs 16–23 remains open. None of these trials modified the manager
initrd, target image or seL4 code. No new OS gate was run.
