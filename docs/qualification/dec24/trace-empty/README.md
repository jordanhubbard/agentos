# Empty-ring publication and concurrent drain

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Source IDs](base.gz)

## Correctness

The [private writer](empty.patch) tests for a valid empty ring with
contiguous space and a non-NUL record length between 16 and 32.
The first and last 16 bytes cover that record. Both copy operations
read only supplied source bytes. Destinations may overlap each other
and each write of the same destination byte supplies the same value.
A single release publishes the completed record. Wrapped, partial and
nonempty appends follow the original path. The producer still acquires
the consumer cursor and rejects invalid indices.

* The [host boundary test](../../../../tests/platform/test_log_ring.c)
  now checks every short length and the adjacent sizes for every
  starting cursor. The [extended allocation oracle](lengths.patch)
  checks 30 constant lengths, 4,080 starting offsets and five gaps
  against whole expected pages. [Clang](clang.txt) and [GCC](gcc.txt)
  each passed 612,000 comparisons with address and undefined behavior
  sanitizers. The [ring suite](ring.log) passed on this variant.
* The new [concurrent test](../../../../tests/platform/test_log_serial.c)
  fills all 4,079 usable bytes, rejects one write and drains the retained
  data. A producer thread sends the remaining numbered records while
  the main thread runs the real drain and serial dispatcher. It waits
  for sufficient space before sending, and starts a new group on an
  empty ring every 64 records. It verifies each line including the
  attribution tag, 16,384 records in order, exactly one loss,
  both final cursors, total payload bytes and complete serial
  acknowledgement. The host bridge substitutes direct calls and
  captured output for kernel IPC and UART. This checks the SPSC
  protocol, not tenant isolation or scheduler behavior.
* The initial optimized GCC build with the target headers first
  [failed on stdio](stdio.log). Using -iquote for target headers
  selects the host libc for system includes. The two header views
  share a mapped page, so this host test disables strict aliasing.
  Address and undefined behavior checks passed with the original
  ([Clang](original-clang-stress.log), [GCC](original-gcc-stress.log))
  and private writer ([Clang](candidate-clang-stress.log),
  [GCC](candidate-gcc-stress.log)). [ThreadSanitizer](thread.log)
  passed with the original writer. No global host settings changed.

## Copy cost and Arm code generation

On logical CPU 18, 32 rounds of 100,000 operations per case compared
the [existing benchmark](../../../../tests/platform/log_boundaries.c)
before and after the change. For a 19-byte complete contiguous
append to an empty ring the median changed from 2.75 to 2.82 ns
([Clang original](original-clang.jsonl), [candidate](candidate-clang.jsonl))
and 2.56 to 2.09 ns ([GCC original](original-gcc.jsonl),
[candidate](candidate-gcc.jsonl)). These are sequential host runs.

The [linked Arm caller](linked.txt) emitted three byte stores and
a call to memcpy at 0x401e3c. A [second private variant](forced.patch)
uses Clang's inline copy builtin for the two 16-byte spans. Its
[linked empty path](forced-linked.txt) reaches the release at
0x401f38 without calling memcpy. The fallback still calls it.
The [allocation oracle](forced.txt) and [concurrent test](forced-stress.log)
passed under Clang sanitizers.

## Arm pilots

Each cell gives median rate loss / p99 increase as percentages.
Raw guest reports are in [ordinary copies](data.jsonl) and
[forced inline copies](forced.jsonl). A late lab marker excludes
each board from the normal campaign.

|Boot|Direct|Batch|Combined|
|---|---:|---:|---:|
|[empty-1](empty-1.log.gz)|2.17 / -91.04|-12.74 / 25.11|-15.57 / 25.16|
|[empty-2](empty-2.log.gz)|8.85 / 3499.76|-4.35 / -2.20|-3.08 / -2.17|
|[empty-3](empty-3.log.gz)|2.49 / -73.37|1.63 / -32.45|1.20 / -32.48|
|[forced-1](forced-1.log.gz)|1.51 / 7.56|2.14 / -31.59|2.19 / -31.22|
|[forced-2](forced-2.log.gz)|-2.05 / 1.80|48.62 / 19.24|5.98 / 19.16|
|[forced-3](forced-3.log.gz)|0.46 / 5333.74|1.75 / 27.09|2.35 / 27.08|

All six passed functional, authority, deadline and recovery checks. One
of three boots per group met every cost limit. The forced variant
met the direct median requirement on all three boots, but missed
direct p99 on the third and batch and combined costs on two. Retain
the original implementation. No new 30-boot claim follows.

## Reproduction

Use a disposable checkout of the evidence revision, the
[paired setup](../trace-paired/README.md#procedures), SDK 0.8.0
release and QEMU 10.2.1 Arm virt, one Cortex-A57, Linux x86-64 host.
The Arm sources at 8f34497c are unchanged. Run the host commands
with the expanded tests. Set PROOF to the absolute path of this directory.

```sh
set -eu
work=$(mktemp -d)
cp docs/qualification/dec24/trace-icount/bounds.c "$work/"
(cd "$work" && git apply --no-index "$PROOF/lengths.patch")
for profile in original empty forced
do
    if test "$profile" != original; then git apply "$PROOF/$profile.patch"; fi
    for c in clang gcc
    do
        if test "$profile" = forced && test "$c" = gcc; then continue; fi
        if test "$profile" != forced; then
            taskset -c 18 make -s qualification-log-boundaries CC="$c" >"$work/$profile-$c.jsonl"
        fi
        "$c" -O2 -std=c11 -Wall -Wextra -Werror -fsanitize=address,undefined -fno-sanitize-recover=all -Iplatform/include "$work/bounds.c" -o "$work/bounds"
        timeout 90 "$work/bounds"
        "$c" -O2 -fsanitize=address,undefined -fno-sanitize-recover=all -DAGENTOS_TEST_HOST -iquote kernel/agentos-root-task/include -I platform/include -pthread -fno-strict-aliasing tests/platform/test_log_serial.c tests/platform/log_serial_driver.c -o "$work/stress"
        timeout 30 "$work/stress"
    done
    if test "$profile" = original; then continue; fi
    for i in 1 2 3
    do
        timeout -k 15 540 taskset -c 4-7 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300 >"$work/$profile-$i.log" 2>&1
        sha256sum _build/qemu_virt_aarch64/agentos.img
    done
    llvm-objdump -d --no-show-raw-insn _build/qemu_virt_aarch64/child_spawn_parent.elf >"$work/$profile.asm"
    git apply -R "$PROOF/$profile.patch"
done
gcc -O1 -g -fsanitize=thread -DAGENTOS_TEST_HOST -iquote kernel/agentos-root-task/include -I platform/include -pthread -fno-strict-aliasing tests/platform/test_log_serial.c tests/platform/log_serial_driver.c -o "$work/thread"
timeout 45 "$work/thread"
make test-host
cargo test --locked --offline -p xtask --lib trace_append
```

Both original allocation tests passed under [Clang](baseline-clang.txt) and [GCC](baseline-gcc.txt). [Replay](replay.log) and [make test-host](host.log.gz) passed. [The xtask suite](xtask.log.gz) passed 527 tests with ten ignored on the [host sources](host.gz).
