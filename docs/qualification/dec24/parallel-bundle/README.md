# Parallel PD bundle publication

[Issue 499](https://github.com/jordanhubbard/agentos/issues/499) ·
[Criteria](../../acceptance.md#parallel-bundle-publication-499) ·
[Kernel Make rules](../../../../kernel/agentos-root-task/Makefile)

## Finding and scope

The original recipe appeared once per product. Each invocation rewrote
the PD bundle, the signed manifest and the public key header. In the
[failed instrumented Arm build](../trace-snapshot/framing/wire/after.log)
three invocations each reported a 3,380,728-byte PD bundle. Bundle
objcopy appeared between writers. The image was 6,555,384 bytes and
the board timed out before reporting any pressure results. A subsequent
[successful build](../trace-snapshot/framing/wire/repeat1.log) produced
7,841,528 bytes from the same monitored sources. The failed binary was
overwritten. The transcripts establish multiple writers and inconsistent
sizes. They cannot attribute the timeout to a specific read or section.

The new dependency graph has a single generation stamp. A missing
product forces the stamp recipe, even when a different sibling is
requested. A changed selection, key, guest configuration, system
description or PD input still invalidates the set. The stamp is
removed before generation and recreated after successful generation
with three nonempty outputs. Each dependent recipe waits for the same
stamp before using a file. Parallel threads inside one Make invocation
are covered. Independent Make processes still need separate build
directories. An external reader bypassing Make can observe partial
writes. The development signing key used by the lab does not qualify
production trust.

## Reproduction

Use the [Arm lab environment](../../runbook.md) with release SDK
0.8.0, GNU Make 4.4.1, llvm-objcopy and GNU timeout. Each invocation
creates a private _build/evidence/parallel-bundle.* directory. It
moves only products generated inside that directory.

```sh
make test-parallel-bundle
make gate QEMU_TEST_TIMEOUT=300
```

The [regression](regression.log) passed clean, bundle absent, manifest
absent, header absent and all absent cases. Each parallel build issued
one generator, matched both extracted ELF sections to the binary inputs
and matched the four SHA-256 values from the first build. See
[build logs and digests](rebuild). The [negative control](old.log)
used the new harness with the kernel Makefile from 61f457e45c. It
failed on the first build with [three writers](old-clean.log.gz).

## Instrumented serial test

In a separate disposable copy apply the [driver probe](../trace-snapshot/framing/wire/driver.patch)
and use the paired Arm virt TCG image with the new requester. After
a first build, move aside only the indicated generated files under
that disposable copy's _build/qemu_virt_aarch64. Then run this command
for each case.

```sh
timeout -k 15 480 taskset -c 28-31 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
```

All [three files](all.log), [bundle only](bundle.log),
[manifest only](manifest.log) and [key header only](header.log)
each produced one generation and one complete QEMU run. All four
driver probes observed 304 whole serial timing writes. Both object
sections matched their binaries in each case. The four image hashes
agreed with the previous successful instrumented build. See
[hashes](all.hashes) and [input IDs](inputs). These diagnostic
runs cannot count toward serial overhead qualification.

## Regression gate

The [gate](gate.log.gz) exited zero with 45 QEMU PASS lines, including
25 Arm, ten x86 and ten RISC-V cases. This included the manifest
tamper, trust anchor, ordinary child-spawn, fault and two-guest
network tests. The optional RemoteOS SDL binary was unavailable.
The command was `timeout -k 30 3600 taskset -c 12-19 make gate QEMU_TEST_TIMEOUT=300`.
The [source comparison](files.gz) matched 1,883 tracked Git blob
IDs and paths for the selected Rust, C, assembly, Make, TOML and
linker inputs. [Separate digests](gate.inputs) include the local
Cargo.lock. This comparison excludes the SDK, submodule internals,
untracked dependencies and other file types. The 30-boot performance
campaign ran in a separate workspace using the previous Make rules.
