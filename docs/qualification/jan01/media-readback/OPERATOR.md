# Check a reconnected diagnostic disk on Linux

The separate agentos-readback binary accepts a named whole disk. It
cannot install media. Use a trusted Linux x86-64 workstation with
automount disabled and adequate read permission. Keep partitions
unmounted and other writers off the disk. Do not attach devices outside
the approved test environment. No physical test is authorized here.

Build with `make GUEST_OS=none media-readback` or use the verified
standalone build. Independently obtain the exact **raw disk** digest
and capacity for the intended role from the authenticated build record.
A compressed transfer digest or a digest taken from the disk under test
does not establish a match. Compare the approved serial with the USB
device itself. A reader's serial can stay the same across card changes.

For an already authorized connected disk set disk to its exact whole
device name such as /dev/sdX with X replaced by one lower-case letter.
Set bytes, serial and sha to the reviewed values. Read the current
kernel sequence **after** reconnection. Run each step separately.

    tool=$PWD/_build/tools/agentos-readback
    seq=$(cat "/sys/block/${disk##*/}/diskseq")
    "$tool" --inspect "$disk" "$seq" "$bytes"

Inspect reports the observed USB serial, capacity and sequence. Exit 0
indicates writable media. Exit 2 with the read-only label is acceptable
for this check only. Stop on any discrepancy. Keep the device connected
throughout the next command.

    "$tool" "$disk" "$serial" "$seq" "$bytes" "$sha"

Require exit 0 and a matching Verified read-only line. On failure keep
the disk offline and retain the result. Recheck the approved identity,
connections and original receipt before any retry. This command does
not erase or repair media. A matching read does not establish a boot,
hardware identity, absence of caches or power-loss persistence.
