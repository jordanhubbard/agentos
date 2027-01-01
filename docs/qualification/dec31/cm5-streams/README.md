# Hosted CM5 compute streams

[Issue #516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Control revision](base) · [Toolchain and source hashes](versions)

A worker launched by [launch.c](../../../../tools/cm5-pool/launch.c)
inherited its supervisor's stdin and stdout through exec. The
[regression](../../../../tools/cm5-pool/test_streams.c) connects two
private pipes to those descriptors. A real probe and CPU tile each
try to read one byte and write one byte before entering compute_tile.
Both must complete and the parent checks every output word.

| Launcher | Supervisor input retained | Bytes injected into result stream | Make |
|---|---:|---:|---:|
| [Control](control.gz) | 0/2 | 2 | 2 |
| [Fixed](fixed.gz) | 2/2 | 0 | 0 |

The [initial failure](before.gz) and [first fix](after.gz) preceded
fixture hardening for runners with closed descriptors. The final
control and fixed runs use identical test source. The fixed run repeats
the entire executable with descriptors 0 and 1 closed by its caller.
Each invocation also closes those descriptors before a second pair
of launches, exercising work page descriptor reuse. The [ASan/UBSan
run](san.gz) passed with leak detection enabled.

The child now installs the work page and optional board claim first,
opens /dev/null without following a final symlink and checks Linux
device type and numbers before redirecting stdin and stdout. Clear
close-on-exec even when dup2 is a no-op. Failure exits 3 before exec.
The original deadline and descriptor cutoff still apply. Keep stderr
on a separate diagnostic sink. The parent and child share the same
account and trusted environment. This closes two inheritance paths.
It offers no containment against malicious code or alternate paths to
the same resources. Refresh executable pins after rebuilding. No wire,
seL4, physical VideoCore or DMA change.

## Reproduce

Use the [pool prerequisites](../../../../tools/cm5-pool/README.md)
with Linux, OpenMP, MPICH, SPIRV-Tools and Mesa software Vulkan. Use a
new private lab for each target. The control must fail with the exact
two-byte observation above.

    e=docs/qualification/dec31/cm5-streams
    lab=$(mktemp -d)
    git show "$(cat "$e/base"):tools/cm5-pool/launch.c" >"$lab/control.c"
    make GUEST_OS=none test-cm5-streams CM5_LAB="$lab/control" CC="gcc -Itools/cm5-pool" CM5_RUNTIME="$lab/control.c tools/cm5-pool/compute.c"
    make GUEST_OS=none test-cm5-streams CM5_LAB="$lab/fixed"
    timeout 60 "$lab/fixed/test-streams" 0<&- 1>&-
    ASAN_OPTIONS=detect_leaks=1 make GUEST_OS=none test-cm5-streams CM5_LAB="$lab/san" CM5_NET_CC="gcc -std=c11 -Wall -Wextra -Werror -fopenmp -O1 -g -no-pie -fsanitize=address,undefined -fno-sanitize-recover=all -fno-omit-frame-pointer"
    export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    timeout -k 10 600 taskset -c 16-27 make GUEST_OS=none qualification-cm5-pool CM5_LAB="$lab/pool"
    timeout -k 10 360 taskset -c 16-31 make GUEST_OS=none qualification-cm5-network CM5_LAB="$lab/network"
    timeout -k 10 600 taskset -c 28-31 make -j4 test-host BUILD_TMP_DIR="$lab/host"

For a staged MPICH prefix as used here, append the following pool options.

    CM5_CC=gcc CM5_CFLAGS="-I$prefix/include/x86_64-linux-gnu/mpich -L$prefix/lib/x86_64-linux-gnu" CM5_LIBS="-lmpich -lvulkan"

Use the [mixed Linux guest commands](../../dec30/cm5-key-prompt/#mixed-linux-regression)
with three Arm workers, three x86-64 workers and an x86-64 coordinator.

## Regression evidence

The [pool suite](pool.gz) ran the new stream test and passed all ten
MPI scenario rows, including late exit, stopped rank and stale reply.
The [TLS suite](network.gz) passed all 38 scenarios including missing
membership under its existing 165 s timeout. The [host suite](host.gz)
passed with 675 focused tests and 162 ignored.

The [first mixed run](guests.gz) passed [ordinary software Vulkan](guests/mixed-vulkan/)
then failed [loss startup](guests/mixed-vulkan-loss/). The coordinator
reported CM5_LINKS_LISTENING and later CM5_LINKS_FAILED signal=14.
Slots 0 and 2–5 reported CM5_LINKS_REFUSED. The [slot 1 serial log](guests/mixed-vulkan-loss/1.log.gz)
reaches CM5_LINK eth0 and then QEMU termination. None of the seven
[boot records](guests/mixed-vulkan-loss/startup.jsonl) reached
CM5_LINKS_READY. The inner timeout returned 124 and Make exited 2.
This occurred in [init](../../../../tools/cm5-pool/arm_init.c)
before TLS or compute launch. It leaves the cause unresolved and
the subsequent CPU cases unrun on this attempt.

The [repeat](repeat.gz) in a fresh lab retained stock ticks, placement
and timeouts. All 28 startup checks passed. [Ordinary](repeat/mixed/)
and [loss](repeat/mixed-loss/) CPU runs each verified six steps on
32,771 points with final sum 4,031,247. [Software Vulkan](repeat/mixed-vulkan/)
and [compute loss](repeat/mixed-vulkan-loss/) each verified 196,608
pixels with zero errors. Each loss case retried one tile, on map 5
for CPU and map 2 for Vulkan. The repeat establishes functional coverage
on these Linux guests. The link startup failure still rules out a
reliability claim.
