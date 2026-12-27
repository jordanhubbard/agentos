# Export a management console snapshot over SSH

[Issue 543](https://github.com/jordanhubbard/agentos/issues/543) ·
[Acceptance criteria](criteria.txt) · [Collector](../management-capture/) ·
[Trust model](../../../TCB.md#dedicated-management-guest)

## Operation

After [starting one role](../../dec21/management/#operate-a-single-role)
use the same pinned host key, port and identity. This works with the
dedicated Linux manager for installer, runtime, arm-installer and
arm-runtime. The fence lab does not include the helper. It requires
no SSH listener or credentials on a diagnostic disk.

```sh
umask 077
out=$(mktemp -d "$work/console.XXXXXXXX") || exit 1
timeout -k 2 15 ssh -T -F /dev/null -o BatchMode=yes -o ConnectTimeout=3 \
  -o IdentitiesOnly=yes -o IdentityAgent=none -o StrictHostKeyChecking=yes \
  -o GlobalKnownHostsFile=/dev/null -o UserKnownHostsFile="$work/known_hosts" \
  -i "${MGMT_PUB%.pub}" -p "$MGMT_PORT" root@127.0.0.1 aos-capture \
  >"$out/partial" || exit 1
mv "$out/partial" "$out/snapshot"
head -n 1 "$out/snapshot" | jq -e .
tail -n +2 "$out/snapshot" | od -An -tx1
```

Treat nonzero SSH exit, incomplete output or invalid framing as a
failed capture. Discard the partial file and retry. Never send raw
data to a terminal or execute it. Store the role and expected host key
with the file in a protected location. Export before stopping the VM.

The first line is a JSON object terminated by one LF. The remaining
bytes are opaque. Require schema 1 and exactly length payload bytes
(0 through 2097152). The boot_id is the Linux manager's boot UUID.
The nested capture object contains rotations, target_start and
discarded_bytes in the [collector format](../management-capture/).
The first byte has offset discarded_bytes. The exclusive end is
discarded_bytes plus length. Keep integer precision. When comparing
two successful snapshots from the same trusted manager and boot, a
new starting offset beyond the earlier end indicates a gap. A target
restart or cable disconnect does not necessarily change the boot ID.
The counters cannot measure data lost upstream or prove target identity.

[The reader](../../../../tools/management/capture.c) holds the published
report open and checks its canonical encoding. It reads the previous
segment when required and exactly the current length observed before
copying. The collector only appends within a segment. It unlinks the
report before renaming files and publishes a new inode after rotation.
Holding the old inode open prevents reuse during the final identity
check. A rotation after that check leaves the private copy intact.
The command makes at most eight attempts with 10 ms sleeps and never
waits for the stream to become idle. It can fail under sustained load.
It buffers at most 2 MiB of console data per invocation. No console
bytes are emitted until the checks pass. Transport failures can still
truncate a reply. A privileged administrator can forge the records.

## Reproduce

Use the [management prerequisites](../../dec21/management/) and
[release09 private writer](../efi-management/). Set MGMT_DEPS,
MGMT_ARM and MGMT_WRITER as described there. Run on an isolated
Linux x86-64 host with KVM. The writer must only see disposable QEMU
files. The result directory must be new. Keep host keys, enrollment
material and unfiltered consoles private.

    cargo test --locked --offline -p xtask --test management --bin agentos-management
    make test-host
    lab=$(mktemp -d)
    MGMT_RESULT="$lab/full" MGMT_PROFILE=release09 make qualification-management
    jq -e '.passed and .scratch_removed' "$lab/full/result.json"

## Observations

[Component tests](unit.log.gz) passed the sealed boot snapshot,
writer admission and enrollment checks. [Host regression](host.log.gz)
passed using REMOTEOS_SDL_BIN matching the
[recorded digest](../cm5-join/remoteos-sdl.digest).
The [KVM run](full.log.gz) then ran the two ignored scenarios in
129.49 seconds on one shared Linux host. The operator retrieved the
header and binary body in a single non-PTY SSH command. The harness
checked the boot ID separately through procfs. It also compared the
entire retained suffix with deterministic input from a Unix socket
through the management VM's virtio console.

|Bytes supplied|Retained bytes|Discarded bytes|
|---:|---:|---:|
|0|0|0|
|1048576|1048576|0|
|1048577|1048577|0|
|2097152|2097152|0|
|3145901|1048749|2097152|

The sender reconnected after byte 1048577. Removing the previous
segment, removing the report, oversizing the current file, shortening
the previous file, corrupting the report and substituting a symlink
all produced nonzero exit and empty stdout. The restored files
yielded the exact original bytes. Publication failure still powered
down management and reenrollment denied the old key. The transfer
checks at these boundaries do not force every possible rotation race.

[Role receipts](stages.json) omit the SSH identity and port. Each
snapshot began with the console bytes already checked by the role.
The wrong key, wrong host pin, forwarding, removed key and enrollment
replay controls all passed. [Whole-disk results](result.json) matched
the [prior rehearsal](../management-capture/full.json) and confirmed
scratch removal.

|Role|Snapshot bytes|Target observation|
|---|---:|---|
|arm-installer|578|Pi 5B diagnostic disk readback under AAVMF|
|arm-runtime|3077|Separate Arm virt image with node control UART|
|installer|541|PC99 diagnostic disk readback under OVMF|
|runtime|10253|Cold PC99 survivor and root-task checks|

No real UART, physical firmware, post-install network, power-loss
durability or target SSH server was tested. The SSH administrator
remained on the separate management VM. No target OS code changed.

## Block isolation regression

The [hosted base-branch job](https://github.com/jordanhubbard/agentos/actions/runs/52001058757/job/160805670870)
timed out in the block isolation step after 30 minutes. Its FreeBSD
DVD download was at 0.3%. The [local run](block.log.gz) supplied
the SHA-256 checked FreeBSD 15.0 AArch64 DVD through the existing
override. All four Buildroot and four FreeBSD probes reported the
expected VMM data fault under QEMU. This result covers the injected
mapping faults. The hosted transfer remains a separate concern under
[issue 528](https://github.com/jordanhubbard/agentos/issues/528).

    export AGENTOS_FREEBSD_IMAGE="$HOME/.cache/agentos/isos/FreeBSD-15.0-RELEASE-arm64-aarch64-dvd1.iso"
    timeout -k 15 1700 taskset -c 16-27 make test-block-isolation QEMU_TEST_TIMEOUT=120
