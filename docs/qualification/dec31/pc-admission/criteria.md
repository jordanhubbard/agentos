# PC99 one-shot admission · #468

Keep the stock survivor profile unchanged. Opt in to a separate PC99
QEMU diagnostic build. Use the root's existing COM1 capability. Admit
only the fixed signed pair, after five foundation starts and before
either worker starts. Require one complete command matching this boot's
challenge within the tick budget. Reject timeout, partial, mismatched
challenge and wrong opcode. Confirm no worker starts or survivor success
on refusal. Require the original full survivor checks after grant and
no second grant on repeated input. Run stock before and after, test-host
and gate. No physical or adversarial authentication claim.

## SSH integration

Use a separate pc-runtime manager with a single-use request path.
Keep every other diagnostic console read-only. Require pinned manager
identity and boot checks before granting the PC job. Place PC and Arm
work through the same two-member inventory. Observe both jobs and
teardown, duplicate refusal, cross-key and host refusal, key revocation,
unchanged disks and continued Arm restart operation. This test uses the
directly packed PC disk. It does not qualify physical installation.

## EFI pair follow-up

Require the same pinned PC disk from a clean build. Install via OVMF
into a newly created, tagged 66 MiB file, compare the entire opened
file and its path before and after paired placement, and remove the
writer before runtime. Preserve the Arm writer identity and refusal
test. A substituted destination or wrong pin must fail. Repeat the
same live SSH checks from the direct-disk trial. No physical targets.
