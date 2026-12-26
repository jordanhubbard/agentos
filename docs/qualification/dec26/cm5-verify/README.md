# Reject incorrect worker results before checkpoint publication

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [API and upgrade notes](../../../../tools/cm5-pool/README.md#verifying-work-before-publication)

## Negative control

Apply the decompressed [test patch](before.patch.gz) with git apply in a
separate ff413678 checkout. Run the network test below. Worker 1 changes
only the last word of its first map 5 tile after successful software
Vulkan execution. It sends a complete authenticated reply with the
correct header for offset 8193. The [old coordinator](before-root.log.gz)
credited all 24 tiles before the application reported failure.
The [file check](before.log.gz) found map-5-offset-8193.tile on disk.

## Correction

Each hosted application supplies its own trusted verifier. The affine
example recomputes expected words. The field and stencil examples reuse
their independent reference arrays. The coordinator checks all words
before committing a tile. The TLS and MPI diagnostics identify the
worker, map, offset and attempt without logging application values.
Failure terminates the job. The policy avoids retrying a computational
disagreement as if it were a lost worker.

The [first rerun](early.log.gz) failed the old wrong-shader expectation.
[Actual output](early-root.log.gz) showed rejection on the first wrong
reply. The test now requires successful CPU evaluation, a specific
map 2 rejection and no compute map completion. The valid shader still
has to match every pixel in both stages.

| Failure | Required observation |
|---|---|
| wrong-cpu | Slot 1, map 1, offset 4. No file for the tile. |
| wrong-generated | Slot 1, map 3, offset 4. NULL input. No file for the tile. |
| wrong-compute | Slot 1, map 5, offset 8193. No file for the tile. |
| wrong-restored | A test-only writer changes map 1 offset 0 before calculating its checksum during wrong-compute. Restart passes the digest check and fails the semantic check before returning any map. |
| MPI wrong | Rank 1, map 5, offset 8193. Abort before map completion. |

Restore adds up to 262140 bytes of temporary storage when enabled.
MPI rank zero uses a remote tile buffer of the same size. TLS reuses
the existing per-peer reply buffers. These are correctness tests.
They measure neither acceleration nor resistance to a compromised
coordinator. Application verifier quality remains a trust assumption.
No native PD, DMA assignment, kernel or board policy changed.

## Reproduction

    export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    make qualification-cm5-pool CM5_LAB="$(mktemp -d)"
    taskset -c 16-31 make qualification-cm5-network CM5_LAB="$(mktemp -d)"
    taskset -c 0-15 make qualification-cm5-network CM5_LAB="$(mktemp -d)" \
      CM5_NET_CC='gcc -O1 -g -std=c11 -Wall -Wextra -Werror -fopenmp -fsanitize=address,undefined -fno-sanitize-recover=all -fno-omit-frame-pointer'
    make test-host test-cm5-same-boot CM5_LAB="$(mktemp -d)" REMOTEOS_SDL_BIN="$work/sdl/remoteos-sdl"

The MPI run used GCC and a private MPICH installation with the include
and library overrides in [the transcript](mpi.log.gz). See the existing
[Arm, signed gateway and SDL instructions](../cm5-join/) and
[mixed Arm and x86 setup](../cm5-mixed/).

## Results on the changed sources

* [Regular](final.log.gz) and [ASan/UBSan](san.log.gz) loopback runs
  each passed 25/25. No sanitizer diagnostics appeared in the
  [regular](final-logs.tar.gz) or [instrumented](san-logs.tar.gz) logs.
* [MPI logs](mpi-logs.tar.gz) cover nine verified maps, four rejection
  cases and six injected scenarios including the incorrect rank 1 result.
* [Five Arm](armfinal.log.gz) and [four mixed Arm/x86](mixed.log.gz)
  QEMU cases passed. Each case directory holds a JSON result, program
  digests and seven serial logs. Vulkan runs used software rendering.
* [Signed gateway](native.log.gz) passed [normal](native-normal.json)
  and [loss](native-loss.json) against the unchanged [board images](images.sha256).
  The gateway was rebuilt with the new stencil verifier.
* [Host](host.log.gz) passed including 32 live SDL checks and
  [duplicate boot rejection](same-boot-root.log.gz).
