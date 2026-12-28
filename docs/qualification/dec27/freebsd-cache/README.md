# FreeBSD DVD reuse and isolation coverage during archive outages

[Issue 528](https://github.com/jordanhubbard/agentos/issues/528) ·
[Criteria](criteria.txt) · [Versions and digests](versions.txt) ·
[Hosted outage](https://github.com/jordanhubbard/agentos/actions/runs/52196187811/job/161408169483)

The [block job](../../../../.github/workflows/ci.yml) restores just the
DVD under the normal ISO cache. The key includes the [profile](../../../../guest-profiles/freebsd.toml)
hash. Every hit still goes through make fetch-guest and SHA-256 verification.
A miss uses the original HTTPS archive. Only a successful stage on a main
push can populate the shared cache. The optional restore and save steps
each have ten minutes. See [GitHub cache scope](https://docs.github.com/en/actions/reference/workflows-and-actions/dependency-caching)
and [separate restore and save](https://github.com/actions/cache).
A cold runner still needs the archive. If a restored ISO fails its digest,
inspect the run and evict the affected cache before retrying.

Staging remains mandatory with a 60-minute limit. A failed stage runs
the nine independent Buildroot probes serially and leaves CI failed.
The normal 30/30/10-minute steps and 120-second probe limits are unchanged.
The [18 commands](commands.txt) from make -n matched the parent byte for
byte. The [Make prerequisites](../../../../Makefile) avoid duplicating them.

## Local reproduction

Use the four-board SDK in [the lab setup](../source-tcg/#regression-checks)
and a verified DVD in ~/.cache/agentos/isos. Leave ISO overrides unset.

    bad=$(mktemp -d)
    echo corrupt >"$bad/FreeBSD-15.0-RELEASE-arm64-aarch64-dvd1.iso"
    AGENTOS_ISO_DIR="$bad" make fetch-guest GUEST_OS=freebsd

[Staging](invalid.log.gz) returned 2 on SHA-256 mismatch. Then run

    AGENTOS_ISO_DIR="$bad" taskset -c 0-15 make -j1 test-block-isolation-buildroot test-network-isolation-buildroot test-virtualizer-authority-buildroot QEMU_TEST_TIMEOUT=120
    AGENTOS_MEDIA_STALL_SECONDS=120 make fetch-guest GUEST_OS=freebsd
    taskset -c 0-15 make test-block-isolation QEMU_TEST_TIMEOUT=120
    taskset -c 0-15 make test-network-isolation QEMU_TEST_TIMEOUT=120
    taskset -c 0-15 make test-virtualizer-authority QEMU_TEST_TIMEOUT=120

[Buildroot subset](fallback.log.gz) passed 9/9. The [valid DVD](stage.log.gz)
passed with an existing extraction. The full suite observed all eight
[block](test-block-isolation.log.gz) and eight [network](test-network-isolation.log.gz)
VMM faults, plus both [authority](test-virtualizer-authority.log.gz) decisions.
These AArch64 QEMU probes exercise VMM slots before guest execution.
They cannot establish guest OS compatibility, fresh download or hosted cache reuse.

[make test-host](cache-host.log.gz), [make GUEST_OS=none policy-check](cache-policy.log.gz)
and actionlint -shellcheck='' .github/workflows/ci.yml passed locally.
