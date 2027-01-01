# Identify incomplete mixed Linux startup on the six private links

[Issue #516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Base](base) · [Emulator trial](single-criteria.txt)

The [previous loss run](../cm5-streams/guests/mixed-vulkan-loss/)
reported only interface configuration, final readiness or failure.
It could not distinguish a worker waiting for a connection from one
already waiting for the coordinator to release it.

## What the new records prove

[Fixture init](../../../../tools/cm5-pool/arm_init.c) reports these
events only in the direct mixed Linux QEMU barrier. The [reader](../../../../tools/cm5-pool/test_startup.c)
uses the new links argument on every live run. It checks console order
within each slot. It does not compare clocks across machines.

* Workers require eth0 and the exact 10.90.(slot+1).2 address. CONNECT
  means the retry loop is about to start. CONNECTED means connect
  returned success. ACK follows receipt of the single release byte.
* The coordinator requires six unique interfaces and six unique
  10.90.x.1 addresses before LISTENING. ACCEPT follows accept and peer
  subnet checks. RELEASE follows a successful write to that socket.
  Release must proceed in slot order after all six accepts.
* startup.jsonl reports subnets, accepted and released as decimal masks
  with bit 0 for worker 0. The started field identifies LISTENING or
  CONNECT. connected and ack are worker-only flags. The original links
  field is the READY line number. Missing evidence is zero. Partial
  observations never grant admission. A successful write alone cannot
  prove delivery. No work or credentials travel on this connection.

## Default TCG observations

The [ordinary software Vulkan deployment](guests/mixed-vulkan/) passed.
The [loss run](guests/mixed-vulkan-loss/) ended before TLS admission.
Worker 5 reached CONNECT and later reported SIGALRM. The server accepted
mask 31, slots 0–4, and released none. All five other workers reported
CONNECTED. No slot reported READY. This localizes this failure to the
connection phase. It cannot tell whether slot 5 blocked in connect,
retried, lost packets or stopped running. No RCU stall marker appeared
in this deployment. [Make](guests.gz) exited 2 and skipped both CPU
cases. The earlier failure on slot 1 remains unexplained.

The [private patch](hold.patch.gz) pauses the worker targeting
10.90.2.1 immediately after CONNECT. [Injected slot 1](hold/mixed-vulkan-loss/)
produced the expected accepted mask 61 and zero releases. Slot 3 also
reported an RCU stall and missed timer wakeup at about 62 guest seconds,
then entered init and connected. That diagnostic independently prevents
a clean startup verdict. Its console reached CM5_EXIT 99 and the host
[reported timeout 124](hold.gz). The observed stalls and the missing
connection have no established common cause.

## Reproduction

Use the [pinned Linux tools and images](../cm5-early/#reproduce).
Use a new private lab per run and export LD_LIBRARY_PATH as there.
The positive runs use cores 16–31. The hold runs use cores 0–15.
Each pair overlapped on a shared host. No exclusive CPU assignment.

    export CM5_QEMU_CPUS="16,17 18,19 20,21 22,23 24,25 26,27 28-31"
    args=(CM5_ARM_SYSROOT="$work/sysroot" CM5_X86_KERNEL="$work/x86/boot/vmlinuz-7.0.0-14-generic"
          CM5_ARM_CC="$work/cross/usr/bin/aarch64-linux-gnu-gcc-15 --sysroot=$work/sysroot -B$work/cross/usr/bin/aarch64-linux-gnu-")
    timeout -k 10 3400 taskset -c 16-31 make GUEST_OS=none qualification-cm5-mixed-vulkan qualification-cm5-mixed CM5_LAB="$(mktemp -d)" "${args[@]}"

For fault injection apply the archive patch to a private copy only.

    e=docs/qualification/dec31/cm5-links
    lab=$(mktemp -d)
    gzip -dc "$e/hold.patch.gz" | patch -o "$lab/hold.c" tools/cm5-pool/arm_init.c
    export CM5_QEMU_CPUS="0,1 2,3 4,5 6,7 8,9 10,11 12-15"
    timeout -k 10 3400 taskset -c 0-15 make GUEST_OS=none test-cm5-arm CM5_ARM_CASE=mixed-vulkan-loss CM5_FIXTURE_INIT="$lab/hold.c" CM5_LAB="$lab/run" "${args[@]}"

For the second pair append CM5_X86_TCG=single to each Make command.
The [Make refusals](refusals) exercise an unknown value and a nonmixed
case. The host command log records accelerator selection. Guest
transcripts alone cannot prove that selection. All guests retain four
vCPUs. The change serializes emulated x86 CPU execution inside each
x86 process and leaves Arm TCG unchanged.

    make GUEST_OS=none test-cm5-links test-cm5-ticks test-cm5-startup
    make GUEST_OS=none test-cm5-links test-cm5-ticks test-cm5-startup CC="gcc -fsanitize=address,undefined -no-pie -fno-sanitize-recover=all"
    make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

## Single-threaded x86 TCG

The [second injection](hold-single/mixed-vulkan-loss/) recorded exactly
the missing slot 1. The server accepted slots 0 and 2–5, released none
and reported SIGALRM. The held worker also reported SIGALRM. Every
other worker recorded CONNECTED followed by refusal. No RCU stall marker
appeared. The [invocation](hold-single.gz) failed as required, with no
READY, map or dispatch in any console. This control validates the stage
distinction in the checker. It does not establish what blocked the
earlier unmodified worker.

The [single-thread x86 run](single.gz) passed all four cases. All
28 startup rows passed. The [CPU](single/mixed/) and [CPU loss](single/mixed-loss/)
runs verified six steps on 32,771 points with final sum 4,031,247.
The [software Vulkan](single/mixed-vulkan/) and [compute loss](single/mixed-vulkan-loss/)
runs verified 196,608 pixels with zero errors. Each loss case retried
one tile. These are Linux guests under TCG. They provide no physical
VideoCore, DMA, native seL4 or production timing evidence.

[Offline replay](replay.gz) rebuilt the seven rows for each of eight
deployments and compared them byte for byte. It rejected dropped
accepts and releases, duplicate accepts, out-of-range and duplicate
slots, missing listener, missing or reused interface, wrong worker
subnet, missing connection, duplicate or premature acknowledgement
and refusal in place of acknowledgement. [ASan and UBSan](san.gz)
passed the same three suites. Archived cases use their original
command profiles. See [versions and input hashes](versions).

## Default repeat

The original default command stopped on its first failure. To exercise
the remaining cases, the [separate repeat](stock.gz) used a fresh lab
and CPUs 0–15 as in the hold command, with no injected init. It used
Make -k with the two ordinary mixed targets. The lab CPU placement
differs from the 16–31 run. No other timeout or admission change was
made. These are independent observations on a shared host.

The [stock repeat](stock/) passed all four deployments and 28 startup
checks. CPU steps reached the same final sum and software Vulkan
reported zero errors. Both loss cases retried one tile. Retain stock
as the default. One passing series per mode cannot establish reliability
or attribute a change to the threading mode. The unresolved default
failure warrants tracing connect attempts and guest timer progress.

## Missing evidence control

Decode the seven single/mixed-vulkan logs in a fresh directory and run
`sed -i '/^CM5_LINKS_ACCEPT 1/d' 6.log`. Compile test_startup.c from
[base](base) and from this revision using
`cc -std=c11 -O2 -Wall -Wextra -Werror`. Pass stock and the archived
launch.epoch value to both, adding links to the current checker only.
The [previous reader](omitted-old.jsonl) exited 0 because it checked
the final READY. The [current reader](omitted-new.jsonl) exited 1 even
though READY remained present, reporting mask 61 and an invalid
coordinator record. This tests offline evidence completeness only.
The [host suite](host.gz) passed the new guard with 675 focused Rust
tests passed and 162 ignored.
