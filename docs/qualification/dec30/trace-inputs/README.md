# Rechecking trace pressure boot inputs

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Baseline](base) · [Runner](../../../../xtask/src/cmd_test.rs) ·
[File checks](../../../../xtask/src/trace_image.rs) · [Regression](../../../../xtask/tests/trace_inputs.rs)

## Result

The [baseline](before.gz) printed PASS and exited zero after the staged
[system image changed](before.action). It checked the staged bytes only
before boot. The CPU comparison already checked again after boot but its
reader could follow a symlink or wait for a FIFO writer.

The ordinary launcher now retains the identity until QEMU exits. A
successful protocol run also requires matching SHA-256 digests at the
end, before the final verdict. This leaves guest measurements and serial
capture intact. Both paths open the final file without following links
and with nonblocking flags. Staging and hashing check the opened file,
require a nonempty regular file and read at most its observed length
plus one byte. Staging creates a new private copy. A changed byte count
fails the operation. Filesystem delays and the initial file size have
no independent wall-time or storage guarantee.

The trusted host account still controls the path and its ancestors.
An identical regular copy, transient replacement followed by restoration,
or changes before the first digest can escape detection. The check
cannot attest which bytes QEMU actually consumed. No new guest authority,
OS code or tracing costs are implied.

| Live change after launch | Transcript | Outcome |
|---|---|---|
| [Changed image](after.action) | [after](after.gz) | Make 2, changed digest |
| [Loader FIFO](fifo.action) | [fifo](fifo.gz) | Make 2, invalid file without a writer |
| [Same bytes through a symlink](symlink.action) | [symlink](symlink.gz) | Make 2, link refused |
| [Removed loader](missing.action) | [missing](missing.gz) | Make 2, missing file |

All four retained the 100 paired serial samples marker and final
withheld-page fault confirmation. [Two-boot integration](integration.gz)
first passed the unchanged board protocol, then rejected the substituted
image after the same guest checks. The unmodified run missed direct p99
(+23.52%) and batch and combined median throughput (10.41% and 15.31%
loss). Keep the strict 30-boot requirement open.

## Reproduction

Use the [previous SDK and toolchain](../trace-quarter/versions) on Linux
with QEMU Arm virt, Cortex-A57 TCG and no guest OS. Set SEL4_SDK and
MICROKIT_SDK to the same SDK. Use a private checkout and cached crates.

    export CARGO_NET_OFFLINE=true TMPDIR=/var/tmp
    /usr/bin/timeout -k 10 900 taskset -c 16-23 make -j4 test-trace-inputs QEMU_TEST_TIMEOUT=300
    make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
    make GUEST_OS=none qualification-trace-quarter-replay qualification-trace-retained-burst-replay qualification-trace-bounded-replay

The integration target creates a dedicated private directory for the
second boot. To repeat the individual interventions run the command
below from this revision or the recorded baseline in a disposable tree.

    run=$(mktemp -d)
    TMPDIR="$run" /usr/bin/timeout -k 10 420 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300 >"$run/out" 2>&1 &
    job=$!
    until grep -q '^\[xtask:test\] QEMU pid=' "$run/out"; do
        kill -0 "$job" || break
        sleep .1
    done
    sleep 2
    set -- "$run"/agentos-trace-*/_build/qemu_virt_aarch64
    test "$#" = 1 && test -f "$1/agentos.img" && (
        sha256sum "$1/agentos.img"
        printf changed > "$run/new" && mv "$run/new" "$1/agentos.img"
        sha256sum "$1/agentos.img"
    )
    wait "$job"

For the other cases substitute one operation inside the subshell per
fresh run. Move loader.elf into the empty scratch directory, replace it
by a FIFO, or move agentos.img there and symlink its old path to the
moved file. The files in the checkout's build directory remain intact.

[Initial host run](host.gz) exited 2 on Rust formatting despite all 664
focused tests passing. [After formatting](host-final.gz) and
[with the integration target](host-all.gz) the full host suite exited
zero with 664 focused tests passed and 145 ignored. These include growth
and truncation during transfer, both FIFO positions and identical-byte
links. [Replay](replay.gz) passed including preservation of prior cost
failures and rejection of altered authority. Adjacent rc files record
exit status. Some runs overlapped host tests on separate affinities.
