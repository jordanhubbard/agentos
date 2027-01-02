# Prepare and verify diagnostic media on Linux

Authenticate the archive hash independently before extracting this kit in
a fresh private directory. Keep all tools together under a trusted parent.
Use x86-64 Linux with procfs, sysfs, libgcc, glibc, libcrypto.so.3, GNU
tar and sha256sum. Run sha256sum --strict -c SHA256SUMS inside the kit
before use. No checkout or compiler is required. Never install setuid.

## Recover the three keyboard images

Obtain the private transfer directory and its trusted media.json digest,
exact setup, PC and Pi byte counts from the reviewed keyboard menu result.
Set TRANSFER, PIN, SETUP_BYTES, PC_BYTES and PI_BYTES accordingly. Allow
room for all three files plus temporary copies. Use trusted local storage.

```sh
set -eu
umask 077
out=$(mktemp -d)
./agentos-media --setup-bytes "$SETUP_BYTES" verify "$TRANSFER" "$PIN" "$PC_BYTES" "$PI_BYTES"
for role in pc99 pi5b setup; do
  ./agentos-media --setup-bytes "$SETUP_BYTES" unpack "$TRANSFER" "$PIN" "$PC_BYTES" "$PI_BYTES" "$role" "$out/$role.raw"
done
```

Keep the verified raw SHA-256 values for each role. For a separately
enrolled SSH setup disk use the compressed file, trusted packed and raw
SHA-256 values and setup size from that enrollment instead. Keep this
disk confidential. It holds the manager host key. Never transfer operator
credentials with it. The enrollment's target hashes must accompany it.

```sh
./agentos-media --setup-bytes "$SETUP_BYTES" unpack-ssh "$PACKED_FILE" "$PACKED_SHA" "$SETUP_SHA" "$out/ssh-setup.raw"
```

## Read back three already prepared disks

There is no disk writer in this kit. Physical operations require separate
approval. Use only authorized disks on an isolated preparation host with
automount and competing writers disabled. For initial capacity planning
follow INVENTORY.md. After writing and reconnecting, identify all three
whole USB drives again by physical markings and adapter. Device names can
change. Set PC_DEVICE, PI_DEVICE and SETUP_DEVICE to current /dev/sdX paths.
Supply the three independently verified raw SHA-256 values in the same
order. Keep receipts private.

```sh
./agentos-media-plan --verify "$PC_DEVICE" "$PI_DEVICE" "$SETUP_DEVICE" \
  "$PC_SHA" "$PI_SHA" "$SETUP_SHA"
```

Require exit zero, verified=true and the expected identities and pins.
Verify accepts write-protected media. Each disk is read sequentially under
an exclusive read-only open and checked against its current sequence,
capacity and USB serial. Matching scans bracket the three hashes. These
observations cannot rule out changes between reads or card swaps behind
one adapter. A match neither proves boot nor grants permission to write.
