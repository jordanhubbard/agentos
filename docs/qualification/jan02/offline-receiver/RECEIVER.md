# Receive separate keyboard or SSH media offline

For a private QEMU trial use the [offline prerequisites](../offline-keyboard/OFFLINE.md).
The builder runs make offline-receiver with the same KEYBOARD_ARCHIVE
and new PACKAGE directory. The resulting receiver.tar.gz contains the
decoder, hosted client source and its locked dependencies. No disk image
or enrollment is needed on the receiving host to build the client.
The builder still needs the pinned keyboard tar to obtain the decoder.
Keep the kit private. Authenticate it independently before extracting
into an empty private directory.

    set -eu
    umask 077
    make receiver-check
    receiver=$PWD
    bin="$receiver/target/native/release/agentos-prep"
    work=$(mktemp -d)
    mkdir "$work/kit"
    cp client/agentos-media "$work/kit/"
    cd "$work"

Use separate new private directories per delivery. Run just one of
the following procedures. Never forward host drives to the test VM.

## Fitted keyboard image

Use a trusted private transfer directory with exactly the four files
created by the builder. Authenticate MANIFEST_SHA256 independently.
Supply the three canonical decimal byte counts from the original
read-only USB inventory, in setup, PC, Pi order. Do not derive them
from the transferred manifest. The caller must still verify freshness,
drive identities and board assignment. Equal capacities cannot identify
a swapped device. The original two-argument CLI remains available for
previous packages and does not perform this independent comparison.

    cp -R "$TRANSFER_DIR" kit/transfer
    "$bin" --fitted kit "$MANIFEST_SHA256" "$SETUP_BYTES" "$PC99_BYTES" "$PI5B_BYTES"

Choose V to verify, or select an image and type EXTRACT after checking
the size and digest. The decoder checks the profile, layout and all three
payloads before publishing a selected file. An early cancellation does
not establish any of those checks. Allow space for the raw output.

For the automated setup extraction test on a trusted lab host, use
an absolute TRANSFER_DIR, a new RECEIVE_OUT and the inventory sizes.

    export TRANSFER_DIR SETUP_BYTES PC99_BYTES PI5B_BYTES RECEIVE_OUT
    export TRANSFER_SHA256="$MANIFEST_SHA256"
    make -C "$receiver" test-fitted-receiver

## Enrolled setup

Use a fresh work directory as above. Keep the compressed file, raw disk
and receipt private. Supply the independently authenticated packed and
raw digests and byte count from [the SSH builder](../ssh-received-boot/).
Keep operator keys separate. The image contains a host key and grants
full root on the disposable Linux manager to the enrolled operator.
The management shell can bypass installer policy.

    cp "$SSH_TRANSFER/ssh-setup.raw.zst" kit/
    "$bin" --ssh kit "$PACKED_SHA256" "$RAW_SHA256" "$SETUP_BYTES"

Only EXTRACT SSH confirms extraction. Check the explicit Prepared line,
mode 0600 and independent digest. Do not mistake cancellation for success.
Rebooting the image restores the embedded enrollment. This package
does not install runtime SSH on either diagnostic target.
