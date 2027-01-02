# Keep the installed QEMU pair available over SSH

Use the [private media procedure](../../jan01/pair-receive/OPERATOR.md)
through installation and preflight. Keep the same environment, including
the absolute PAIR_STATE path, in both terminals. The supervisor stays in
the foreground and holds the pair lock. The setup media can be offline.

```sh
unset PAIR_DEBUG_SECONDS PAIR_DEBUG_PHASE
make GUEST_OS=none serve-qemu-pair
```

In the second terminal wait for session.json in PAIR_STATE. If the
supervisor exits before publication, inspect its error and the new
boot directory. Keep the session file private. For either pc-runtime
or arm-runtime, use the [existing operator client](../pair-ssh/).

```sh
export PAIR_ROLE=pc-runtime
make -s GUEST_OS=none pair-status
make -s GUEST_OS=none pair-console
make -s GUEST_OS=none pair-shell
# To require the specific boot reviewed above, use the following instead.
# PAIR_BOOT="reviewed-uuid" make -s GUEST_OS=none pair-shell-reviewed
```

Exit the shell and use the boot UUID reviewed in that role's status
to end **both** managers' operator access and finish the run.

```sh
PAIR_BOOT="replace-with-reviewed-uuid" make -s GUEST_OS=none pair-stop
```

Wait for the foreground command to succeed, then run
`make GUEST_OS=none check-qemu-pair`. A stop receipt acknowledges a
local datagram send only. Verify runtime.json, operator.json and
result.json in the new boot directory for the window outcome,
revocation checks and final history verdict respectively.

## Scope and failure behavior

* The default window is 3600 seconds. Use PAIR_SECONDS=24 for a short
  expiry check. Supply a canonical decimal integer from 1 to 86400.
  The window begins after both admission jobs. Existing debug windows
  retain their separate 300 second limit. No periodic jobs are submitted.
* The supervisor polls both target processes and checks the two manager
  boot IDs over pinned SSH after each ten second interval. A lost
  manager or target fails the run. Scheduling and in-flight SSH checks
  can delay expiry and shutdown. A whole-run watchdog covers 87000 s.
  The interval is a requested duration, with no hard revocation deadline.
* The client checks the reviewed UUID, live role, UID and boot before
  sending a stop. The private Unix socket accepts only a current boot
  ID. Local account ownership protects it. An ID provides freshness
  and anyone with the same host account can bypass the client checks.
  There is no cluster-wide authorization protocol here.
* Both Linux managers issue full administrative access. Trust the
  operator, local account and private directories. Key removal denies
  fresh logins. Open sessions may last until manager teardown. Forced
  termination can leave stale files. Keep incomplete runs offline and
  preserve their evidence. Never delete a stale manifest to force entry.
* This is one Linux host running KVM managers and PC99 and Arm virt
  QEMU targets. No SSH server is installed in seL4 or its guests.
  Physical HP and Pi boot, resident hardware management, migration
  and sustained availability remain outside this test.

## Recorded trial

[Criteria](criteria.txt) and [tool versions](versions). The [fresh
install](install.gz) from the [pinned files](../../jan01/pair-receive/media.sha256)
and [preflight](check.gz) succeeded. All boots used the retained disks
with setup inputs unset.

1. [Default duration](serve.gz) with early [stop request](stop.json).
   The [PC shell](pc-runtime.shell.gz) and [Arm shell](arm-runtime.shell.gz)
   returned UID 0 and the same roles and boot IDs as their status JSON.
   The [PC](pc-runtime.frame) and [Arm](arm-runtime.frame) console headers
   reported zero skipped bytes. A competing [preflight](busy.gz) and
   the [PC UUID supplied for Arm](wrong.gz) failed. The [supervisor](boot-1/runtime.json)
   stopped after 3005 ms, before the first periodic check. [Both key
   removals](boot-1/operator.json) took 449 ms in total.
2. [Expiry](expiry.gz) with PAIR_SECONDS=24. Supplying the [previous
   Arm ID](arm-runtime.json) failed [as expected](stale.gz). The [new
   Arm session](expiry-status.json) remained accessible. [Two paired
   checks](boot-2/runtime.json) completed before expiry at 24000 ms.
   [Removal](boot-2/operator.json) took 434 ms. Both runs exercised
   cross-role denial and refused fresh logins with revoked credentials.
   Neither exercised the entire default hour or maximum day.
3. [Invalid duration](PAIR_SECONDS=86401.gz), [combined debug
   and serve](PAIR_DEBUG_SECONDS=30.gz) and [debug at 301 seconds](debug-limit.gz)
   were rejected between the first two boots without allocating a generation.

Run component checks outside the live operator environment.

```sh
cargo test --locked --offline -p xtask --test management --bin agentos-ssh
make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
```

[SSH and management](all.gz) passed 5 and 92 tests respectively,
with 123 ignored in management. [Host](host.gz) passed including
771 xtask library tests with 221 ignored. No target OS change.

The following [ordinary boot](normal.gz) completed without an operator
or runtime receipt. No session manifest remained. The [history](boot-3/result.json)
passed [preflight](final.gz) for boot four.
