# Source-built Pi SDK and admission image comparison

[Criteria](criteria.txt) · [Reproduce](reproduction.md) · [First build](original.json) · [Clean repeat](final.json) · [Issue 468](https://github.com/jordanhubbard/agentos/issues/468)

**Do not substitute this build for the published SDK.** The source-built
Pi 5B debug admission image is 2,825,196 bytes, the expected length.
It differs from the [keyboard image](../pi-notices/result.json).
The [comparison](final-compare.gz) completed and the [strict verification](final-verify.gz)
returned Make exit 2. Both builds report passed=false.

The [reader](../../../../xtask/tests/management/pi_sdk.rs) stages the
[pinned sources and board files](../pi-notices/) before running upstream
build_sdk.py. It builds the x86-64 GNU host tool, AArch64 loader, monitor,
kernel, library and initialiser, then compiles and links all five admission
PDs with the kit's own build recipe and sources. The historical
[SDK workflow](https://github.com/seL4/microkit/blob/ec86afdcd662b5976d11d4994acf1b11a2979882/.github/workflows/_sdk.yaml)
used a different host and Nix environment. Here the unpatched build runs
on Linux with Arm GNU 15.2.Rel1 and Rust 1.94.0. See [versions](versions).

| Compared to the SDK archive | Whole file | Flat binary | .text |
|---|---|---|---|
| gen_config.h | same | — | — |
| loader.elf | different | same | same |
| monitor.elf | different | same | same |
| sel4.elf | different | different | different |
| initialiser.elf | different | different | different |
| libmicrokit.a | different | — | — |

Flat bytes use llvm-objcopy -O binary. This omits metadata such as
permissions and entry points. [Build logs](final-build.gz) include
linker warnings about RWX LOAD segments for kernel.elf and loader.elf.
Runtime page permissions were not measured.

## Controlled image comparison

Keep the rebuilt host tool and all linked PDs fixed. Copy the rebuilt
SDK into four private directories, substitute the indicated ELF files
from the authenticated published archive, and repack. Both runs gave
the same results. Hashes below are prefixes of the full JSON values.

| Published ELF substitutions | Image SHA-256 prefix | Matches installer |
|---|---|---|
| None | 63f3eacbbf3e | No |
| Kernel | 734c1fe6c026 | No |
| Initialiser | abb5d01f5ed7 | No |
| Both | 1cfe15c839bd | Yes |

The two substitutions together suffice for this payload. They do not
prove source equivalence, executable compatibility, hardware behavior,
or the cause of the differences. The [two](original-members.sha256)
[sets](final-members.sha256) of library object hashes match each other
despite different archive bytes. Clean builds used the same path after
moving aside the first result. Different build paths produced different
image hashes during investigation. Do not use these candidate hashes as
deployment pins. No board image or production policy changed.

## Failures and regression checks

The [first attempt](pilot.gz) lacked PyYAML and the [second](second.gz)
lacked a host dependency after a target-only fetch. Fetching the full
lock and using the seL4 environment allowed a [Linux cross-GCC build](third.gz).
An exploratory [Cargo path remap](remap.gz) still left the initialiser
different. The manual host tool build used the [wrong package name](tool.gz)
before [microkit-tool](tool-correct.gz) succeeded. The final targets
use upstream tool selection and the unmodified sources.

An [altered kernel archive](reject.gz) failed before build. The
[comparison regression](check.gz) accepted a copy, rejected a missing
loader and detected an appended byte despite identical .text. The
[notice export](notices.gz) matched its original receipt.
[Management](regression.gz) passed 90 tests with 119 ignored and
[host checks](test-host.gz) passed including 771 library tests with
221 ignored. No QEMU boot, hardware installation or formal verification
was attempted for these candidate images.
