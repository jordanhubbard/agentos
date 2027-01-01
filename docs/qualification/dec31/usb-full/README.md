# Full-size diagnostic media over SSH

[Criteria](criteria.txt) · [Scope and trust](../../../TCB.md) ·
[Input receipt](provision.json) · [Tools](versions) ·
[Operator instructions](../../../../tools/media-writer/) ·
[Independent Daemonarchy TUI SDK assessment on Arm](sdk/)

## Exercise the actual archives in QEMU

Use the [small lab prerequisites](../usb-ssh/), libzstd development files,
an x86-64 KVM host and private scratch space for both full logical disks
and cold copies. Export MGMT_DEPS, USB_MODULE and PAIR_INPUT as in that
lab. For these results the original compact pair was retained. Regenerating
a pair or the PC GPT may change hashes. Use the resulting trusted receipt.

    umask 077
    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
    printf '1\n8000000000\n16000000000\nBUILD\n' | make GUEST_OS=none install-media

Set provision to the printed evidence directory. Require passed=true.

    export BOOT_DISKS="$provision/boot-disks" BOOT_RECEIPT="$provision/result.json"
    export MGMT_RESULT="$(mktemp -d)/run"
    make GUEST_OS=none test-management-usb-full

Require success within the 3600 s test deadline and inspect result.json.
The remote writer gets 900 s per invocation. The original small test keeps
its 45 s per invocation and 420 s outer deadline. The compressed test
transfers 1,698,775 and 2,409,637 bytes over pinned SSH in this example.
Each Linux manager has 1 GiB of RAM. The roles pc-usb-full and pi-usb-full
create new regular files backing separate synthetic USB drives. No device
path from the host is accepted. The operator controls the entire manager.

A private snapshot of the compressed input must match the recorded size
and archive SHA-256. In the VM the writer receives --zstd and the raw
digest. A truncated transfer and substituting the archive digest must
both fail before the target prompt. Test missing PTY, incorrect serial
confirmation with whole-disk zero comparison, successful write with
readback and populated-disk refusal. After stopping each manager, hash
all returned bytes and compare every block against a streaming decode,
including exact EOF. Recompress the returned disks for cold rehearsal.
Boot the returned PC file under an overlay with the separate runtime
manager, test the old installer key against it, restart the PC with SSH
connected, then recheck the original disk hash.

Arm virt reads the Pi firmware payload without executing it. The PC
runtime has a QEMU diagnostic channel. No Pi runtime, HP console, installed
SSH daemon, physical boot, failure durability or cluster installation is
established. [Hardware acceptance](https://github.com/jordanhubbard/agentos/issues/468)
remains open. These changes concern Linux tools and the emulator harness.
They confer no new seL4 authority or kernel assurance.

## Results

The [first run](one/) verified both disks and completed cold rehearsal,
then failed with ENOENT. The runtime handoff still selected the small
pc-usb-lab directory. The [second run](two/) already in flight added
the two digest substitution tests and retained the same path bug.
The corrected harness takes both the returned disk and the rejected
installer credential from the selected PC role.

[Raw control](raw/) and [final raw regression](raw2/) exercised 66 and
96 MiB. The [direct USB regression](direct.gz) used test-media-writer.
The [archive test](archive.gz) exercises sparse data across a final partial
chunk, seals, size bounds, growth, truncation, a second frame, corruption,
unaligned geometry, excessive window and density. [Sanitizers](san.gz)
repeated the C test with clang -O2 -fsanitize=address,undefined and
ASAN_OPTIONS=detect_leaks=0 for intentional fatal exits in child processes.
[Final test-host](host2.gz) passed including 717 xtask library tests
(195 ignored). [Management](unit2.gz) passed 15 active tests with 16
ignored. The two USB labs are explicitly invoked ignored tests.

Each run directory retains Make exit status, build log, result and available
cold events. logs.tar.gz omits disk images. Treat terminal logs as data.

The [corrected full run](three/result.json) passed in 226.18 seconds.
Both wrong digest probes produced SHA-256 mismatch. The PC runtime
restart retained SSH, with two 10,253-byte console captures and the
second observed at 7,502,714 microseconds. See the [test output](three/build.gz)
and [transcripts](three/logs.tar.gz). These are observations on the
emulator host, with no physical timing claim.
