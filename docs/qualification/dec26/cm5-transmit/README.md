# Independent request progress in the CM5 pool

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Coordinator](../../../../tools/cm5-pool/network.c) ·
[Tests](../../../../tools/cm5-pool/test_network.c)

The [ElixirSSI comparison](../cm5-elixirssi/) motivates keeping eligible
workers busy while one pure task is outstanding. The previous coordinator
waited inside each TLS send, even when other replies were ready.

On eefa6b51 with the [test patch](before.patch.gz), worker 1 stopped
after the map 5 header, before consuming its 8193 input words. The test
requested 2048-byte socket buffers on the receiving and sending ends
to force backpressure on loopback. [Zero tiles](before-root.log.gz)
had retired when that write failed. The result was eventually correct
but the [progress assertion failed](before.log.gz). The first edit also
had a [compile error](compile.log.gz) in a preprocessor guard, corrected
before running regressions.

The coordinator now keeps a header and send cursor per worker. It polls
for the direction OpenSSL requests and retries with the same bytes.
Input is immutable until return. The three-second request deadline
and 30-second overall tile deadline both start at assignment. The wire
format, retry budget and seL4 authority are unchanged.

| Linux loopback case | Other tiles completed with send pending | Fate of worker 1 |
|---|---:|---|
| [blocked-send](blocked-send-root.log.gz) | 23/23 | Removed after send failure. One retry elsewhere. |
| [resume-send](resume-send-root.log.gz) | 23/23 | Continued by the harness after observing progress. One completion, zero retries. |

Both runs check all nine maps against reference outputs. A completion
counts a validated result, independent of how much computation occurred
on a disconnected worker. Only side-effect-free work can be retried.
Synchronous storage, coordinator CPU and shared network capacity still
affect latency. This measures progress under socket backpressure, with
no claim about physical Gigabit Ethernet throughput or VideoCore.

## Reproduction

    export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    taskset -c 16-31 make qualification-cm5-network CM5_LAB="$(mktemp -d)"
    taskset -c 0-15 make qualification-cm5-network CM5_LAB="$(mktemp -d)" \
      CM5_NET_CC='gcc -O1 -g -std=c11 -Wall -Wextra -Werror -fopenmp -fsanitize=address,undefined -fno-sanitize-recover=all -fno-omit-frame-pointer'
    make test-host test-cm5-same-boot CM5_LAB="$(mktemp -d)" REMOTEOS_SDL_BIN="$work/sdl/remoteos-sdl"

Use the [same Arm, signed gateway and SDL setup](../cm5-join/).
For the negative control apply the decompressed patch to a separate
eefa6b51 checkout with git apply and run the first command there.

## Regression evidence

* [Regular](final.log.gz) and [ASan/UBSan](san.log.gz) builds each passed
  21/21 loopback cases. The [regular](final-logs.tar.gz) and
  [sanitized](san-logs.tar.gz) process logs contained no sanitizer diagnostics.
* [Host tests](host.log.gz) passed including 32 live SDL checks and
  [duplicate boot rejection](same-boot-root.log.gz).
* [Arm QEMU](armfinal.log.gz) passed all five seven-VM runs. The
  capacity, ordinary, loss, vulkan and vulkan-loss directories contain
  serial captures, hashes and results. Vulkan uses software rendering.
* [Signed gateway](native.log.gz) passed [normal](native-normal.json)
  and [loss](native-loss.json) with 144 tiles each. Killing board 2
  required one retry. Rebuilt host programs used the existing
  [board image](../cm5-auth/images.sha256), checked against
  [this run](images.sha256). No new kernel or hardware claims.
