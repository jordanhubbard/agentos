# agentOS — Agent Development Guidelines

**Mandatory.** Violations are rejected. Full constitution: `CLAUDE.md`. TCB: `docs/TCB.md`. Plan: `PLAN.md`.
Current architecture: `DESIGN.md` (authoritative; review and update it for
every release, including patches, under `docs/RELEASES.md`).

---

## What This Project Is

agentOS is a seL4 OS that **owns devices in user mode** and hosts Linux and
FreeBSD as virtio guests. QEMU pretends to be a board. The real target is
bare metal.

There is no POSIX userland. There is no "ring 1–5". seL4 is EL2. Our PDs are
EL0. Guest kernels are EL1 and are hostile.

If you do not understand seL4 IPC and sDDF queues, read the seL4 Microkit
manual and `libvmm/dep/sddf/docs/network/network.md` before writing I/O code.

---

## The Rules

### 1. TCB first

Only PDs in `docs/TCB.md` may own a device frame or IRQ. Museum PDs listed
there must not be extended.

### 2. No human UI here

No HTML, JavaScript, CSS, interactive terminal UI, or generated browser
artifact belongs in this repository. External consumers may build UIs from
the contracts; repository skills remain text-only.

### 3. C / Rust / ASM only

First-party target code, host tools, tests, and skill helpers use C, Rust, or
Assembly. Python and other interpreted-language helpers are not exceptions.

### 4. Guests speak virtio that **we** emulate

Use `libvmm` virtio device backends (`virtio_mmio_net_init`, blk, console).
Do not map QEMU virtio-mmio into the guest. Host virtio is for the driver PD.

### 5. Contracts before callers

Queue layout in `platform/include/platform/`. IPC in
`kernel/agentos-root-task/include/contracts/`. Tests must assert outputs.

### 6. Make is the interface

If a Makefile rule exists, use it (`make build`, `make test`, `make gate`).

---

## How to Add I/O (the only new "PD" path that matters)

1. Driver PD owns the physical (or QEMU-stand-in) device.
2. Virtualizer PD muxes sDDF queues to N clients.
3. VMM calls libvmm `virtio_mmio_*_init` at a **guest IPA that faults**.
4. Guest DTB describes that emulated device, not the host MMIO.
5. Host test for the pump/mux; QEMU test that the guest sees the device.

Do not add `MSG_*_OPEN` opcode tables as a substitute for queues.

---

## How to Add a Skill

```
skills/<block>/SKILL.md  # small: invariants, forbidden moves, Make-based checks
```

Blocks that should exist: `sel4-platform`, `sddf-net`, `sddf-blk`,
`sddf-serial`, `virtio-device`, `linux-guest`, `freebsd-guest`, `compose`.

---

## Commit messages

```
platform: <short description>

<why>

Refs: #<issue-number>
```

---

## Issue tracking

Use [GitHub Issues](https://github.com/jordanhubbard/agentos/issues) for
tasks, sub-issues, acceptance criteria, dependencies and ownership.
Use [GitHub Projects](https://github.com/jordanhubbard/agentos/projects)
for planning, priority and status. Check existing issues before filing.
Keep technical evidence in the repository and link it from the issue.
Do not maintain a second task queue in local files.

```bash
gh issue list --state open
gh issue view NUMBER
gh issue create --title "Title" --body-file description.txt
gh issue edit NUMBER --add-assignee @me
gh issue edit NUMBER --add-project "PROJECT_TITLE"
```

Select the actual linked project and use the issue number in commit
trailers. If project access is unavailable, report the missing access
and continue with the issue. Do not invent issue numbers or project names.

## Session completion

1. Record outstanding work in GitHub Issues and update the project.
2. Run `make test-host` for code changes and `make gate` for OS claims.
3. Run `git pull --rebase`, `git push` and `git status -sb`. Verify remote parity.
4. Link the pushed changes and checks. Close only issues whose acceptance
   criteria are met. Use `gh issue close NUMBER --reason completed`.
5. Hand off remaining work through open GitHub issues and project status.
