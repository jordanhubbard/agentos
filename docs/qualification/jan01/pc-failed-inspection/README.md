# Inspect an unconfirmed PC submission on the installed pair

[Issue 468](https://github.com/jordanhubbard/agentos/issues/468) · [Criteria](criteria.txt) · [Harness](../../../../xtask/tests/management/installed_pc.rs) · [Replay](../../../../xtask/tests/management/primary/host.rs)

The [earlier failed launch](../pc-pressure/retained/result.json) returned
an SSH error after firmware screen controls. It had no record of the PC
claim. Offline parsing recovers the submission ID from the CLI diagnostic.
The old VM is gone and its claim cannot be reconstructed.

For a failed ordinary KVM PC submission the test harness now takes the
first complete CLI submission line for the expected boot. It refuses
ambiguous or malformed IDs and never uses a subsequent SSH message to
choose an ID. It samples the claim file state, console and read-only
pc99-reconcile result twice, at least one second apart. The state query
checks the boot ID and role in the same pinned session. These separate
SSH operations are not an atomic transaction. An empty claim has no
recorded challenge and cannot establish whether a write happened.
No probe writes a request or permits resubmission. Unavailable diagnostics
are reported and the original failure remains an error even if a later
observation sees a completed job. This change is confined to qualification.
No timeout, production placement policy, agent or target changes.

## Results

| Case | Original observation | Two subsequent inspections |
|---|---|---|
| [Held pilot](held/runtime/host.json) | failed after 13,461,706 µs | [empty](held/runtime/timeout-0.json), [empty](held/runtime/timeout-1.json), both refused |
| [Final held](final-held/runtime/host.json) | failed after 13,462,730 µs | [empty](final-held/runtime/timeout-0.json), [empty](final-held/runtime/timeout-1.json), both refused |
| [Withheld completion](timeout/disconnect.json) | timeout 124 after 8,039,963 µs | [complete](timeout/timeout-0.json), [complete](timeout/timeout-1.json), identical receipt and serial |

The held tests first performed keyboard installation, then launched
the PC with KVM and -S, no monitor and no network. This deliberately
prevents the first instruction. Both captures had empty PC serial and
no second placement. Their positive test verdict means the expected
refusal was observed. This is not a reproduction of the earlier firmware
stall or proof of its cause. The TCG withheld case used the existing
installer and independent Arm admission profile. It completed all 32
calls and retired its request before the original reply was withheld.

Both ordinary keyboard trials ([pilot](normal/result.json) and
[final](final-normal/result.json)) passed two placements each, including
the discarded second replies. After the pilot the harness was updated
to retain the original failure if diagnostic capture itself fails.
The final runs include that change. The lost-reply scenario was launched
before this error-priority adjustment. Its completed path uses the same
observer. Later edits consolidated offline readers and added replay tests.

## Repeat

Use the [pressure kit and environment](../pc-pressure/#reproduce)
with both INSTALLER_OUT and PRIMARY_OUT pointing at the four-file kit.
The held target pins CPU IDs 0,2,4,6 on this host. Run each trial in
a fresh directory on local scratch.

    export TMPDIR=/var/tmp MGMT_PROFILE=compact CARGO_NET_OFFLINE=true
    export INSTALLER_SHA256=$(head -c64 "$INSTALLER_OUT/SHA256SUMS")
    work=$(mktemp -d)
    MGMT_RESULT="$work/held" make GUEST_OS=none test-primary-pressure-held
    MGMT_RESULT="$work/normal" taskset -c 8,10,12,14 make GUEST_OS=none test-primary-pressure

For the [TCG recovery case](timeout.gz), use the original PC99_ADMIT_DISK,
MGMT_ARM and GNU_EFI_SOURCE from the [installed pair](../usb-persist/#commands).

    MGMT_RESULT="$work/timeout" taskset -c 16-23 make GUEST_OS=none qualification-management-pc-timeout
    make GUEST_OS=none test-primary-inspection-replay test-primary-pressure-replay test-primary-host-replay
    cargo test --locked --offline -p xtask --test management
    make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

The [shared replay](shared-final.gz) exercises mismatched IDs, time order,
claim state, status, stdout and stderr. Archived serial data and placement
records use a single gzip member with a 64 KiB decoded limit. Tests cover
the exact limit, excess, truncation, trailing data and concatenation.
[Management](management-final.gz) passed 64 with 86 ignored.

[TCG input hashes](timeout-inputs.sha256) identify the original disks, firmware and GNU EFI archive. [Host](host-final.gz) passed with 754 focused tests and 214 ignored.
