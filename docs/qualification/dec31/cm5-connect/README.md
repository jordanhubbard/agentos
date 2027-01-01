# Give mixed Linux workers another connection attempt

[Issue #516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Base](base) · [Versions](versions)

The [earlier default failure](../cm5-links/guests/mixed-vulkan-loss/)
ended after worker 5 started the connect loop. The coordinator had
accepted workers 0–4 and released none. The older markers could not
say whether connect had returned. This experiment reproduces that
symptom under one controlled failure. It cannot establish the cause of
the earlier intermittent failure.

## Failure injection and correction

In a private [copy of init](../../../../tools/cm5-pool/arm_init.c),
attach a Linux socket filter returning zero to the first port 5307
socket on worker 5. The filter discards incoming data on that socket.
It does not touch any host interface, other worker or TLS socket.
The [old](before.patch.gz) and [new](after.patch.gz) experiments use
the same filter. The [persistent](persistent.patch.gz) experiment
applies it to every attempt. No filter is in the normal initrd.

The old code already retried after connect failed. It left the TCP
SYN retry policy at the Linux default. The worker now requests
TCP_SYNCNT=1 and fails startup if the socket option fails. Linux
still controls the retransmission timing. A worker closes a failed
socket, waits 200 ms and opens a new one. A successful socket waits
for the one-byte release. The 90 s alarm spans the entire exchange,
including retries. The 120 s emulator timeout remains independent.
No additional peer slot or admission authority is created.

[Live validation](../../../../tools/cm5-pool/test_startup.c) in dial
mode requires consecutive attempt numbers, monotonic timestamps below
90,000 ms, matching result numbers and a 200 ms minimum gap before
retry. A successful result must precede CONNECTED. The guest measures
time from just after CONNECT on its own monotonic clock. A DIAL to
RESULT interval includes logging and scheduling. It is not TCP wire
latency. A worker summary retains the last completed errno, the number
of completed timeouts and the most recent event time. A pending attempt
can end without a result. Startup still requires the original six
accepts, six releases, acknowledgements and complete boot checks.

## Observations

The [baseline](before/mixed-loss/) ended in SIGALRM for both worker
5 and the coordinator. The coordinator recorded mask 31 and no release.
[Make](before.gz) exited 2. The [updated worker](after/mixed-loss/5.log.gz)
recorded a first attempt from 2 to 3,125 ms with errno 110. After a
203 ms gap its second attempt ran from 3,328 to 3,332 ms and succeeded.
All seven startup checks passed. The coordinator released mask 63,
discarded 2,752 partial bytes during a separate worker 1 loss, retried
map 5 once and verified all six steps with final sum 4,031,247.
[Make](after.gz) exited 0.

Under [persistent loss](persistent/mixed-loss/) all 27 completed
attempts on worker 5 returned ETIMEDOUT. Attempt 28 began at 88,144 ms
and remained pending when the original alarm fired. The coordinator
accepted mask 31, released none and recorded no map. [Make](persistent.gz)
exited 2. These controls use the [initial init](initial.patch.gz) before
the separate console correction below. Both failure cases had zero
READY observations.

## Console regression

The [first Vulkan run](vulkan/mixed-vulkan/) passed all seven startup
checks and computed both verified images, but [slot 1](vulkan/mixed-vulkan/1.log.gz)
printed CM5_EXIT 0 and the beginning of a kernel ACPI message on the
same line. The exact shutdown check requires a standalone success record
and [correctly failed](vulkan.gz). The second Vulkan case did not run.
The [follow-up](drain-criteria.txt) retains the exact check and calls
tcdrain on successful exit before requesting poweroff in direct mixed
Linux. A drain error emits a second exit marker, which the launcher
rejects. The observation alone cannot prove which queue delayed the
newline. A successful drain does not guarantee end-to-end delivery.

The first [CPU attempt](cpu/mixed/) timed out on x86 slot 5. Its
console reached the kernel W+X mapping check without a subsequent
init marker. The reader reported zero attempts for slot 5. The
coordinator accepted slots 0–4 only and released none. The host
[reported 124](cpu.gz) and skipped the loss case. The changed
rendezvous cannot recover a guest which never starts the client.
No specific timer failure is inferred from a silent console.

With the [final init](final.sha256), [ordinary Vulkan](vk-final/mixed-vulkan/)
and [loss](vk-final/mixed-vulkan-loss/) passed on stock TCG. Each
verified 196,608 pixels with zero errors. The [loss run](vk-final.gz)
matched 25 dispatches to 24 credited tiles. The original shutdown
rule remained in force across all 14 guests.

The [bad descriptor control](badfd.patch.gz) passes -1 to tcdrain.
All [seven guests](badfd/mixed/) printed the error and second exit
record. [Make](badfd.gz) rejected the first unclean shutdown in slot 0
even though the computation and link checks succeeded.

The [stock CPU repeat](cpu-final.gz) passed [ordinary](cpu-final/mixed/)
and [worker loss](cpu-final/mixed-loss/) with six steps over 32,771
points and final sum 4,031,247. All four final stock CPU and software
Vulkan deployments passed all 28 startup checks. All 24 workers connected
on the first attempt. The unmodified runs do not demonstrate that the
retry change cured intermittent stalls. Neither the initial silent guest
nor the earlier slot 5 timeout is explained.

The [final injection](recover/mixed-loss/) on CPUs 16–31 confirmed
recovery with the console change present. Worker 5 reported timeout
at 3,085 ms, started again at 3,295 ms and connected at 3,306 ms.
All slots reached READY. After losing worker 1 on map 5 the job
[completed](recover.gz) with one retry and final sum 4,031,247.
These Linux fixtures exercise CPU and Mesa software Vulkan only.
They cannot establish native seL4 isolation or physical GPU behavior.

## Host checks

The connection reader replays 11 deployments, including failures. It
compares only the startup records. A clean startup with a later job
or shutdown failure still fails the full scenario. The test removes
a result or attempt, duplicates an attempt, reverses time, exceeds the
deadline, inserts a leading zero, changes success to failure and vice
versa, and adds an invalid errno or trailing field. It accepts a 200 ms
retry gap and refuses 199 ms. These checks assume a trusted private
directory and unaltered QEMU output. They cannot authenticate a worker.

[Final replay](replay-all.gz), [ASan and UBSan](san-all.gz) and
[host suite](host-final.gz) passed. The focused Rust suite reported
675 passed and 162 ignored. For the sanitized replays append
`CC="gcc -fsanitize=address,undefined -no-pie -fno-sanitize-recover=all"`
to the grouped test command below.

## Reproduction

Use [the pinned Linux tools and images](../cm5-early/#reproduce).
Set work to the staged guest dependencies. Choose a new directory per
Make invocation. Each deployment runs three Arm workers and three
x86 workers with an x86 coordinator. Linux uses stock ticks. Host
CPU sets overlapped with unrelated work. The 0–15 and 16–31 groups
ran concurrently for parts of the sequence.

    e=docs/qualification/dec31/cm5-connect
    f=tools/cm5-pool/arm_init.c
    lab=$(mktemp -d)
    export LD_LIBRARY_PATH="$work/cross/usr/lib/x86_64-linux-gnu:$LD_LIBRARY_PATH"
    export CM5_QEMU_CPUS="0,1 2,3 4,5 6,7 8,9 10,11 12-15"
    args=(CM5_ARM_SYSROOT="$work/sysroot" CM5_X86_KERNEL="$work/x86/boot/vmlinuz-7.0.0-14-generic"
          CM5_ARM_CC="$work/cross/usr/bin/aarch64-linux-gnu-gcc-15 --sysroot=$work/sysroot -B$work/cross/usr/bin/aarch64-linux-gnu-")
    git show "$(cat "$e/base"):$f" >"$lab/base.c"
    gzip -dc "$e/before.patch.gz" | patch -o "$lab/before.c" "$lab/base.c"
    gzip -dc "$e/initial.patch.gz" | patch -o "$lab/initial.c" "$f"
    gzip -dc "$e/after.patch.gz" | patch -o "$lab/after.c" "$lab/initial.c"
    gzip -dc "$e/persistent.patch.gz" | patch -o "$lab/persistent.c" "$lab/initial.c"
    gzip -dc "$e/after.patch.gz" | patch -o "$lab/recover.c" "$f"
    gzip -dc "$e/badfd.patch.gz" | patch -o "$lab/badfd.c" "$f"

For before only, use the checkout at base for the Make command with
the original links checker. For after use this revision.
Replace name, using a fresh lab for every deployment.

    name=after
    timeout -k 10 3400 taskset -c 0-15 make GUEST_OS=none test-cm5-arm CM5_ARM_CASE=mixed-loss CM5_X86_TCG=single CM5_FIXTURE_INIT="$lab/$name.c" CM5_LAB="$lab/$name" "${args[@]}"
    timeout -k 10 3400 taskset -c 0-15 make GUEST_OS=none qualification-cm5-mixed CM5_LAB="$lab/cpu" "${args[@]}"

Use CPUs 16–31 for recover, persistent and badfd controls and the ordinary
software Vulkan campaign. The badfd control uses mixed without the
separate loss case. To replay the initial CPU and Vulkan attempts,
add CM5_FIXTURE_INIT="$lab/initial.c" to the corresponding command.

    export CM5_QEMU_CPUS="16,17 18,19 20,21 22,23 24,25 26,27 28-31"
    timeout -k 10 3400 taskset -c 16-31 make GUEST_OS=none test-cm5-arm CM5_ARM_CASE=mixed-loss CM5_X86_TCG=single CM5_FIXTURE_INIT="$lab/recover.c" CM5_LAB="$lab/recover" "${args[@]}"
    timeout -k 10 3400 taskset -c 16-31 make GUEST_OS=none test-cm5-arm CM5_ARM_CASE=mixed-loss CM5_X86_TCG=single CM5_FIXTURE_INIT="$lab/persistent.c" CM5_LAB="$lab/persistent" "${args[@]}"
    timeout -k 10 3400 taskset -c 16-31 make GUEST_OS=none test-cm5-arm CM5_ARM_CASE=mixed CM5_X86_TCG=single CM5_FIXTURE_INIT="$lab/badfd.c" CM5_LAB="$lab/badfd" "${args[@]}"
    timeout -k 10 3400 taskset -c 16-31 make GUEST_OS=none qualification-cm5-mixed-vulkan CM5_LAB="$lab/vulkan" "${args[@]}"
    make GUEST_OS=none test-cm5-connect test-cm5-links test-cm5-ticks test-cm5-startup
    make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
