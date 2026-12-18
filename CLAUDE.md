# agentOS — Project Constitution for AI Agents

This document is **binding**. Read `docs/TCB.md` first. Do not make exceptions.

---

## What agentOS Is

agentOS is a bootable, capability-secured operating system on the seL4
microkernel. It is the **I/O and isolation platform** for:

- Linux and FreeBSD as **guests** (in-tree virtio drivers only)
- Native purpose-driven PDs / agents that never run a legacy OS

QEMU is a **hardware emulator** for fast prototyping. The same driver PDs that
own QEMU virtio-mmio as a stand-in NIC/disk will own real devices on bare metal.

agentOS is not a thin hypervisor slave to QEMU. It is not a web app. It is not
a dashboard. It boots on bare metal.

---

## Trusted Computing Base

See `docs/TCB.md`. Short form:

- **seL4** is the only kernel-mode code. Keep the existing x86 CR2 SDK delta documented in `docs/sdk-provenance.md`. Do not modify seL4.
- **Root task** distributes untyped memory, CSpace, VSpace, and initial caps.
  It does not enforce policy after spawn.
- **Driver PDs** own exactly one device class (frame + IRQ).
- **Virtualizer PDs** mux that class over sDDF-shaped shared-memory queues.
- **VMM PDs** run vCPUs/vGIC and **emulate virtio** for guests.
- Everyone else is a client or is quarantined (`docs/TCB.md` museum list).

There is no "Ring 1–5". Those numbers mixed Intel rings with ARM ELs with
seL4 PDs and were wrong. Guest userspace runs in the **guest** VSpace.

---

## Language Policy

**C, Rust, Assembly only.** This applies to target code, host tools, tests,
generators, and skill helpers. Python, JavaScript, HTML, CSS, Go, Zig, and
other implementation languages are forbidden; vendored code is not exempt.

CMake / Make orchestrate builds. Shell is CI glue and one-line wrappers.

WASM is a guest/agent binary format only. WASM runtime is C or Rust. WASM is
not a NIC, disk, or UART.

---

## UI Policy

No human UI in this repository: no dashboards, HTML, JavaScript, CSS,
interactive terminal UI, or WebSocket terminal emulators.

Exceptions:

- `agentctl` — CLI, structured stdout, exits
- `../agentos_gui` — external consumer of CC-PD / contracts

---

## I/O Policy — sDDF + virtio

Before any guest, VMM, or agent implements a device class:

| Class | Owner | Guest ABI |
|-------|--------|-----------|
| Serial | serial driver + virt | virtio-console (or one UART emu backed by serial queues) |
| Network | nic driver + net_virt | virtio-net, **emulated** in the VMM |
| Block | blk driver + blk_virt | virtio-blk, **emulated** in the VMM |

libvmm `src/virtio/{net,block,console}.c` **is** the guest-facing virtio
device. Use it. Do not passthrough QEMU virtio-mmio into the guest.

Host virtio (QEMU) is the **physical device** for the driver PD only.

Do not add a guest-specific driver for a class that has a virtualizer.

---

## API-First (on-target)

Every live TCB PD exposes one IPC or queue contract **before** callers.

- Queue protocols for bulk I/O (sDDF)
- seL4 IPC for control (create, bind, status)
- Packed C structs, explicit opcodes, version field
- Stored under `kernel/agentos-root-task/include/contracts/` for IPC
- Stored under `platform/include/platform/` for queue layouts

A museum PD with a contract and no boot-time caller is not an API.

---

## Tests

No untested TCB path. Host-only tests (`-DAGENTOS_TEST_HOST`) are a pre-filter
and **cannot** be cited as proof of I/O or IPC. `make gate` is the OS-claim
gate: it runs the host suite, the aarch64 and x86_64 `GUEST_OS=none` boot
tests, **and** the guest I/O proofs (`test-guest-net`, `test-guest-blk`,
`test-guest-console`). `GUEST_OS=none` alone is a stub VMM and proves only
that PDs load. Tests that grep source text for function names are not tests.

## Current design authority

`DESIGN.md` is the authoritative current system architecture, maintained with
every release, including patches. `docs/TCB.md` is the binding resource
ownership and qualification inventory; contract headers define wire and queue
interfaces. Keep them consistent. Update the design baseline and review date
in every release preparation PR as required by `docs/RELEASES.md`. The roadmap
records future work and must not substitute for the implemented design.

---

## What Goes in This Repository

1. seL4 root task
2. TCB PDs (drivers, virtualizers, VMM)
3. Queue/IPC contracts for those PDs
4. Guest payloads and FDT (Linux, FreeBSD) — no custom guest drivers
5. Optional native-agent **clients** of virtualizers
6. Simulator / host tests
7. `skills/` and `tools/` (C/Rust helpers and generators)
8. Documentation (`docs/TCB.md`, `DESIGN.md`, `PLAN.md`)

## What Must Not Be Added

- UI served to humans
- JavaScript
- Python or another forbidden implementation language anywhere in the repository
- Guest drivers for a class that already has a virtualizer
- New museum PDs (`oom_killer`, POSIX spawn/vfs, vibe-swap as networking, …)
- QEMU virtio passthrough as architecture
- Cloud / LLM SDKs in PDs

If you find a forbidden file: do not extend it. File a mac task.

---

## Checklist Before Merging

- [ ] First-party target code, host tools, tests, and skill helpers are C, Rust, or Assembly
- [ ] No forbidden implementation language or human UI artifact is present
- [ ] No new museum PDs
- [ ] New I/O uses sDDF queues + emulated virtio for guests
- [ ] No QEMU device passthrough for a class that has a virtualizer
- [ ] Tests exist; host-only is not claimed as boot-proven
- [ ] `docs/TCB.md` still accurate

---

## Issue tracking

Use **mac**, not beads. See the mac block below.

## MAC task ledger

Canonical tracker: `mac task` on the MAC hub (https://github.com/jordanhubbard/mac).
Do not run `bd`. Do not use Dolt. Project: `agentos`. Dispatch is paused.

```bash
mac task list --project agentos
mac task ready --project agentos --limit 10
mac task show <id>
mac task create "title" --project agentos --description-file=desc.txt --no-dispatch
mac task close <id> --reason="..."
mac admin memory remember <key> "<content>" --project=agentos
```

`--no-dispatch` hides tasks from `ready`. Do not `mac task release` or
`mac project activate agentos` while you are doing the work yourself.

`.tickets/` is a gitignored local mirror. Never commit it.

## Session Completion

Work is not complete until `git push` succeeds.

1. File follow-up with `mac task create --project agentos`
2. Quality gates if code changed
3. `mac task close <id> --reason="..."`
4. ```
   git pull --rebase
   git push
   git status
   ```
5. Hand off the next `mac task ready --project agentos` item
