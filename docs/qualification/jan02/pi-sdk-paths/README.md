# Pi 5B admission image reproducibility

[Criteria](criteria.txt) · [Previous build](../pi-sdk-rebuild/) · [Source pins](../pi-notices/) · [Issue 468](https://github.com/jordanhubbard/agentos/issues/468)

The test targets the keyboard kit's rpi5b_2gb/debug agentos.img. It runs
on Linux x86-64 in disposable directories. The pinned SDK supplies the
reference and the replacement controls. The measured image uses the
source-built Microkit tool, board components and five freshly linked
admission PDs. The unmodified repack must match before reporting.
The comparison retains the expected hashes from the existing kit.

## Why the build settings matter

* [Standard](baseline.json) retains the original comparison. The compiler
  embeds absolute paths in seL4 diagnostics and Rust panic locations.
  The [path-only run](paths.json) remaps seL4, Microkit, Cargo and the
  generated sel4-sys directory during compilation. The paths are literal
  debug strings from the reference, never filesystem destinations.
  Kernel flat bytes match. The initialiser still differs.
* A target-only Rust metadata argument for rkyv changes symbol
  disambiguation. In this build the panic data order and references
  then match. [First](first.json), [repeat](image.json) and
  [strict](layout-strict.json) all failed image identity even with all
  four flat binaries matching. Each image differed at byte 2527577
  (one-based) from the reference-matching control. See [ELF details](offset.txt).
* The initialiser ELF header starts at image offset 0x269130. Its
  section table offset at +40 was 0x302a8 instead of 0x30290.
  The Linux linker emitted a shorter .comment and the symbol string
  table was longer. The [compiler wrapper](../../../../xtask/tests/management/pi_rustc.rs)
  queries bundled rust-lld, keeps its version and full revision and
  abbreviates its checkout path to rust-lang via LLD_VERSION at link
  time. This changes the aligned offset without editing the ELF or image.

These are empirical settings for this one locked toolchain and board.
They do not reconstruct the historical build environment or demonstrate
that the original publisher used these flags.

## Results and reproduction

[Build one](final-one.json) and [different root](final-longer-root.json)
both reproduced all 2,825,196 bytes by SHA-256
`1cfe15c839bd0d8676557b88561f7eff410e7e6ad4b99bdf58c8205e07b4f0d5`.
Direct cmp between builds succeeded. The [ELF](final-one.txt) now has
e_shoff 0x30290. The [path control](final-paths.json) still differs.
The SDK verdict stays false in both matching runs. Only gen_config.h
matches as a whole file. All four ELF flat dumps and .text match.
The four ELF files and libmicrokit.a differ in full. See the
[build log](final-one-build.gz) for the inherited RWX warnings.

Use the [same toolchain, inputs and environment](../pi-sdk-rebuild/reproduction.md)
and fresh result paths. Use an absolute lab path without spaces or equals.
Run from the agentOS root.

    MGMT_RESULT="$lab/baseline" make GUEST_OS=none compare-pi-sdk-rebuild
    MGMT_RESULT="$lab/paths" make GUEST_OS=none compare-pi-sdk-paths
    MGMT_RESULT="$lab/one" make GUEST_OS=none verify-pi-admission-image
    MGMT_RESULT="$lab/longer-root" make GUEST_OS=none verify-pi-sdk-layout
    cmp "$lab/one/work/admission/agentos.img" "$lab/longer-root/work/admission/agentos.img"

The two compare targets return zero for a completed comparison. The image
target requires payload identity and the unmodified repack. The strict
layout target additionally requires all six whole files and returned
[exit 2](final-longer-root.gz). Check comparison.json for the two verdicts.
result.json passed always describes the strict verdict. To reproduce the
one-byte failure, omit the initialiser LLD_VERSION branch in the wrapper
in an isolated copy and run the image target again.

[Change detection](changed.gz) passed via make GUEST_OS=none test-pi-sdk-comparison.
[Management](mgmt.gz) passed 90 with 121 ignored via cargo test --locked
--offline -p xtask --test management. [Host](host2.gz) passed via
make GUEST_OS=none -j4 test-host with a fresh BUILD_TMP_DIR (771 xtask
library tests passed, 221 ignored). These are build checks only. No
deployment input changed. The media still needs distribution review
and physical boot, installation and isolation tests.
