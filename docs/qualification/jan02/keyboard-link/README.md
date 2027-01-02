# Link inputs for the two private keyboard installers

The [Ubuntu source notices](../installer-notices/) cover glibc and several
other packages. They omit **gcc-15**, whose static libraries supplied
members to both the Linux init program and the Daemonarchy menu.
A dependency list from the ELF dynamic section alone would miss these
inputs. This [review](criteria.md) adds an offline inventory and a
private notice export for the two [source keyboard builds](../source-keyboard/).

[AgentOS base](base) · [Private frontend](receiver) · [Toolchain](versions) ·
[Diagnostic build](diag.gz) · [Admission build](pair.gz) · [Output pins](outputs.sha256)

Both complete setup disks and both initrds compared byte for byte with
the earlier private files. The new linker maps stayed outside the images.
The two builds produced identical lists of linker inputs per program.
The corresponding init and menu binaries differ between profiles.
The writer binary is identical.

| Program | libc.a | libgcc.a | libgcc_eh.a | libstdc++.a | libm-2.43.a |
|---|---:|---:|---:|---:|---:|
| [init](init.inputs.gz) | 526 | 6 | 3 | 0 | 0 |
| [agentos-install](agentos-install.inputs.gz) | 625 | 6 | 3 | 89 | 3 |
| [agentos-write](agentos-write.inputs.gz) | 0 | 0 | 0 | 0 | 0 |

Counts are GNU ld archive inclusion records per link. Section garbage
collection can later discard code. LOAD records also cover startup
objects, linker scripts and libraries opened during resolution. For
example the writer link opened libgcc_s.so.1 from gcc-16. Its direct
[ELF dependencies](needed) list libcrypto.so.3, libzstd.so.1 and libc.so.6.
Neither static program has a NEEDED entry.

The [inventory](packages.tsv) binds 23 resolved system paths to file
SHA-256, binary package, installed version, source package, source
version and local copyright file SHA-256, in that order. The [map
comparison](Makefile) preserves order, repeated LOAD records and member
names. It normalizes only the random compiler object names under
/var/tmp. The inventory resolves system LOAD paths under /usr and
/lib64. The [frontend pins](frontend.sha256) cover the separate menu,
patch, build recipe, visual sources and Daemonarchy license.
The [private export](notices.sha256) includes that license and seven
installed package copyright files. No private notice text ships here.

## Reproduce on the trusted builder

Use the private frontend at the recorded commit and the absolute input
paths from its boot/SOURCE.md. Set AOS to the clean agentOS checkout
and PREP to that frontend. Use a private filesystem with several GiB
free, no spaces in paths and no attached physical test devices.
The test uses local package records and GNU tools. No SSH key is needed.

    set -eu
    umask 077
    export AOS PREP MGMT_DEPS MGMT_DRIVER_ROOT USB_MODULE USB_ADMISSION_INPUT
    export ARM_FIRMWARE BOOT_DISKS PI_READER
    export BOOT_RECEIPT="$PREP/evidence/boot/provision.json"
    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true MGMT_PROFILE=compact
    unset MGMT_PUB INSTALLER_PRIVATE_EXPORT RENDER STOCK PAIR_KIT KIT_ARCHIVE
    export LAB="$(mktemp -d)"
    mkdir "$LAB/maps" "$LAB/mapp"
    OUT="$LAB/diag" timeout -k 10 180 make -C "$PREP" source-boot-image \
      CC="cc -Wl,-Map=$LAB/maps/" CXX="g++ -Wl,-Map=$LAB/maps/"
    OUT="$LAB/pair" timeout -k 10 240 make -C "$PREP" source-pair-image \
      CC="cc -Wl,-Map=$LAB/mapp/" CXX="g++ -Wl,-Map=$LAB/mapp/"
    cd "$AOS/docs/qualification/jan02/keyboard-link"
    timeout -k 10 120 make test
    timeout -k 10 60 make notices
    pins="$PWD"
    (cd "$LAB/notices" && sha256sum --strict -c "$pins/notices.sha256")

The [tests](test.log) compare all six executable files against the
initrds and check disk, executable and archive pins. They reject a
removed C++ member record, changed init program, substituted package
digest and altered license. A second export fails without replacing
the original notices. Use a fresh LAB for another export. The
[first test](first.gz) correctly rejected a missing member but expected
different wording from cmp. It now checks a diagnostic from Make.

This evidence assumes a trusted, stable build host, compiler, package
database, local paths and maps. It cannot authenticate the origin of
the installed packages. Compiler headers, BusyBox internals, bootloader,
kernel, board payloads and the SSH setup profile need separate review.
The notice files alone establish neither corresponding source completeness
nor public redistribution clearance. No physical installation was run.

The same test passed from a fresh Git archive. The [host suite](host.gz)
also passed with 774 focused tests and 224 ignored. Run
`make -j4 GUEST_OS=none test-host BUILD_TMP_DIR="$(mktemp -d)"` at the
agentOS root. This inventory adds no target or installer runtime code.

The [GCC archive check](../keyboard-gcc/) independently verified all nine GCC inputs and their notice providers against Ubuntu snapshot packages.
