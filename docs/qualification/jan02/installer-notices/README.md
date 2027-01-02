# Offline Ubuntu notice review for keyboard setup

[Criteria](criteria.txt) · [Binary and source mapping](packages.json) ·
[Output hashes](SHA256SUMS) · [Common text pins](../../../../boards/installer/common-licenses.sha256)

See the [keyboard link inventory](../keyboard-link/) for static GCC inputs
and the private frontend notice export.

Use the [standard keyboard setup source bundle](../../jan01/usb-sources/)
on a trusted Ubuntu builder with the same offline prerequisites and
/usr/share/common-licenses from base-files 14ubuntu6.3. Allow several
GiB of scratch space. Set INSTALLER_SOURCES to the absolute directory
of 35 verified archive and index files. No network or device needed.

    set -eu
    umask 077
    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
    export MGMT_RESULT="$(mktemp -d)/review"
    make GUEST_OS=none export-installer-notices
    expected="$PWD/docs/qualification/jan02/installer-notices"
    cmp "$expected/SHA256SUMS" "$MGMT_RESULT/notices/SHA256SUMS"
    (cd "$MGMT_RESULT/notices" && sha256sum --strict -c SHA256SUMS)

Require exit zero and passed=true in result.json. Preserve that file
with notices/ for review. Match each source key in packages.json to
its SOURCE.copyright file. Common texts are copied under common-licenses/
from a fixed list, independently hashed after staging. The tool opens
no paths derived from prose. Revisit the list when package pins change.

The [first final export](final.gz) and [repeat](repeat.gz) produced
identical directories. The [independent check](independent) compared
each notice against its packaging tar member or, for linux, the added
debian/copyright lines of the source diff. Nine distinct literal
/usr/share/common-licenses/ references matched the list. No notice
text, package source, installer binary or key is published here.

The [prior unpack](before.gz), [new unpack](unpack.gz), both exports
and [offline verification](verify.gz) produced identical result.json.
The four runs extracting trees also matched unpacked.json. The
[extraction logs](extract.gz) retain uploader signature warnings and
the linux-signed version warning. Authentication relies on pinned
Ubuntu archive signatures and index digests. A same-length edit of
the BusyBox descriptor [failed](rejected.gz) before notices appeared.
The [management suite](unit.gz) passed 89 tests with 116 ignored
including separate checks for absent, altered and symlinked text
inputs among the passing tests. The [host suite](host.gz) passed
including 771 library tests with 221 ignored.

    cargo test --offline --locked -p xtask --test management
    taskset -c 0-7 make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

This records source package notices for the listed keyboard setup
inputs only. It does not establish a complete binary dependency inventory,
a source rebuild, or clearance for public distribution. Review static
dependencies, board firmware, U-Boot, seL4, SDK, agentOS and the
separate SSH profile independently. Keep enrollment secrets private.
