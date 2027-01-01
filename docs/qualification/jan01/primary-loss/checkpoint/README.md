# Isolate the writable-mapping seal test

The parallel [host run](../finalhost.gz) returned EBUSY on the second
freeze after unmapping. The [exact test](../isolated.gz) and a
[second host suite](../retryhost.gz) passed before the test change.
The cause of the particular failure was not captured.

The [probe](inherit.c) uses an anonymous disposable memfd. A fork while
the test has a writable shared mapping gives the child another mapping.
Even after closing the child's fd and unmapping in the parent, a writable
mapping exists until the child exits. The [result](../witness.gz) shows
EBUSY before and successful sealing after reap.

    work=$(mktemp -d)
    cc -std=c11 -Wall -Werror docs/qualification/jan01/primary-loss/checkpoint/inherit.c -o "$work/inherit"
    timeout 5 "$work/inherit"
    cargo test --locked --offline -p xtask --lib -- --exact cmd_test::qualification::handoff::checkpoint::backing::seal_excludes_shared_mappings_and_old_writers
    make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

Run that one test in a bounded process with no other tests forking
during the mapping. Require exactly one passing test in the subprocess.
All existing rejection and post-unmap assertions remain. Neither
production freeze logic nor any seal requirement changed.
[Exact](after.gz) and [parallel](parallel.gz) passed.
