# Full-frame IPC codec trial

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Private patch](codec.patch)

The AArch64 caller packs each payload word from separate bytes. Try fixed
size compiler copies in the requester and serial service only. Keep the
eight message registers, little-endian payload, badge checks, reply tail,
exact request validation, scheduling, pressure and notification unchanged.
The lab marker after the measured workload excludes this profile from
release. No target change was adopted.

## Reproduction

On the evidence revision with the [Arm toolchain](../trace-periods/README.md),
run `make test-host` and `cargo test --locked --offline -p xtask`.
[Host](host.log.gz) passed including the new [codec vectors](../../../../tests/test_ipc_codec.c).
[xtask](xtask.log.gz) passed 506 with 10 ignored. [Tested files](host.gz)
include the new host test. It checks every register, all payload byte
values at every offset, unused bytes, length clamping and writes around
the message with 4-byte alignment. It exercises local serialization only.

For the lab use a disposable checkout of d4ae076ec2, set PROOF to this
evidence directory and TEST to the absolute path of the new C test.
[Original sources](base.gz) precede the patch. Run with no diagnostic
clock, replay, scheduling observer or batch environment overrides.

```bash
set -eu
git apply "$PROOF/codec.patch"
for compiler in gcc clang; do
    for flag in '' -DAOS_LAB_WORD_CODEC; do
        "$compiler" -std=c11 -O2 -Wall -Wextra -Werror -Wno-unused-parameter \
            -fsanitize=undefined -fno-sanitize-recover=all -DAGENTOS_TEST_HOST $flag \
            -I kernel/agentos-root-task/include "$TEST" -o codec-test
        ./codec-test
    done
done
for target in test-child-spawn test-serial-rx test-trace-paired test-trace-paired test-trace-paired; do
    timeout -k 20 540 taskset -c 4-7 make -j4 "$target" QEMU_TEST_TIMEOUT=300
done
git apply -R "$PROOF/codec.patch"
timeout -k 20 540 taskset -c 4-7 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
```

[Sanitized vectors](vectors.txt) passed on both compilers and both codecs.
The original vectors ran against the original header in a separate tree.
[Child lifecycle](test-child-spawn.log.gz) and [UART RX](test-serial-rx.log.gz)
passed, including both input patterns, overflow and recovery. All three
initial whole-word pressure boots on the same image passed functional checks
and missed direct cost. Reject before the 30-boot campaign.

[Measured](data.jsonl) median rate loss / p99 increase in percent.
Require strictly under 5 / 10 for each mode in each trial.

|Boot|Direct|Batch|Combined|
|---|---:|---:|---:|
|words-1|−0.08 / 121.79|26.45 / 88.84|26.76 / 88.58|
|words-2|13.98 / 2.24|1.90 / −14.57|1.24 / −13.35|
|words-3|10.64 / 299.13|1.40 / 31.00|1.41 / 30.97|
|original-1|−1.16 / −98.34|0.43 / 0.44|0.44 / 0.34|
|outline-1|3.98 / −58.55|0.81 / 50.21|0.75 / 50.09|
|outline-2|1.77 / 491.76|0.42 / 45.16|0.16 / 45.67|
|outline-3|2.52 / −94.99|−0.39 / −14.25|−0.55 / −14.41|
|halves-1|0.82 / −95.56|1.33 / −4.40|1.33 / −30.76|
|halves-2|0.99 / −94.00|6.52 / 1.16|6.14 / −0.32|
|halves-3|1.17 / 1.88|6.38 / 0.76|4.94 / 44.61|
|alias-1|−0.43 / 6084.88|−0.02 / −28.98|0.13 / −28.90|
|alias-2|1.73 / −81.62|1.19 / −1.75|1.28 / −1.78|
|alias-3|3.07 / −97.48|−684.13 / 5.38|−679.01 / 5.41|

## Follow-up builds

For outline apply codec.patch then [outline.patch](outline.patch).
Run the paired command three times. For halves add [halves.patch](halves.patch),
repeat the host vectors, child, RX and three paired commands. Add
`-Wno-unused-function` for the host vector test, as in the target build.
The [first compile](unused.txt) diagnosed the deliberately out-of-line
sel4_call wrapper as unused in this local codec test. [Rerun](halves-vectors.txt)
passed. An early single-header compile probe encountered duplicate
definitions from different include directories. Use a single patched
source tree throughout each build.

After each paired build in `_build/qemu_virt_aarch64` run
`llvm-size serial_pd.elf child_spawn_parent.elf`, `llvm-nm -S` and
`llvm-objdump -d --no-show-raw-insn` on each ELF. The saved .asm.gz files
show static instructions, not dynamic execution counts. The original
[caller](original-elf.txt) contains an 836-byte sel4_call routine.
[Whole-word copies](words-elf.txt) eliminate that symbol but increase
total caller text by 200 bytes including the lab marker. Forcing the
[shared routine](outline-elf.txt) yields 924 bytes with byte loads.
The Arm build specifies strict alignment and the message type guarantees
only four-byte alignment. The split version uses two 32-bit copies
per register with the original alignment and no type-punning casts.

The [compiler records](compiler.txt) explain why a 212-byte standalone
Clang 23 probe became 968 bytes in the [Clang 21 image](halves-elf.txt).
The first object used the shell compiler with the split header and the
outlined requester. The second used Make with the split lab marker.
Verify the compiler in the built object with
`llvm-readelf -p .comment child_spawn_parent.o`. In the Make image the
split routine still loads payload bytes individually. It passed the
[child](halves-test-child-spawn.log.gz) and [UART](halves-test-serial-rx.log.gz)
checks and all three direct cost checks but missed batch rate twice.
Only one of three outlined and one of three split boots passed every
cost. The single restored original image boot is a comparison only.

For the final private build add [alias.patch](alias.patch) after halves.patch.
This tests the GCC and Clang may_alias extension with a compile-time
check on payload alignment. Repeat the same commands including both
`/usr/bin/clang` and `/usr/local/bin/clang` for the [host vectors](alias-vectors.txt).

The [linked caller](alias-elf.txt) had a 212-byte routine and 484 fewer
total text bytes than the original. The service grew by 156 bytes.
[Child](alias-test-child-spawn.log.gz) and [RX](alias-test-serial-rx.log.gz)
passed. Two of three paired boots passed every cost. In alias-1 the
direct traced p99 was 2,868,067 IPC ticks and 356 subsequent ticks,
compared with 46,378 ticks total for the plain p99. At 62.5 MHz the
traced IPC interval alone took 45.89 ms. A smaller routine did not
eliminate the long wait. The measurements do not separate kernel time,
scheduling delays and emulator effects.

Overall, four of twelve experimental boots passed every cost with no
configuration passing three times. Retain the original implementation.
The single original comparison and successive private runs do not
isolate host load or show a statistically reliable speedup.

`cargo test --locked --offline -p xtask full_frame_codec_profiles`
[replays](../../../../xtask/src/qualification/trace_calls.rs) the 13
paired logs, checks distinct sample series, recomputes every metric,
matches the launch images and confirms rejection of the lab labels.
The pre- logs are the first host runs before adding this replay.

Final [host tests](host.log.gz) passed. [xtask](xtask.log.gz) passed 507 tests with 10 ignored, including a pass for the 13-boot replay.
