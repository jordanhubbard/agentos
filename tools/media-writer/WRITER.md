# Optional Linux setup writer

Keep this private archive separate from the read-only preparation tools.
Authenticate its outer SHA-256 independently before extracting into a
fresh private directory. Run sha256sum --strict -c SHA256SUMS there.
Use trusted x86-64 Linux with procfs, sysfs, libcrypto.so.3 and libzstd.so.1.
Never install setuid. To rebuild locally with development headers use

    cc -Wall -Wextra -Werror -O2 writer.c -o rebuilt -lcrypto -lzstd

This kit grants no authorization to modify hardware. Before a physical
operation, document and obtain approval for the exact command, USB path,
serial, disk sequence, capacity, intended role, whole-disk data loss,
backup and recovery plan. Retain an independent boot device. Use an
isolated host with automount disabled. Rule out mounts, holders and
other writers. Use only an all-zero whole removable USB disk with
512-byte logical sectors. Keep the adapter and medium together.

Recover setup.raw using the keyboard kit. Check its complete SHA-256
and byte count against the reviewed setup role. Recheck the current
device inventory separately. After explicit authorization only, use
the following template in a trusted administrative terminal.

    ./agentos-write /absolute/path/to/setup.raw TRUSTED_SETUP_SHA256 /dev/sdX

Review the path, USB serial, byte count and digest displayed on that
same terminal. Cancel with Enter on any discrepancy. Never automate
confirmation or paste multiple responses. A reader serial can describe
the adapter alone. Do not disconnect during the whole-disk write.

Require exit zero and full digest verification. After reconnecting,
inspect again and run the independent agentos-readback tool with the
current USB path, serial, disk sequence, capacity and trusted digest.
An immediate match cannot establish power-loss durability. On failure
leave the disk offline, preserve logs, boot from known-good media and
obtain separate approval before erasure or restoration. No resume.
Only QEMU diagnostic media have been tested.
