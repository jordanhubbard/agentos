# Transfer the fitted SSH setup disk privately

Use this after a successful [local HP keys](../ssh-local-keys/), [diagnostic](../../jan01/ssh-menu/) or
[Pi UART control](../../jan01/control-menu/) menu build on trusted
Linux. The resulting file contains the x86 UEFI manager's private
host credential and the two embedded disk payloads. **Keep it private.**
Compression provides no confidentiality. Retain the operator key,
trusted host pin and enrollment evidence separately. The exporter
opens only result.json and ssh-setup.raw in the original directory.
Never copy the entire enrollment to the preparation host.

Review result.json, disk sizes, installer path, host identity and the
selected profile on the builder. Retain its SHA-256 at review time.
For option 4 or i4 use diagnostic. For option 5 or i5 explicitly use
uart-control. That profile exposes unauthenticated Pi control on the
debug cable and requires an isolated connector.
For option 7 or i7 use local-keys. The PC requires F10 then F6 locally.
An SSH login cannot enter these keys through the display relay.

```sh
set -eu
umask 077
export MENU_DIR="$SSH_MENU_OUT"
export MENU_SHA256=$(sha256sum <"$MENU_DIR/result.json" | cut -d' ' -f1)
export SSH_MENU_PROFILE=diagnostic
export SSH_TRANSFER_OUT="$(mktemp -d)/ssh-setup.raw.zst"
make GUEST_OS=none export-ssh-menu-transfer
```

Use the original absolute menu path. The output must be new in an
owner-only directory. The [exporter](../../../../xtask/src/media_transfer/ssh.rs)
checks the receipt and profile, streams the disk from a bounded regular
file and checks the decompressed size and SHA-256 before publishing.
The last output line gives the compressed digest. Authenticate that
line and the original receipt's sha256 and setup_bytes independently.
A trusted builder and private parent paths are required. This does
not verify a dishonest receipt, current enrollment or power-loss durability.

On a trusted Linux preparation host use the [checked receiver](../ssh-receive/)
with the two authenticated digests and capacity. It verifies a private
snapshot before decoding and publishes only after checking the raw file.
Discard a failed transfer. Never use these commands with device paths.
Rotating credentials requires replacing prior media and retiring every
old copy. The installed targets do not acquire SSH from the manager.

## Rehearsal

For a byte comparison on the builder, run the receiver in
the export directory and compare the two regular files with cmp.
Use the [original environment](../ssh-menu-verify/OPERATOR.md) with
the current enrollment, both target sizes and hashes from its provision
receipt, and the matching PI_READER. Set SSH_SETUP_RAW to the decoded
file, SSH_SETUP_SHA256 to RAW and SETUP_BYTES to BYTES. Use a fresh
MGMT_RESULT for each rehearsal.

```sh
# diagnostic
make GUEST_OS=none test-installer-ssh-menu-targets
# uart-control with its separate enrollment and reader
make GUEST_OS=none test-pi-control-menu-targets
# local-keys with the ordinary Pi reader
make GUEST_OS=none test-ssh-local-keys-targets
```

## Results

[Criteria](criteria.txt) and [versions](versions). The builder and receiver
were separate directories on one Linux host. Both ordinary zstd decodes
matched the source with cmp. Mode was 0600 for both archives and decoded
files. These are synthetic capacities. No credentials or media are included.

| Profile | Raw bytes | Compressed bytes | Monitored installation | Target checks |
|---|---:|---:|---|---|
| [Diagnostic](diagnostic.check) | 4294967808 | 29655932 | [passed](boot.gz) on CPUs 0–7 | [PC and Pi](rehearsal/targets.json) |
| [UART control](uart-control.check) | 201327104 | 30093705 | [passed](control.gz) on CPUs 8–15 | [PC and Pi](control/targets.json) |

The [diagnostic](rehearsal/SHA256SUMS) and [control](control/SHA256SUMS)
manager hashes match the decoded files. The [first](rehearsal/result.json)
and [second](control/result.json) runs used the fitted SSH path. The
received_media flag describes the separate persistent keyboard scenario.
PC99 booted via both QEMU paths in each test. Arm virt verified the
Pi payload as data. No physical Pi execution, installed SSH, cluster
placement or second host was demonstrated.

Both cross-profile attempts ([diagnostic requested](reject-diagnostic.gz),
[control requested](reject-uart-control.gz)) returned Make exit 2 and
left no output. [Host tests](host.gz) passed, including the menu kit
tests for wrong pins, profiles, sizes, symlinks, digest substitution,
private mode and refusing to overwrite a destination.
