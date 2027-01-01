# Withhold rejected maps on MPI

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Build inputs](versions.txt) ·
[Test application](../../../../tools/cm5-pool/test_mpi_output.c)

## Reproduction and correction

A rank-zero application maps a fresh zero-filled file as the result
array. Every valid output word is nonzero. After checking all values in
the 24th tile, the verifier deliberately denies it. Tile completion
order can vary. After the six-rank job aborts, the Make target checks
the reason, exit code 2, absence of a completed map and all 1,572,840
bytes of the file. This catches partial delivery even when MPI does
not run application exit handlers.

On the [original code](before.gz) the CPU control passed. Rank zero
then rejected offset 376827 and the post-abort comparison failed.
See the [process logs](before-logs.tar.gz) and [digests](before.sha256).
To reproduce, apply the decompressed [test patch](probe.patch.gz)
in a separate checkout at the first line of versions.txt and run
test-cm5-mpi-output. The original run stopped before the shader pair.

[Rank zero](../../../../tools/cm5-pool/pool.c) now receives remote
results directly into private staging and snapshots its local worker
page there. It verifies those same bytes, retires all tiles and sends
the completion messages before copying to the caller. This replaces
one static remote tile with one bounded allocation of four bytes per
output word. Callers must wait for return. A crash during the final
copy can leave a partial result.

## Validation

Six MPICH ranks on one Linux host used four OpenMP threads each.
The CPU and Mesa software Vulkan success runs each checked 393,210
words. Both final-tile denials left the entire file identical to the
zero reference. See [logs](final-logs.tar.gz), [hashes](final.sha256)
and [Make output](final.gz). The [sanitizer repeat](sanitized.gz)
passed all four cases with [matching hashes](sanitized.sha256) and
[no reported ASan or UBSan errors](sanitized-logs.tar.gz). Leak
detection was disabled. The [full MPI suite](regress.tar.gz) also
passed CPU-only, nine normal maps, four rejection cases, seven buffer
layouts and nine worker or receipt faults. [Host tests](host.gz) passed.

Use MPICH, OpenMP, SPIR-V Tools, Vulkan development files and Mesa.
The transcripts use a private MPICH prefix via CM5_CC, CM5_CFLAGS and
CM5_LIBS. With distribution paths the equivalent commands are

```sh
export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
make GUEST_OS=none qualification-cm5-pool CM5_LAB="$(mktemp -d)"
ASAN_OPTIONS=detect_leaks=0 make GUEST_OS=none test-cm5-mpi-output \
  CM5_LAB="$(mktemp -d)" \
  CM5_CFLAGS='-O1 -g -no-pie -fsanitize=address,undefined -fno-sanitize-recover=all -fno-omit-frame-pointer'
make test-host BUILD_TMP_DIR="$(mktemp -d)"
```

MPI trusts its ranks. No seL4 image, native GPU access, physical
CM5 execution, DMA containment or TLS authority was tested here.
