# Serial message register copies (#492)

The [requester disassembly](byte-loads.txt) in the earlier badge pilot
shows byte assembly of all six 64-bit data registers for a four-byte
request. [Word copies](word.patch) allow the compiler to use native
loads without adding an alignment requirement or changing the fixed
wire length. The [linked requester](word-loads.txt) inlines the call.
On big-endian builds the byte loops remain. The patch changes the
shared header, so every rebuilt user of this header may contribute
to timing differences.

The [codec test](words.c) checked all eight registers and the entire
decoded response over 256 patterns. The first compile used the target
include path before the system headers and failed on the declaration
of puts and unused host arguments. The [successful check](host.txt)
uses system headers first. It exercises no seL4 dispatch.

## Pilots

All three [word-copy boots](pilots.jsonl) completed 100 pairs with
the original controls. The first met all cost limits. Boot two missed
batch and combined p99 by measuring increases of 25.52% and 25.51%.
Boot three lost 9.22% of direct throughput and missed batch and
combined p99. No 30-boot claim follows.

## Procedure

Use the [paired environment](../trace-paired/README.md#procedures)
on 0680deddd6 with PROOF pointing to this archive. Start with a clean
checkout for each variant. The second variant adds the existing
[same-producer packet patch](../trace-paired/packet.patch) to the
word copies. It retains one label per line and counts all lines
on a truncated receipt. Run with VARIANT set to words or packets.

```sh
set -eu
unset AOS_SCHED_PROBE AOS_SCHED_OUT
git apply "$PROOF/word.patch"
mkdir -p _build/tmp
cc -std=c11 -O2 -Wall -Wextra -Werror -fsanitize=undefined -fno-sanitize-recover=all \
  -Wno-unused-parameter -idirafter kernel/agentos-root-task/include \
  "$PROOF/words.c" -o _build/tmp/words
_build/tmp/words
if test "$VARIANT" = packets
then
  git apply "$PROOF/../trace-paired/packet.patch"
  make test-integration
fi
for i in 1 2 3
do
  timeout -k 20 420 taskset -c 20-23 make test-trace-paired QEMU_TEST_TIMEOUT=240
done
llvm-objdump -d _build/qemu_virt_aarch64/child_spawn_parent.elf
```

## Combined variant

The [dispatch integration test](collector.txt) passed, including the
truncated acknowledgement and saturating loss checks. Three additional
[paired boots](packets.jsonl) completed all ordered decisions. Only
boot two met all cost thresholds. The first lost 7.41% of direct
throughput. The third missed both direct limits and measured a
45.32% combined p99 increase. Background emulator and build load
varied across boots. Neither change is enabled in ordinary builds.
