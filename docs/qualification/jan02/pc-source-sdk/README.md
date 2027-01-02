# PC99 diagnostic disk from vendored kernel sources

[Criteria](criteria.txt) · [Target](../../../../mk/qualification.mk) · [Issue 468](https://github.com/jordanhubbard/agentos/issues/468)

Two builds produced the same [66 MiB disk](disk.sha256). The [first](trial.json)
used the ordinary environment. The [second](clean-no-installed.json)
pointed SEL4_SDK and MICROKIT_SDK at a nonexistent directory. Direct cmp
of the disks passed. Neither run extracted a previously prepared PC kit.

## Rebuild

Use a trusted Linux x86-64 checkout with the pinned vendor submodules,
Git object b5e3354c54a7556e016f0b9f215deb931fbbc0a8, offline Cargo
dependencies for both workspaces, [PC tools](../../jan01/usb-pcbuild/versions)
and the [kernel build prerequisites](../../../../.github/workflows/sdk-candidate.yml).
The [Python environment](../pi-sdk-rebuild/python-deps.txt) supplies the
upstream build dependencies. Work in a short private path without spaces.
The build uses the existing [CR2 patch](../../../../docs/x86-cr2-candidate.md).
It does not change any installed SDK, kernel or host package.

For this run the host compiler was newer than the [kernel tools](versions).
To reproduce the private toolchain with the Ubuntu archive keyring and
APT, use the [signed snapshot sources](sources.list), [versions](list)
and [hashes](packages.sha256). The snapshot disables metadata expiry
for this historical download and retains signature verification. The
[download](download.gz) used five workers. Missing apt parts directory
warnings refer to deliberately disabled host configuration.

    set -eu
    umask 077
    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
    lab=$(mktemp -d)
    pins="$PWD/docs/qualification/jan02/pc-source-sdk"
    mkdir -p "$lab/apt/lists/partial" "$lab/apt/cache/archives/partial" "$lab/packages"
    (
        cd "$lab/packages"
        export APT_CONFIG="$lab/apt/config"
        cat > "$APT_CONFIG" <<EOF_APT
    Dir::Etc::sourcelist "$pins/sources.list";
    Dir::Etc::sourceparts "-";
    Dir::State::lists "$lab/apt/lists";
    Dir::Cache "$lab/apt/cache";
    Dir::Etc::parts "-";
    Dir::Etc::main "-";
    Acquire::Languages "none";
    Acquire::Retries "1";
    EOF_APT
        apt-get update
        xargs -n1 -P5 /usr/bin/timeout 240 apt-get download < "$pins/list"
        sha256sum --strict -c "$pins/packages.sha256"
        for f in *.deb; do dpkg-deb -x "$f" "$lab/gnu"; done
        for triple in x86_64-linux-gnu aarch64-linux-gnu; do
            for tool in gcc cpp; do
                ln -s "$triple-$tool-13" "$lab/gnu/usr/bin/$triple-$tool"
            done
        done
    )
    export PC_SDK_BIN="$lab/gnu/usr/bin" PC_SDK_LIB="$lab/gnu/usr/lib/x86_64-linux-gnu"
    export CMAKE_POLICY_VERSION_MINIMUM=3.5 CMAKE_BUILD_PARALLEL_LEVEL=6
    export SDK_CANDIDATE_PYTHON="$(command -v python3)"
    unset AGENTOS_BUNDLE_SIGNING_KEY AGENTOS_MOK_SIGNING_KEY
    SEL4_SDK="$lab/absent" MICROKIT_SDK="$lab/absent" MGMT_RESULT="$lab/run" \
        make GUEST_OS=none rebuild-pc-source-disk
    cat "$lab/run/result.json"
    export PC_REBUILT="$lab/run/work/build/agentos-pc99.raw"

The [kernel build](sdk.gz) uses the project's sdk-candidate recipe.
The [package](package.gz) must match the published target SDK archive,
including normalized headers. The new target enforces the archive pin
even when the underlying packaging tool only warns. It also checks
[279 files](files.gz). The [export](export.gz) takes this fresh stage
as its SDK. The [original PC source kit digest](../../jan01/usb-pcbuild/SHA256SUMS)
must match before extraction. The [disk build](disk.gz) checks 17,706
inputs and all [six outputs](clean-no-installed.gz). The source archive
contains the locally built SDK. Keep it private. The signing seed is
public and provides no production authenticity. SDK logs retain RWX
link warnings. No formal assurance or OS gate claim follows.

## Checks

With MGMT_DEPS from the [PC rehearsal](../../jan01/usb-pcbuild/) set

    MGMT_RESULT="$lab/usb" make GUEST_OS=none test-rebuilt-pc-usb
    cargo test --locked --offline -p xtask --test management
    make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

[QEMU](usb-runtime.launch) matched the pinned [frame](pc.ppm.gz) and
all 64 bars in [5.304 s](display.json) without serial or network.
[Host](host.gz) passed with 771 xtask library tests and 221 ignored.
[Management](mgmt.gz) passed 90 with 122 ignored. These four challenges
each returned Make exit 2 in private scratch.

* Reuse a directory with an existing result.json. The [witness](existing.gz)
  remained unchanged.
* Override SDK_CANDIDATE_ARCHIVE_SHA256 with 64 zeroes in a new run.
  The [failure](wrong-pin.gz) preceded kit creation.
* Append one byte to board/x86_64_generic/release/include/sel4/sel4.h
  in a copy of the staged SDK. The [export](mutant.gz) refused it.
* Replace byte zero in a disk copy with x. [USB validation](bad.json)
  refused it before starting QEMU.

## Private SSH installer integration

Use the [option 4 prerequisites](../../jan01/ssh-menu/) and the
[source-built Pi disk and reader](../pi-source-disk/). Set PC_REBUILT
as above. Use the [pinned Arm virt diagnostic](../../jan01/arm-control-rebuild/)
for MGMT_ARM. The [answers](answers) select synthetic capacities
136315904, 251660288 and 201327104 bytes for QEMU. Do not use these
values on hardware. The operator private key and setup disk with its
host private key must remain private.

    export PI_REBUILT="$pi/work/pi.raw" MGMT_PROFILE=compact MGMT_ARM MGMT_DEPS USB_MODULE
    unset PAIR_INPUT MGMT_PUB INSTALLER_PRIVATE_EXPORT MEDIA_INVENTORY
    private=$(mktemp -d)
    export SSH_MENU_OUT="$private/setup"
    /usr/bin/timeout -k 10 1200 make GUEST_OS=none install-media < "$pins/answers"

[Provisioning](provision.json) binds both original source disk hashes.
The [first](previous-check.json) and [second](current-check.json)
enrollments and [rotation](rotation.json) passed. The administrative
PTY accepted its own operator. The other operator, wrong host pin and
reverse forwarding were refused. Replacing the setup disk cannot revoke
keys on old copies. These tests used isolated QEMU instances.

The [write](write.json) verified both virtual disk files by retained
identity and digest in 47.001 s including the checks. [Target receipts](targets.json)
show both PC boots and the Pi readback. [Operator](operator.json) and
[observer](observer.json) exercised stale access and revocation.
The [debug session](debug.json) had zero writable disks. Its
[session checks](sessions.json) detected loss and refused busy and
stale access. The [final installer receipt](setup.json) covers a private
QEMU-only setup with SSH. No resident SSH service is installed by this
profile. The observed UART belongs to Arm virt. The Pi image was read
but never executed. Neither physical acceptance nor cluster installation
nor public release clearance follows from these results.
