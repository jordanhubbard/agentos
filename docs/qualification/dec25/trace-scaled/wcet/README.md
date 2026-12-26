# Simulator kernel admission margin

[Criteria](criteria.txt) · [Results and motivation](../README.md)

The [pinned seL4 setting](https://github.com/seL4/seL4/blob/e60776acc31097ca063806c257f07a3ec05eacf8/config.cmake#L330-L341)
allows scaling the estimated kernel execution time in simulation.
The [minimum budget](https://github.com/seL4/seL4/blob/e60776acc31097ca063806c257f07a3ec05eacf8/include/kernel/sporadic.h#L34-L35)
is twice the [platform estimate](wcet-1.txt) times that scale.
The three builds test 20, 40 and 80 µs. This is a kernel-wide
change. It can cause earlier budget rejection and affects other
roles and timer behavior. No change to the ordinary SDK, kernel
hashes, agentOS schedule or qualification limits.

**None of nine pilots passed all costs.** All completed the pressure
protocol and deadlines. Table shows median rate loss / p99 increase
in percent. Thresholds remain strictly below 5 / 10 per scope.
The first digit identifies the multiplier.

|Boot|Direct|Batch|Combined|
|---|---|---|---|
|[1-1](1-1.log.gz)|12.2 / 7.8|5.07 / 26.04|4.97 / 26.03|
|[1-2](1-2.log.gz)|6.85 / 4.05|1.03 / 2.44|0.89 / 2.44|
|[1-3](1-3.log.gz)|-2.38 / 39.4|56.04 / -40.16|55.94 / -37.48|
|[2-1](2-1.log.gz)|-5.57 / -91.39|53.41 / 18.92|62.53 / 18.86|
|[2-2](2-2.log.gz)|-20.42 / -5.03|6.82 / 26.69|6.69 / 26.44|
|[2-3](2-3.log.gz)|8 / -0.43|0.67 / 48.79|0.78 / 48.85|
|[4-1](4-1.log.gz)|-1.51 / 1430.43|1.99 / -15.85|2.1 / -15.81|
|[4-2](4-2.log.gz)|-11.17 / 1.31|3.86 / 24.84|4.33 / 24.65|
|[4-3](4-3.log.gz)|0.03 / 11665.72|5.02 / -0.7|5.25 / 23.96|

## Provenance and limits

Same host, QEMU, Arm board and workload as the requester experiments.
Use the [one-board build recipe](lab.mk) derived from tools/sdk/candidate.mk
at 5dae9a46. It checks out the pinned seL4 and Microkit commits,
applies the repository CR2 patch and seeds the scale before invoking
the vendored Microkit builder. It produces experimental kernels.
No release candidate check or proof applies to these builds.
The generated release configurations [1](1.json), [2](2.json),
[4](4.json) match the ordinary kernel JSON except for the selected
scale. The scale-one kernel binary differs from the published SDK.
Do not attribute differences from earlier published-SDK runs to the
scale. No register observer was used here.

[Embedded kernel comparison](embedded.txt) gives scale, offset,
length, image SHA-256 and kernel SHA-256. Before each launch the
local SDK files were checked against the build's hashes. The image
was hashed after every launch. The kernel span of the final image
per build was also compared byte for byte with its SDK kernel.
The replay checks the stored comparisons and image identities. It
cannot reconstruct or authenticate binaries absent from the archive.
Use the original SDK for ordinary qualification.

## Reproduction

Use isolated trees at the base revision, with the submodules populated.
Use an absolute PROOF path to this directory and a fresh absolute WORK.
The host used [Ubuntu cross packages](packages.sha256) extracted under
a private prefix via apt-get download and dpkg-deb -x, GCC 15.2.0,
binutils 2.46, CMake, Ninja, dtc, xmllint and the [SDK environment](env.log)
from tools/sdk/python-requirements.txt. The [first build](build1.log.gz)
failed on missing xmllint. Installing libxml2-utils in the private
prefix and starting from fresh directories fixed the build. Put the
cross binaries and SDK environment on PATH and the private cross
binutils shared library directory on LD_LIBRARY_PATH. Run once
per k=1,2,4 at the repository root in separate build trees.

    export CMAKE_BUILD_PARALLEL_LEVEL=6
    make -f "$PROOF/lab.mk" build-lab WCET="$k" SDK_CANDIDATE_REPO="$PWD" \
        SDK_CANDIDATE_DIR="$WORK/build${k}b" \
        SDK_CANDIDATE_MICROKIT_SOURCE="$PWD/vendor/microkit" \
        SDK_CANDIDATE_SEL4_SOURCE="$PWD/vendor/sel4" \
        SDK_CANDIDATE_PYTHON="$(command -v python3)"
    gzip -dc "$PROOF/$k.patch.gz" | patch -p1
    export SEL4_SDK="$WORK/build${k}b/microkit/release/microkit-sdk-2.3.1-agentos-e60776ac-cr2"
    export SEL4_SDK_VERSION="lab-wcet-$k"
    d=board/qemu_virt_aarch64/release
    (cd "$SEL4_SDK" && sha256sum "$d/elf/sel4.elf" "$d/lib/microkit.ld" "$d/include/kernel/gen_config.h") >"$WORK/$k.sha256"

Start with no prior board build in each private tree. Use the regular
host toolchain for agentOS. Restore the matching SEL4_SDK and
SEL4_SDK_VERSION in each tree. The private patch asserts the requested
scale at compile time and labels the launch and serial output. Use
the following sequence of k values with increasing round numbers n
for each profile, 1 2 4, 4 1 2, 2 4 1.

    (cd "$SEL4_SDK" && sha256sum -c "$WORK/$k.sha256") || exit 1
    tag="$WORK/$k-$n"
    rc=0
    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300 >"$tag.log" 2>&1 || rc=$?
    echo "$rc" >"$tag.rc"
    gzip -nc "$tag.log" >"$tag.log.gz"
    img=_build/qemu_virt_aarch64/agentos.img
    sha256sum "$img" >"$tag.sha256"
    read off len < <(od -An -tu4 -j16 -N8 "$img")
    cmp "$SEL4_SDK/$d/elf/sel4.elf" <(dd if="$img" bs=1M skip="${off}B" count="${len}B" status=none)

For a fresh replay put these receipts in SCHED_WORK/wcet along with
each matching kernel/gen_config.json as k.json and the three checked
comparison rows in embedded.txt. Run the [parent replay](../README.md)
from the updated revision.
