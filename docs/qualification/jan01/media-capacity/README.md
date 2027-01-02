# Media capacity contract

[Issue 468](https://github.com/jordanhubbard/agentos/issues/468) · [Predicate](../../../../xtask/src/media_capacity.rs)

Provisioning, USB fitting and the receiver allow whole 512-byte sectors
through 128 GiB inclusive. The minimum still belongs to the caller.
The PC and Pi receiver minima are 66 and 96 MiB. Setup starts at 128 MiB.
Provisioning retains its text parser. The numeric check is portable since
provisioning also builds outside the Linux-only transfer module.
The receiver exposes the same predicate to the Linux management harness.
Two diagnostic strings preserve the exact previously printed expressions.

Before extraction, [provision](before-provision.gz), [fit](before-sizes.gz)
and [CLI](before-unpack.gz) passed. An earlier [filter](before-fit.gz)
matched zero tests. Use the qualified path below. The [new boundaries](characterization.gz)
also passed before consolidation. The [updated receiver](new.gz),
[provision](after-provision.gz), [fit](after-fit.gz) and [backup GPT
corruption](after-corrupt.gz) passed in the development checkout.
The CLI rejected PC=0 and Pi=0 with status 1 and byte-identical errors
(see pc.before, pc.after, pi.before and pi.after). No physical media.

    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
    make GUEST_OS=none test-media-unpack
    cargo test --locked --offline -p xtask --lib require_bounded_sector_count
    cargo test --locked --offline -p xtask --test management -- --exact local::fit_setup::sizes
    cargo test --locked --offline -p xtask --test management -- --ignored --exact local::fit_setup::corrupt_backup
    make -j4 GUEST_OS=none test-host BUILD_TMP_DIR="$(mktemp -d)"

In a separate checkout at the PR base plus this change,
[host and unpack](host.gz) passed together. The focused xtask library
suite passed 754 with 214 ignored. Both media tests ran and passed.

    taskset -c 16-23 make -j4 GUEST_OS=none test-host test-media-unpack BUILD_TMP_DIR="$(mktemp -d)"
