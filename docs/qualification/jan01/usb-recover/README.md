# Cold recovery after an unanswered Arm STATUS

[Criteria](criteria.txt) · [QEMU setup](../usb-persist/) ·
[Implementation](../../../../xtask/tests/management/saved.rs) ·
[Physical scope](https://github.com/jordanhubbard/agentos/issues/468)

Use a new disposable PAIR_STATE with the same prerequisites as the setup
above. These are destructive **fault injections into that test pair**.
No physical disk or network service participates. Use Bash.

Run the fence command with the observation settings in the function below
scoped to its callers. If exported by an earlier experiment, unset them
first. The saved-pair harness rejects conflicting probes before creating a
boot directory or submitting work. The fence target supplies its own port
and queue observation settings.

    unset AOS_PAUSE_TRIAL AOS_LATE_FLAGS AOS_LATE_TX AOS_PORT_AUDIT AOS_QUEUE_AUDIT

    export PAIR_STATE="$(mktemp -d)/state"
    coordinated() {
        AOS_PAUSE_TRIAL=coordinated AOS_LATE_TX=1 AOS_PORT_AUDIT=1 \
        AOS_QUEUE_AUDIT=1 AOS_LATE_FLAGS=1 make GUEST_OS=none "$@"
    }
    coordinated install-qemu-pair
    make GUEST_OS=none fence-qemu-pair
    make GUEST_OS=none check-qemu-pair     # must refuse
    coordinated recover-qemu-pair
    make GUEST_OS=none check-qemu-pair
    make GUEST_OS=none recover-qemu-pair   # must refuse
    make GUEST_OS=none fence-qemu-pair
    make GUEST_OS=none boot-qemu-pair      # must refuse
    coordinated recover-qemu-pair
    make GUEST_OS=none check-qemu-pair
    cargo test --locked --offline -p xtask --test management
    make GUEST_OS=none test-host

A successful fence test requires a **failed boot**. The pair committed both
workload receipts before the Arm target was stopped. The first helper
timed out (142), the next helper refused the uncertain exchange (1), and
the independent read timed out (143, zero of 39 bytes). The observer found
all eight request bytes still queued. The supervisor killed and waited for
the stopped process. The first Arm target had already been reaped during
restart. Explicit kill and wait checks also cover the PC target and both
managers. Historical PIDs are evidence only. Recovery never signals them.

The ordinary path refuses a terminal fence. Explicit recovery validates
the receipts, identities, inventory, journal and earlier challenges before
starting new managers and targets. It verifies the same disk files again
after use. Each manager rejects its predecessor's boot identity, a completed
request and an unconfirmed reservation before new work is accepted. A new
generation references the failed one. The old result stays false. Missing
exit evidence, partial runs and the older [misses](../usb-persist/) remain
ineligible. A separate early invocation during installation failed closed.

The standard saved boot can also record a fence on an exact zero-byte
reader timeout following guard refusal. That boot still returns failure.
This run deliberately held the target stopped. It does not demonstrate
a spontaneous miss on the new path or resolve the prior abrupt pause
failures. Successful boots here used the coordinated pause experiment.
Other failures, including inconsistent transmit observations, can leave
an incomplete state that requires separate inspection.

Trust the local account, scratch and operator records. This is a cold
restart with durable job history. It supplies no power-loss durability,
network partition fencing, process continuation, physical Pi or HP result,
or new target OS assurance. Offline replay checks consistency only.

## Captures

[First pair](pair) covers installation and generations 1–2. The initial
fence and refusal preceded additional checks for event ordering, manager
identities and queued bytes. [Repeat](repeat) adds generations 3–4 on
the same installation with the final implementation and complete journal.
Both failed generations remain recorded. The successful recoveries took
43.28 and 43.07 seconds for the whole test, including fault probes and
cleanup. Those durations are not service outage measurements. The final
inventory has ten completed requests and two unconfirmed reservations.
Ordinary preflight passed afterward. See the compressed command logs and
matching exit codes. Early, ordinary, clean-refuse and final-ordinary are
expected Make failures. The two fence commands pass only on a verified
injected failure. The management tests passed 27 with 36 ignored, including
saved history and recovery replay. Both host runs passed, including 718
xtask library tests with 195 ignored. The second used -j4 and a fresh
BUILD_TMP_DIR. No target OS code changed.
