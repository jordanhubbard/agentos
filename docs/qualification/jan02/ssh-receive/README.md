# Recover a private SSH setup disk on Linux

Use the [export procedure](../ssh-transfer/) and keep the original
enrollment on the trusted builder. Obtain the compressed SHA-256 from
the exporter and the raw SHA-256 and exact setup_bytes from the reviewed
menu result over an authenticated channel. Keep them together with the
selected role. A control disk permits unauthenticated Pi UART commands.
The receiver checks the selected bytes and cannot infer cable safety,
enrollment freshness or the identity of a USB drive.

Build the standalone receiver from trusted source with
`make GUEST_OS=none media-unpack`. On compatible Linux the resulting
_build/tools/agentos-media can run without a checkout. Authenticate it
independently before execution. Use private storage and confidential
transport for ssh-setup.raw.zst. The disk contains a host credential.
Allow space for one extra compressed copy plus the expanded image.

Set RECEIVER to the absolute path of the trusted binary. In a private
directory containing the transfer, set BYTES, PACKED and RAW to the
three trusted values. Digests must be lowercase hex.

```sh
set -eu
umask 077
mkdir -m700 recovered
"$RECEIVER" --setup-bytes "$BYTES" unpack-ssh ssh-setup.raw.zst \
    "$PACKED" "$RAW" "$PWD/recovered/ssh-setup.raw"
```

The [reader](../../../../xtask/src/media_transfer/ssh.rs) copies one
bounded regular file without following a final symlink. It checks the
packed hash, declared frame size, 8 MiB window limit, actual output
length and end of frame. The [publication code](../../../../xtask/src/media_transfer.rs)
syncs and hashes the temporary raw disk before installing the final
name without replacement. An error syncing the directory can occur
after publication. On failure do not use leftover files. Handle any
partial copies as sensitive. This assumes trusted parent directories
and a trusted local account. It neither writes devices nor qualifies
power-loss durability.

## Repeat with disposable QEMU disks

Build both [profiles](../ssh-transfer/) and keep the original reviewed
receipts and separate enrollment. Compare each recovered file to the
original with cmp. Follow the [USB prerequisites](../ssh-usb-chain/),
including matching board-specific PI_READER, operator and host pins,
USB_KERNEL, USB_MODULE and both target sizes and hashes. Set SSH_SETUP_RAW
to the recovered absolute filename, SSH_SETUP_SHA256 to RAW and SETUP_BYTES
to BYTES. Leave MGMT_RESULT unset for the outer USB Make targets.

```sh
make GUEST_OS=none test-media-unpack
# diagnostic on the original host
taskset -c 0-7 make GUEST_OS=none test-ssh-usb-install
# separately with the UART-control profile and corresponding inputs
taskset -c 8-15 make GUEST_OS=none test-control-usb-install
make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
```

## Measured results

[Criteria](criteria.txt) and [host versions and tool hash](versions).
The two exports reproduced the previously recorded packed digests.
Both recoveries matched the original setup images byte-for-byte and
created mode 0600 files. Builder and receiver used different directories
on one host. These test capacities do not identify physical drives.

| Profile | Bytes | Monitored step | QEMU checks | Debug |
|---|---:|---:|---|---|
| [Diagnostic](diagnostic/receive.json) | 4294967808 | [46.818 s](diagnostic/result.json) | [USB](diagnostic/results.jsonl), [targets](diagnostic/targets.json) | [SSH](diagnostic/debug.json) |
| [UART control](uart-control/receive.json) | 201327104 | [44.607 s](uart-control/result.json) | [USB](uart-control/results.jsonl), [targets](uart-control/targets.json) | [SSH](uart-control/debug.json) |

Both copies passed read-only verification. Altering the last byte on
separate copies caused a SHA-256 mismatch in [diagnostic](diagnostic/readback-damaged.log.gz)
and [control](uart-control/readback-damaged.log.gz). The unchanged copies
booted for monitored installation and separately for debug with zero
writable disks. The PC outputs booted twice each. The Arm virt reader
checked the Pi payloads without executing them. Timings cover the recorded
monitored step only. No real USB hardware, installed SSH service or
multi-host transfer was tested.

The [CLI suite](unpack.gz) and [host checks](host.log.gz) passed.
The tests include an extra empty frame with an updated archive pin.
Its decoded bytes would match, so frame boundary validation matters.
