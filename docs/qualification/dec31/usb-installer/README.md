# USB writer qualification on Linux in QEMU

[Writer and physical limitations](../../../../tools/media-writer/) ·
[Inputs](versions) · [Image receipt](media.json) ·
[Final results](usb4/results.jsonl) · [Cold rehearsal](usb4/rehearse.json)

The final run used eight separate Linux x86-64 KVM boots with QEMU xHCI
and private regular files. No network, host USB device or host disk was
passed through. The test initramfs belongs only in the disposable VM.
The guest ran the actual writer and received answers via a serial TTY.
Host comparisons verified both successful images and no changes to the
six refused or failed targets. Persistent QEMU block write errors caused
a body flush failure. Partial writes in other failure modes remain possible.

After the VM shut down, the host compressed the two returned drives,
checked them against the original provisioning receipt and exercised
the PC99 survivor and Pi firmware reader. The Pi payload did not execute.
The test does not cover true hardware, power loss, swaps, or USB serial
uniqueness. The host regression suite passed including 717 xtask library
tests, 195 ignored. No native OS code changed in this increment.

## Reproduce

Use [compact pair dependencies](../install-menu/) plus a matching Linux
kernel and compressed usb-storage module, built-in xHCI and SCSI disk,
cpio, OpenSSL development files, static libc, KVM, QEMU and zstd.
Set USB_KERNEL and USB_MODULE to the absolute files pinned in versions.
Set PAIR_INPUT to the private pair directory. Only the small fixture
images fit the test initramfs. BOOT_DISKS is the provision output folder
containing both raw files. Use a trusted checkout and trusted inputs.

    export PAIR_INPUT USB_KERNEL USB_MODULE
    printf '1\n69206016\n100663296\nBUILD\n' | make GUEST_OS=none install-media
    export BOOT_DISKS="$provision/boot-disks"
    make GUEST_OS=none test-media-writer
    # Set lab to the printed Evidence directory and provision to the original run.
    export BOOT_RECEIPT="$provision/result.json" BOOT_DISKS="$lab/recovered"
    export AOS_PC99_IPC=survive AOS_PC99_DISPLAY=1080p
    mkdir "$BOOT_DISKS"
    for b in pc99 pi5b; do
        zstd -q -3 --single-thread --check -o "$BOOT_DISKS/agentos-$b.raw.zst" "$lab/$b.raw"
    done
    /usr/bin/timeout -k 15 360 make GUEST_OS=none qualification-rehearse

## Preserved trials

- usb1 stopped at an initramfs unpacking error during digest testing.
  usb2 used 1536 MiB, host CPU and rootfstype=ramfs. All seven original
  checks and the first cold rehearsal passed. These changes were bundled.
- usb3 added disk sequence checks and a single injected write error.
  The writer reported success, so the required failure path was unproven.
- usb4 retained the sequence checks and injected persistent errors. All
  eight checks and the fresh cold rehearsal passed. Earlier failures remain.
  Each exit file is the Make exit status. Partial JSONL files contain only
  completed checks. Initial static OpenSSL linking was unavailable, so the
  VM uses the dynamically linked writer with its host library dependencies.
