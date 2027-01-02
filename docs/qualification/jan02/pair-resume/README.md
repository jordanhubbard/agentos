# Resume console inspection on the installed QEMU pair

Follow [the saved runtime procedure](../pair-runtime/). Use a second
terminal with the same PAIR_STATE and select one manager. These are full
root credentials, even for read commands. Use only a private terminal.

```sh
export PAIR_ROLE=arm-runtime
make -s GUEST_OS=none pair-console
```

Copy the first line's collector UUID and decimal next byte offset into
the two variables. Keep them together for that role. Use the same
procedure separately for pc-runtime.

```sh
PAIR_BOOT='replace-with-collector' PAIR_OFFSET='replace-with-next' \
  make -s GUEST_OS=none pair-console-next
```

A successful command issues one snapshot request over pinned SSH. It
checks the live manager UID, role and boot on the same connection. Only
advance the cursor after success. The next offset counts original bytes,
including line endings. The printed addresses on data rows are hexadecimal.
Escapes can occupy several display characters. An unchanged offset with
an empty body means there were no new bytes at snapshot time. Nonzero
skipped means the collector discarded that many bytes since the requested
offset. Save that loss with the output. On a boot change inspect a new
full snapshot before selecting another cursor. A collector identifies
a Linux manager boot, not the identity of a remote workload.

The [existing snapshot](../pair-console/) still reads from zero and
ignores PAIR_BOOT and PAIR_OFFSET. Only pair-console-next consumes both.
It reuses the existing capture request grammar, bounded reader, frame
checks and escaped output. This is a read of retained target output.
It does not change the capture protocol, persist offsets, install a
service in seL4 or mediate the administrator's other shell commands.

## Reproduction

Use the [private install procedure](../../jan01/pair-receive/OPERATOR.md)
with a new PAIR_STATE and check-qemu-pair. Use the private Arm virt
and PC99 media with the recorded hashes, not the physical Pi diagnostic
image. In the first terminal run the following.

```sh
PAIR_SECONDS=180 make GUEST_OS=none serve-qemu-pair
```

During the published window use a second terminal with the same state
and run `make GUEST_OS=none test-pair-console-resume`. This opt-in test
expects quiet consoles with two or more display rows and no loss.
It reads both roles through the real operator binary. It never prints
the payload. End the window using pair-stop as in the runtime guide and
wait for the supervisor to exit before checking history again.

## Observations

[Predeclared criteria](criteria.md) · [Input pins](../../jan01/pair-receive/media.sha256)
· [Admission rule](../arm-service-progress/) · [Issue 468](https://github.com/jordanhubbard/agentos/issues/468)

* [First](install.gz) and [second](install2.gz) fresh installations
  restricted to logical CPUs 0,2,4,6,8,10,12,14 missed Arm admission.
  Counts went from 204 to 3271 in 500093291 ns and 37 to 3176 in
  500135331 ns. Both fourth samples fell below 4096. Neither incomplete
  directory was reused. Retain these failures when evaluating stability.
* [Third install](install3.gz) used the same virtual media and the host
  default 0–31 affinity in a new directory. [Arm](install-arm.json)
  reached 9197. [Preflight](check3.gz) passed. The observed differences
  do not establish a CPU affinity effect. The 500 ms interval, minimum
  progress and admission checks were unchanged.
* [Boot](serve3.gz) used only the retained disks with setup inputs unset.
  [Arm](runtime-arm.json) reached 8204. The [live test](live.gz)
  compared exact escaped payload suffixes starting at byte 2 of 3077
  on Arm and 64 of 10973 on PC. Seven refusals per role produced empty
  stdout. The separate Make commands returned empty frames at the end
  of both the [Arm](arm-runtime.end) and [PC](pc-runtime.end) consoles.
  Reusing the installation manager UUID failed on [Arm](arm-runtime.stale)
  and [PC](pc-runtime.stale). No live rotation loss occurred.
* [Stop](stop.json) after [one periodic check](runtime.json) ended the
  180 second window at 13163 ms. [Revocation](operator.json) denied
  new sessions. Open shells are outside that guarantee. [History](result.json)
  and [preflight](final.gz) passed. A [late request](expired.err)
  failed without output. No physical device, resident SSH service,
  Pi execution or long-duration availability was tested.

[Client tests](client.gz) passed five cases including frame loss and
escaping. [Host tests](host.gz) passed including 773 xtask library
tests with 222 ignored. Commands were `make GUEST_OS=none test-management-ssh`
and `make -j4 GUEST_OS=none test-host BUILD_TMP_DIR="$(mktemp -d)"`.
