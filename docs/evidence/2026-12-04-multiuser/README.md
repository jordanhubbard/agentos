# Normal multi-user startup — local AArch64 qualification

The December 4 local `make demo-test` passed both functional guest sessions,
concurrent authenticated SSH, FreeBSD suspend/resume, guest destruction and
stale-handle checks. The retained transcripts render control characters with
`cat -v`; the original bytes remain in the ignored session directories.

| Guest | Session | Observed startup state |
| --- | --- | --- |
| FreeBSD 15 DVD/live | `guest-session-xz1Ugc` | PID 1 `/sbin/init`; `RB_SINGLE` clear; root login recorded on `ttyu0`. |
| Debian 13 | `guest-session-kmD1ze` | PID 1 `systemd`; `multi-user.target` active with active substate. |

Both [FreeBSD](freebsd-dual-terminal.txt) and
[Debian](debian-dual-terminal.txt) also passed PTY/login, identity,
filesystem/process, gateway/DNS and local package installation, execution,
query and removal. Package fixtures do not prove remote repository access.
FreeBSD writes use bounded RAM-backed live mounts and are ephemeral.

The dual image was built from the startup changes in `36b11c64`. SDK workflow
and documentation commits were made while that QEMU instance ran; these
transcripts are implementation qualification, **not an exact final release
receipt**. The earlier focused `make e2e-freebsd15 QEMU_TEST_TIMEOUT=1800`
also passed with the same profile changes before they were committed.
Release qualification requires focused testing and `make release-check
RELEASE_CLAIM=guests` on the clean prepared release revision.

At `8b165a0f`, local `make test-riscv64` with the four-board SDK passed:
signed manifest verified, exactly 9 of 9 PDs started, root-task boot complete,
and zero known fault reports. This is native platform evidence, not RISC-V
guest support.

The [restored SDK CI build](https://github.com/jordanhubbard/agentos/actions/runs/47456993632/job/145472938907)
passed all existing kernel hashes after pinning Ubuntu binutils
`2.42-4ubuntu2.10`. Its ten packaged checksums match the last successful main
build. Both target archives have SHA-256
`91d8ef2c199671a182322536d0b2822c4b362a67b33c4b621d49f9aca787478c`.
The default `make sdk` URL still names the older three-board published SDK;
the four-board package must be selected explicitly until distribution is
adopted separately.

The full OS gate and final release receipt remain required. This evidence
does not establish physical hardware, persistent FreeBSD installation,
official Omarchy, or arbitrary guest configurations.
