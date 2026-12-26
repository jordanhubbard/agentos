# Arm serial trace decision packing

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Boots](paired/) · [Replay](replay.log.gz)

Keep the requester unchanged. All six Arm QEMU boots passed 100
generations each with the original service checks, ordered trace and
one-second deadline. One stock boot and zero packed boots passed all
six cost checks. No 30-boot campaign or aggregate qualification follows
from this screen.

Each cell gives median rate loss / p99 increase in percent. The strict
limits are below 5 / 10. Negative values indicate improvements.

| Boot | Direct | Batch | Combined |
|---|---:|---:|---:|
| stock-1 | 0.70 / -3.36 | -5.39 / 0.28 | -5.28 / 1.23 |
| pack-1 | 20.27 / -20.54 | 2.71 / 0.85 | 2.28 / 0.94 |
| pack-2 | 5.32 / 5.46 | -1.06 / 31.83 | -1.26 / 31.70 |
| stock-2 | 4.11 / 150.76 | -80.78 / 30.67 | -13.55 / 30.64 |
| stock-3 | 4.20 / 295.88 | -6.60 / 27.19 | -6.64 / 27.26 |
| pack-3 | 5.09 / -9.76 | 0.90 / 45.50 | -0.36 / 45.42 |

## Implementation and limits

The [experimental patch](pack.patch.gz) shifts one bit per validated
reply into a 64-bit accumulator. It expands eight decisions at a time
into the same 64 ordered A/D characters inside the measured interval.
It derives each outcome from the returned opcode. The baseline call
sequence, direct event publication, shared notification and drain
stay in place. Compare [stock](stock-1.asm.gz) and [packed](pack-1.asm.gz)
requesters. At 0x402438 and 0x40243c Clang uses EXTR and CSEL even
on the untraced loop path, selecting the unchanged history there.
The expansion masks start near 0x4025f4. This is a shared loop code
generation change, so the comparison cannot isolate store cost alone.

On pack-1, median traced IPC alone was 4664.5 ticks against 3997.5
for the entire plain direct operation. Holding those observed intervals
fixed, removing all subsequent traced work would still leave about
14.3% rate loss. On pack-2 and pack-3 batch p99 also exceeded the gate.
Stock p99 varied substantially. The runs share a Linux host and some
overlapped host tests. These guest counter readings do not establish
physical timing or a causal speedup.

## Replay integrity

The previous comparison used the entire launch marker for uniqueness.
On a temporary copy of the [tune archive](../trace-tune/paired/), replacing
all three tuned OS digests in both launch markers and digest files with
the stock OS digest while retaining the different loader digest
[passed before](reused-before.log.gz). The same input now
[fails](reused-after.log.gz). The release, reset, tune, blocks and pack
comparisons require distinct OS images across variants while still
requiring identical complete launch identities within each triplet.
These checks detect inconsistent receipts. They cannot authenticate
the provenance of a rewritten archive.

For this pilot the loader ELF digests differ across directories. The
[load layouts](loader-segments.txt) and [flat binary digests](loader-flat.sha256)
match. The OS image digests differ and remain stable within each variant.

## Reproduction

Use two disposable Git checkouts with the [previous lab setup](../trace-tune/README.md#reproduction).
The local stock lab reproduced the earlier stock image digest. Only
parent_pd.c and decisions.h differ between lab sources. The first
candidate copy [lacked Git metadata](no-git.log.gz) and stopped before
launch. Restoring its local repository metadata allowed the run.
Apply the patch only to the second copy. Set PROOF to the absolute
directory containing this report and work to a temporary directory.

    gzip -dc "$PROOF/pack.patch.gz" | git apply
    for cc in gcc clang; do
        "$cc" -O2 -g -fsanitize=address,undefined -fno-sanitize-recover=all \
          -Itests/child-spawn "$PROOF/check.c" -o "$work/check-$cc"
        "$work/check-$cc"
    done

[GCC](gcc.txt) and [Clang](clang.txt) passed all 4196 sequences per
compiler. The [test](check.c) covers all byte values in each lane,
their complements, guards and the 100 workload patterns.
Run in the order of the table from the respective directories.

    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
    llvm-objdump -d --no-show-raw-insn _build/qemu_virt_aarch64/child_spawn_parent.elf
    llvm-objcopy -O binary _build/qemu_virt_aarch64/loader.elf "$work/loader.bin"
    sha256sum "$work/loader.bin"

From the checkout containing the evidence run

    make qualification-trace-pack-replay
    make qualification-trace-release-replay qualification-trace-reset-replay qualification-trace-tune-replay qualification-trace-blocks-replay
    make test-host REMOTEOS_SDL_BIN="$work/sdl/remoteos-sdl"

The [four previous archives](prior.log.gz) passed. The [host suite](host.log.gz)
included 543 passing xtask tests, 15 ignored and 32 live SDL checks.
The [SDL setup](../cm5-join/README.md#host-regression-with-the-external-display-service)
uses an external build. Production PDs and kernel inputs were unchanged.
