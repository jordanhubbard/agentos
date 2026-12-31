# Arm virt same-disk rehearsal (#468)

Require a private AArch64 EFI writer using the pinned Arm virt payload,
a distinct enrollment tag, and a newly created blank regular file.
Discard the staged source before installation. Require live SSH evidence
of readback, writer shutdown, disk identity and full admission digest.
Remove writer media and cold boot that same disk read-only with the
pinned external U-Boot. Require the existing runtime SSH lifecycle and
negative authorization checks, identical final disk and scratch cleanup.
Reject replacement, symlink and byte damage before boot. Run the original
four-stage management regression independently. This cannot qualify Pi
firmware, native USB, physical power loss, or native SSH.

After the positive pilot, add a separate firmware refusal before the
positive case. Present the normal Pi tag on a 96 MiB disposable target,
require live "AOS no enrollment" and identical full hash after shutdown.
