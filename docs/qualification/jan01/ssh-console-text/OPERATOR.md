# Read a console over pinned management SSH

Use the [enrollment and status checks](../ssh-access/OPERATOR.md) first.
On a Linux workstation with the operator key and independently verified
host.pub digest, run the following for an already active USB collector.
Replace slot 1 and AOS-LAB with the verified slot and serial number.
Omit all three USB arguments for the default collector.

    tool=$PWD/_build/tools/agentos-ssh
    keys=$SSH_MENU_OUT/current
    "$tool" "$keys" "$HOST_PIN" text --usb 1 AOS-LAB

The first line shows collector ID, first available byte in the reply,
next offset and skipped byte count, in decimal for all counts. On the
initial call skipped counts bytes discarded since collection began.
On subsequent calls it counts missing bytes since the requested offset.
A nonzero value means the record has a gap. Use the collector and next
values from the last successful read for the same device.

    "$tool" "$keys" "$HOST_PIN" text --usb 1 AOS-LAB "$collector" "$next"

Row addresses are hexadecimal absolute byte offsets. Rows break after
LF or at 64 input bytes. Backslash becomes `\\`. Every nonprintable
or non-ASCII byte becomes `\xHH`, including CR, LF and ESC. A header
alone means no new data. Ignore partial output on failure. Check the
exit status before advancing. If a collector restarts, identify it and
the device again and request a fresh initial frame.

Use text for serial diagnostics. A binary framebuffer will be verbose.
Use capture redirected to a private file for original bytes. Treat
console contents as sensitive and untrusted even when escaped. The
command does not send input to the target. Its credential still grants
administrator privileges on the separate Linux manager.
