# agentOS

agentOS is a bootable, capability-secured I/O and isolation platform on the
[seL4](https://sel4.systems/) microkernel. It owns devices in user mode and
hosts Linux and FreeBSD as virtio guests. QEMU is the hardware emulator used
for prototyping; the same driver PDs that own QEMU's virtio devices today are
meant to own real devices on a board.

With the [offline diagnostic receiver](docs/qualification/jan02/offline-targets/),
run `make GUEST_OS=none test-installer-offline-targets` to verify all three
received images, rehearse keyboard installation on disposable USB files,
boot the PC copy twice and read the Pi payload without executing it.

Prepare [PC and Pi diagnostic images](docs/qualification/dec31/install-menu/) on Linux with `make GUEST_OS=none install-media`. Choose [option 3](docs/qualification/jan01/fitted-transfer/OPERATOR.md) to transfer a keyboard installer sized for a separate USB drive, or [option 4](docs/qualification/jan01/ssh-menu/) for a private SSH management environment. For a Pi 5B with a physically isolated debug cable, [option 5](docs/qualification/jan01/control-menu/) adds UART control without login. Use the [pinned SSH client](docs/qualification/jan01/ssh-access/OPERATOR.md) for the root shell, installer or console captures. Physical installation remains unqualified.

For a PC without COM1, [option 6](docs/qualification/jan02/keyboard-consent/) prepares a local keyboard installer with a separate Pi diagnostic. The PC requires F10 then F6 within 12 seconds on every boot. This option has no SSH service. [Option 7](docs/qualification/jan02/ssh-local-keys/) combines the same local PC key sequence with SSH on the separate management station.

Build and test a [private x86 UEFI installer for exact USB capacities](docs/qualification/dec31/usb-capacity/). It prepares a second drive for PC or Pi diagnostics. Keep its SSH credentials private.

If the builder lacks the pinned Linux driver tree, [stage the installer drivers](docs/qualification/jan02/installer-drivers/) on a prepared host and set `MGMT_DRIVER_ROOT` to the private copy.

For a separate Linux preparation workstation, [export a private keyboard kit](docs/qualification/jan02/preparation-kit/)
with `make GUEST_OS=none export-keyboard-preparation` after rehearsal.
The included tools recover images and check all three USB disks by role.

Before building fitted media, [inventory the three authorized USB disks](docs/qualification/jan02/usb-plan/OPERATOR.md)
on a trusted Linux host. Run `make GUEST_OS=none export-media-plan PRIVATE_OUT=/absolute/new-directory`
to prepare the read-only tools. The planner reports exact capacities in menu order.
To [import those sizes](docs/qualification/jan02/menu-inventory/), run
`make GUEST_OS=none install-media MEDIA_INVENTORY=/absolute/inventory.json`
and select i3, i4, i5, i6 or i7. Check the three role assignments before confirming.

Options 2, 3 and 6 [test the selected transfer](docs/qualification/jan02/menu-transfer-boot/)
before reporting success, including any setup image resized for a USB drive.
Options 4, 5 and 7 [verify both disks written during the monitored SSH session](docs/qualification/jan02/ssh-menu-verify/)
before reporting success. The written PC disk gets two additional QEMU checks and Arm U-Boot reads the Pi payload without running it.
To move only the fitted manager disk to a trusted host, use the
[private SSH transfer](docs/qualification/jan02/ssh-transfer/) and [checked receiver](docs/qualification/jan02/ssh-receive/). Keep the operator key separate.
To [rehearse from a USB copy](docs/qualification/jan02/ssh-usb-chain/), use
`make GUEST_OS=none test-ssh-usb-install` for option 4 or
`make GUEST_OS=none test-control-usb-install` for option 5. Both use
disposable QEMU disks and check a separate SSH debug boot after installation.
With a [verified private keyboard kit](docs/qualification/jan01/keyboard-readback/OPERATOR.md),
run `make GUEST_OS=none test-installer-written-targets` to exercise the installer,
boot its PC disk twice in QEMU and verify the Pi payload through Arm U-Boot.
The Pi payload stays unexecuted on the emulated board.
For [private SSH setup](docs/qualification/jan01/ssh-target-readback/), run
`make GUEST_OS=none test-installer-ssh-targets` to monitor the first PC boot
from the separate management VM and repeat both target checks.
For option 5, use the [Pi UART control rehearsal](docs/qualification/jan01/ssh-control-readback/)
only on an isolated test setup. Anyone with debug cable access can issue commands.

For the separate [saved QEMU pair](docs/qualification/jan01/usb-persist/),
use [pair-console](docs/qualification/jan02/pair-console/) during a runtime
SSH debug window to inspect each target's UART through its Linux manager.

The [v0.10.0 release notes](CHANGELOG.md#0100---2026-12-31) describe the
current scope. Use the [qualification runbook](docs/qualification/runbook.md)
for experiments and the [v0.8 review](docs/v0.8-review.md) for historical results.

Read [DESIGN.md](DESIGN.md) for the authoritative current architecture,
[TCB.md](docs/TCB.md) for binding resource ownership and qualification limits,
and [VNET.md](docs/VNET.md) for durable IPv4 routing and NIC-independent CRUD.

[![License](https://img.shields.io/badge/license-BSD--2--Clause-blue.svg)](LICENSE)
[![Kernel](https://img.shields.io/badge/kernel-seL4-green.svg)](https://sel4.systems)

## What it is

- **seL4** is the only kernel-mode code (EL2 on AArch64). The pinned SDK includes a [documented x86 CR2 patch](docs/sdk-provenance.md).
- The **root task** (`kernel/agentos-root-task/`) distributes untyped memory,
  CSpaces, VSpaces, and initial capabilities to a fixed set of protection
  domains (PDs), then parks. It enforces no policy after spawn.
- **Driver PDs** own exactly one device class each: a device frame plus its
  IRQ. Nothing else maps that frame.
- **Virtualizer PDs** own no device. They are the only multiplexer for a
  class, moving data between clients over sDDF-shaped shared-memory queues
  with seL4 notifications, and speaking the driver's contract on the clients'
  behalf.
- **VMM PDs** run a vCPU and vGIC and **emulate** virtio-mmio net, block, and
  console devices for a guest, using `libvmm`. Guests run unmodified in-tree
  virtio drivers. Guests never see host MMIO.
- **Native agents** are clients of the virtualizers, the same as a VMM
  backend. They are not in the trusted computing base.

```
 Hardware / QEMU
      |
 seL4 (EL2)
   |-- root task
   |-- driver PDs        serial_pd, net_pd, virtio_blk (+ block_pd)
   |-- virtualizer PDs   net_virt, blk_virt, serial_virt
   |-- guest_vmm_*       vCPU + vGIC + emulated virtio-net/blk/console
   |     |-- Linux guest
   |     '-- FreeBSD guest
   '-- control           vm_manager, cc_pd, nameserver, log_drain, fault_handler
```

The binding description of the trust boundary, with a strict split between
what boots today and the target shape, is [`docs/TCB.md`](docs/TCB.md). The
project rules are [`CLAUDE.md`](CLAUDE.md) and [`AGENTS.md`](AGENTS.md).

## Today vs. target

| Area | Today | Target |
|------|-------|--------|
| One owner per device frame and IRQ | Held (lint-enforced) | Same |
| Network mux is a separate PD (`net_virt`) | Held | Same |
| Block mux is a separate PD (`blk_virt`) | Held | Same |
| Console mux is a separate PD (`serial_virt`) | Held; isolated VMM client pages and a separate CC frontend page | Same |
| Virtio is the guest ABI; host QEMU virtio is never passed through | Held (`xtask qemu-test` rejects a host-backed proof that used the VMM-local loopback) | Same |
| Guests are image + FDT, no agentOS-specific guest drivers | Held | Same |
| Target hardware | AArch64 guest qualification; generic x86 and RISC-V native-PD boot; separate scoped Intel VMX guest receipts | Broader physical-device and board qualification |
| Dynamic guest control | `cc_pd` calls `vm_manager`; `vibe_engine` is retired from the booted image | Preserve explicit contracts and capability boundaries |
| VNET IPv4 routing | Durable v2 graph and controller; route CRUD independent of guest NICs, qualified with two Linux fixture VMs | See [VNET limits and follow-on scope](docs/VNET.md) |

## Booted PD set

The default AArch64 image boots 15 PDs. The list is checked in two places that
must agree: `kernel/agentos-root-task/src/system_desc_aarch64.c` (what the
root task spawns) and `kernel/agentos-root-task/agentos.toml` (what is bundled
into the image). A bundle entry with no descriptor row is never started; a
descriptor row with no bundle entry fails at ELF load.

| PD | Role | Source |
|----|------|--------|
| `nameserver` | Service name registry; spawned first | `services/nameserver/nameserver.c` |
| `log_drain` | Log ring drain | `services/log-drain/log_drain.c` |
| `serial_pd` | Owns the PL011 UART frame + IRQ | `services/serial-mux/serial_pd.c` |
| `virtio_blk` | Owns QEMU virtio-blk (bus.8) and the bounded DMA window | `services/block-driver/virtio_blk.c` |
| `block_pd` | Block service | `services/block-driver/block_pd.c` |
| `net_pd` | Owns QEMU virtio-net (bus.16) | `services/net-service/net_pd.c` |
| `net_virt` | Network virtualizer; no device, no IRQ | `platform/net-virt/net_virt.c` |
| `blk_virt` | Block virtualizer; no device, no IRQ | `platform/blk-virt/blk_virt.c` |
| `serial_virt` | Serial queue virtualizer; no device, no IRQ | `platform/serial-virt/serial_virt.c` |
| `operator_session` | Read-only native serial client | `platform/operator-session/operator_pd.c` |
| `entropy_pd` | Has no device frame on this machine at all — every virtio-mmio slot QEMU `virt` exposes is already owned, and unbacked physical memory outside that range reliably wedges a reading thread rather than faulting cleanly (see `docs/TCB.md`) — so it reports `AOS_ENTROPY_ERR_UNAVAILABLE` to every request; its virtio-rng handshake code is real but unexercised here, not a working entropy source | `services/entropy-service/entropy_svc.c` |
| `guest_vmm_primary` | vCPU, vGIC, emulated virtio for the primary guest | `platform/guest-vmm/guest_vmm.c` |
| `vm_manager` | Guest lifecycle control (create, bind, status) | `services/vm-manager/vm_manager.c` |
| `cc_pd` | Owns QEMU virtio-serial (bus.2): the harness/`agentctl` console; prints `agentOS boot complete` | `services/command-console/cc_pd.c` |
| `fault_handler` | Fault endpoint for the other PDs | `services/fault-handler/fault_handler.c` |

`guest_vmm_secondary`, `fault_inject`, `test_runner`, and `event_bus` are added
only to the image variants that use them (dual-guest, fault-injection, and TAP
test images). The other sources under `kernel/agentos-root-task/src/` and
`services/` are still compiled so they keep building, but they are not in the
image; `docs/TCB.md` lists them as museum code that must not be extended.

## Quick start

Full walkthrough: [`docs/QUICKSTART.md`](docs/QUICKSTART.md). Short form:

Host packages (the Makefile does not install these):

```bash
# macOS
brew install llvm lld qemu dtc libarchive zstd cmake ninja coreutils
# Debian/Ubuntu
sudo apt-get install -y clang lld llvm qemu-system-arm qemu-system-x86 \
    device-tree-compiler libarchive-tools zstd cmake ninja-build curl
# Rust (stable)
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
```

Then:

```bash
make setup                     # build xtask, install the pinned SDK, check tools
make build TARGET_ARCH=aarch64 GUEST_OS=none
make test  TARGET_ARCH=aarch64 GUEST_OS=none   # boot in QEMU, wait for "agentOS boot complete"
make test-host                 # host-only suite + policy check + source lint
make test-inspect              # real boot snapshot through CC and agentctl
make test-inspect-readonly     # seL4 rejects a CC write to the snapshot page
make test-log-rings            # native generic logs through isolated rings and UART
make test-log-isolation        # native ring-region/configuration access faults
make test-operator-session     # native text protocol through serial_virt
make test-guest-net            # Buildroot: one frame through emulated virtio-net
make test-guest-blk            # Buildroot: one request through emulated virtio-blk
make test-guest-console        # Ubuntu initramfs: login over emulated virtio-console
make test-vnet-two-guest       # two Linux VMs: routing, live route CRUD, isolation and replay
make gate                      # host, boot, guest I/O, authority, image and VNET gates
```

The [qualification runbook](docs/qualification/runbook.md) covers
`make qualification-media` for bootable PC99 diagnostics,
`make qualification-nixos` for Intel VMX and
`make qualification-cluster` for a local whole-board handoff.
The [ARM and checkpoint procedure](docs/qualification/arm-checkpoint.md) covers
`make qualification-arm` for QEMU and Pi 5B diagnostic media,
`make qualification-checkpoint` for guest export and private disk transfer,
and `make qualification-large-initrd` for the Intel boot control.
See [measured results and remaining gates](docs/qualification/results.md)
before using an artifact. No physical host or distributed migration path
is qualified by these QEMU tests.

The pinned SDK uses `tools/sdk/default-version` and the four-board release
archive. Run `make sdk` to install into
`$HOME/.cache/agentos/microkit-sdk-<version>-four-board`. Earlier caches
with the same internal VERSION are left in place. An explicit `SEL4_SDK`
still selects that exact directory. Incomplete pinned installations fail
validation. Unset the override to use the new cache.

```bash
make sdk
make test-riscv64
```

The release includes the unchanged SDK’s original v0.7.0 provenance archive.

QEMU logs and control sockets go to `_build/tmp/`;
set `AGENTOS_TMP_DIR` to a short path when the checkout path is long (macOS
caps Unix socket paths at 104 bytes). `make help` lists every target.

Generated build outputs live under `_build/`: board objects, archives and images
in `_build/<board>/`, Rust outputs in `_build/cargo/`, host executables in
`_build/tools/` and test outputs in `_build/tmp/` or `_build/test-bins/`.
Rust test fixtures, API-test executables, temporary QEMU logs, SDK download
staging and release-verification downloads also use `_build/tmp/`.
`make clean` removes the entire `_build/` tree, including staged guest images
and local test evidence; `make clean-all` is an alias. Cleanup needs neither
Cargo nor the SDK. Installed SDKs and downloaded ISO inputs in the user cache
are retained. Explicit output-directory overrides remain the caller's
responsibility. Tracked generated source headers are source artifacts and are
also retained.

For a checkout built before this layout, run `make clean-legacy` once to remove
the old `build/`, `target/`, and in-source build artifacts. To preserve a large
guest-image cache, move `build/guest-images` into `_build/guest-images` first.

For a running AArch64 image, build with `make -C tools/agentctl` and run
`_build/tools/agentctl/agentctl --socket PATH inspect` using its control socket.
The structured report describes boot observations; current thread state is
unknown and memory usage is an accounted-page lower bound. The CC socket
remains a privileged control channel; `inspect` is a read-only operation,
not a separate read-only credential.
`_build/tools/agentctl/agentctl --socket PATH session-inspect` obtains the same report
through a separate native serial client. It uses a single serialized stream:
`inspect.snapshot` returns `ok N` followed by exactly N report bytes. There is
no interactive shell or mutation command in this protocol.

`_build/tools/agentctl/agentctl --socket PATH log-stream SLOT PD_ID` consumes one
bounded console chunk and returns reply registers plus `data_hex` in JSON.
Hex preserves all bytes, including NULs, escape sequences and non-UTF-8 data.
An empty `data_hex` is a successful read with no available bytes; a failed
reply exits nonzero and supplies no data. For the boot guest, use `0 0`.
Save each response before decoding it (for example, with
`jq -r .data_hex console.json | xxd -r -p > console.bin`), and avoid competing
with an active qualification harness for the console stream.

The dual-guest demonstration (`make demo`, `make demo-test`) boots pinned Debian and
FreeBSD concurrently and checks authenticated login terminals, file/process
operations, networking, and package installation/removal in both guests. See
[`docs/demo.md`](docs/demo.md) and the
[session acceptance contract](docs/guest-session-acceptance.md). It downloads the
pinned Debian generic image and FreeBSD installation media and runs for a long
time under TCG.

## Project structure

```
kernel/agentos-root-task/     root task, booted PD sources, IPC contracts
  src/main.c                  boot: parse image, spawn PDs, map regions, park
  src/system_desc_aarch64.c   compile-time PD descriptor table (pd_desc_t)
  agentos.toml                PD bundle manifest (must match the descriptor)
  include/contracts/          packed-struct IPC contracts, one header per PD
kernel/loader/                seL4 loader
platform/                     shared I/O platform
  include/platform/           sDDF-shaped queue layouts (net, blk, serial), GPA translation
  net-virt/                   net_virt PD, hub/loopback pump, VMM virtio-net glue
  blk-virt/                   blk_virt PD, RAM-disk pump, VMM virtio-blk glue
  serial-virt/                serial_virt PD, queue pump and VMM virtio-console adapter
  guest-vmm/ guest-ram/       guest-neutral VMM runtime, bounds-checked GPA->HVA
libvmm/                       vendored libvmm (UNSW): vCPU, vGIC, virtio device models
services/                     driver PD sources: net-service (net_pd), serial-mux (serial_pd), vibe-engine
guest-profiles/               versioned TOML guest personalities (buildroot, ubuntu, freebsd, ...)
guest-scenarios/              multi-guest compositions (dual-release.toml)
boards/                       per-board build config (qemu-aarch64, qemu-x86_64, rpi5, intel-nuc, ...)
xtask/                        Rust task runner: build image, QEMU tests, guest fetch, release
tests/                        host suites, source lint, guest-path tests, e2e scripts
tools/                        agentctl and Rust generators (gen-abi, gen-sdf, sign-wasm, ...)
skills/                       text-only operating notes per block (sel4-platform, sddf-net, ...)
docs/                         TCB.md, ROADMAP.md, RELEASES.md, guides; see docs/README.md
```

`contracts/`, `userspace/`, `libs/rust-pd`, `examples/`, and `manifests/` hold
host-side models, simulation crates, and older agent-facing contract drafts.
None of them runs on the booted target.

## Proof levels and status

Host tests stub seL4 IPC and cannot be cited as proof of I/O. Only a booted
image asserted by an automated QEMU test can.

| Level | Meaning |
|-------|---------|
| **guest-proven** | A guest OS booted under agentOS and an automated test asserted real I/O through the emulated device and the virtualizer PD. |
| **boot-proven** | The PD is in the booted image and a QEMU test waited for its marker. Proves load and reachability, not I/O. |
| **host-tested** | Compiled with `-DAGENTOS_TEST_HOST`; seL4 IPC is a stub. Logic only. |
| **lint** | `tests/platform/lint_source_invariants.c` checks the checked-in topology for a `docs/TCB.md` invariant. Not a test. |
| **target** | Described in `docs/TCB.md` or `docs/ROADMAP.md`; not in the booted image. |

| Claim | Level | Evidence |
|-------|-------|----------|
| Root task boots and spawns the PD set, AArch64 | boot-proven | `make test TARGET_ARCH=aarch64 GUEST_OS=none` waits for `agentOS boot complete`; CI `Build & boot test` |
| Root task boots, x86_64 | boot-proven (reduced topology, no guest) | `make test TARGET_ARCH=x86_64 GUEST_OS=none` waits for `[rt] boot complete` with no `[rt] FAULT` |
| Emulated virtio-net through `net_virt` | guest-proven | `make test-guest-net` (Buildroot); CI `Guest virtio-net packet proof` |
| VNET IPv4 routing and route CRUD independent of guest NICs | guest-proven with Linux test VMs | `make test-vnet-two-guest`; [VNET contracts and limits](docs/VNET.md); CI `VNET routing and CRUD with two guest VMs` |
| Emulated virtio-blk through `blk_virt` | guest-proven | `make test-guest-blk` (Buildroot); CI `Guest virtio-blk I/O proof` |
| Emulated virtio-console through `serial_virt` PD | guest-proven | `make test-guest-console` (Ubuntu initramfs) |
| Ubuntu on agentOS net + blk + console only, host-backed | guest-proven | `make test-ubuntu-virtio`; CI `Ubuntu agentOS VirtIO net + blk + console proof` |
| Ubuntu Casper live filesystem to login | nightly qualification, not a per-push gate | `make test-ubuntu-live`; `ubuntu-live-nightly.yml` |
| Concurrent pinned Debian + FreeBSD with key-only SSH and multi-user functional sessions | release-qualified at v0.8.0 | `make demo-test`; [release receipt](https://github.com/jordanhubbard/agentos/releases/download/v0.8.0/receipt.json) |
| Ubuntu desktop over an SSH tunnel (RFB frame) | experimental | `make demo-desktop-test`; `docs/desktop-demo.md` |
| Native Rust client attached to `net_virt` | target-qualified optional composition | `make test-native-rust`, `make test-native-network-isolation`, `make test-native-with-guest`; dated scope in [TCB.md](docs/TCB.md). Native block clients remain separate work |
| AArch64 guest virtio-gpu/input and managed Debian reconstruction | composition-specific target qualification | Dated graphics/input and recreation receipts in [TCB.md](docs/TCB.md); not a universal physical GPU claim |
| Intel VMX guest execution | separately qualified optional composition | Firmware/runner, device, SMP and persistent-storage receipts in [TCB.md](docs/TCB.md); generic x86 CI boot is a different composition |
| RISC-V native PDs | boot-qualified; no guest OS support | `make test-riscv64`, signed-image/trust-anchor tests; requires a board-bearing SDK |
| Guest snapshot/restore, live migration | not implemented | `vm_manager.c` returns not-implemented |
| WASM agents, capability hot-swap, agent-facing services (CapStore, MsgBus, ToolSvc, ModelSvc) | museum / host models only | Not in the booted image; see `docs/TCB.md` |

`make gate` is the OS-claim gate: `test-host`, both `GUEST_OS=none` boots, and
`gate-guest-io` (`test-guest-net`, `test-guest-blk`, `test-guest-console`),
authority/capability/image/fault checks, RISC-V boot when its SDK is present,
and real VNET control and two-guest routing. Inspect skips; a missing SDK board
is not a successful architecture proof.

## Roadmap and releases

- [`DESIGN.md`](DESIGN.md): authoritative current architecture, reviewed for
  every release; optional compositions and qualification boundaries are explicit.
- [`docs/ROADMAP.md`](docs/ROADMAP.md): planning history, v0.7 guest startup
  and native RISC-V baseline, released v0.8 VNET scope, and remaining work
  toward broader platform qualification. A numbered theme is not proof it shipped.
- [`docs/RELEASES.md`](docs/RELEASES.md): evidence-bound release protocol
  (`make release`, `release-prepare`, `release-check`, `release-publish`,
  `release-verify`).
- [`CHANGELOG.md`](CHANGELOG.md): release notes; current line is v0.8.x.
- [`PLAN.md`](PLAN.md): active implementation sequencing.
- [`docs/security-architecture.md`](docs/security-architecture.md): detailed
  architecture diagrams, capability boundaries, and current security limits.
- [Systems and security presentation](docs/presentations/agentos-systems-security/README.md):
  editable narrative and claim ledger, with the
  [native Google Slides deck](https://docs.google.com/presentation/d/1MR9hUcXfWos6q01fWb12rNDMQmv7uRMgI1AlVYGYeMc/edit).

## FreeBSD guest

FreeBSD 15.0 AArch64 boots as a guest with the same emulated virtio devices
and the same VMM as Linux. `make demo-test` is the acceptance gate for
concurrent authenticated SSH beside Linux; that qualification remains open.
Use [`docs/demo.md`](docs/demo.md) for current commands.
[`docs/freebsd-vm-guest.md`](docs/freebsd-vm-guest.md) is historical.

## Contributing

- Language policy: first-party code is **C, Rust, or Assembly** — target code,
  host tools, tests, generators, and skill helpers alike. No Python,
  JavaScript, Go, Zig, or HTML/CSS anywhere in the repository, including
  vendored code. `make policy-check` enforces this.
- No human UI in this repository. `agentctl` (CLI) is the only in-tree
  consumer; GUIs live in external repositories.
- Contracts before callers: IPC contracts under
  `kernel/agentos-root-task/include/contracts/`, queue layouts under
  `platform/include/platform/`.
- Do not extend museum PDs (`docs/TCB.md`). Do not pass QEMU devices through
  to guests. Do not add guest drivers for a class that has a virtualizer.
- Run `make test-host` before pushing; OS-level claims need `make gate`.
- Track work in [GitHub Issues](https://github.com/jordanhubbard/agentos/issues) and [GitHub Projects](https://github.com/jordanhubbard/agentos/projects). See [AGENTS.md](AGENTS.md#issue-tracking).
- Developer guide: [`docs/DEVELOPER_GUIDE.md`](docs/DEVELOPER_GUIDE.md).

<!-- ai-template:narrative:start -->
## The Totally True and Not At All Embellished History of agentOS

### The continuing adventures of Jordan Hubbard and Sir Reginald von Fluffington III

> *Part 13 of an ongoing chronicle. [← Part 12: Theseus](https://github.com/jordanhubbard/Theseus#the-totally-true-and-not-at-all-embellished-history-of-theseus) | [Part 14: Artlab →](https://github.com/jordanhubbard/artlab#the-totally-true-and-not-at-all-embellished-history-of-artlab)*
> *[Chronicle index](https://github.com/jordanhubbard/ai-template/blob/main/CHRONICLE.md) · Ordered by first recorded AI-assisted commit.*

The programmer had decided that an operating system for agents should begin with a question of ownership.

“Who owns the device?” he asked.

Sir Reginald von Fluffington III was lying across the keyboard. The answer seemed settled.

The programmer meant the device frame, the interrupt, and the authority to use them. He wanted one owner per device class, separate components to share access, and guests that saw a defined interface rather than whatever happened to be underneath. Sir Reginald already operated a capability system in which everyone possessed the ability to request the chair and only he possessed the ability to occupy it.

seL4 supplied the microkernel. The root task distributed memory and capabilities, started the protection domains, and then parked. The programmer considered this a model of responsible management: establish clear authority and cease interfering. Sir Reginald had practiced the second half for years.

Drivers would own devices. Virtualizers would multiplex them. Virtual-machine monitors would present virtio devices to Linux and FreeBSD guests. Native agents would use the shared contracts too, without becoming trusted merely because they described themselves as helpful.

“That part matters,” the programmer told the cat. “Being an agent does not make you part of the trusted computing base.”

Sir Reginald opened one eye. Being a cat apparently did.

The README acquired a table separating what booted today from the intended architecture. A console virtualizer still embedded as a library was described as such. QEMU was the prototype hardware, not proof that every real board already worked. The programmer resisted the temptation to let the diagram outrun the machine, which required more restraint than drawing the diagram.

There would be no human user interface inside the platform. Human-facing applications could live elsewhere and speak its contracts. Sir Reginald approved of this separation in principle by moving to another chair, though the official record continued to show no endorsement.

“Elegant,” the programmer concluded.

Sir Reginald withheld access to the keyboard pending a satisfactory explanation of the food-bowl interrupt policy.

<!-- ai-template:narrative:end -->

## License

First-party agentOS code, including the Rust workspace and standalone examples,
is licensed under the [BSD 2-Clause License](LICENSE). Third-party code retains
its own licenses and notices, including those in [libvmm/LICENSES](libvmm/LICENSES/).

Built on [seL4](https://sel4.systems/) and
[libvmm](https://github.com/au-ts/libvmm) from the Trustworthy Systems group,
UNSW.
