# Admission serial capture controls

[Issue 452](https://github.com/jordanhubbard/agentos/issues/452) ·
[Physical procedure](../../arm-checkpoint.md) ·
[Parser](../../../../xtask/src/qualification/arm.rs)

The additional profile uses the same ordered workload markers and
frozen counter checks as ARM virt. A paused service can account for one
extra denial beyond the three setup denials. The parser rejects mixed
profiles, wrong lengths, duplicated boots and incorrect progress counts.
It reads from one nonblocking descriptor under a strict 16 MiB limit.
The separate asset label remains operator supplied. Neither that label
nor the serial data authenticates the source. A fabricated transcript
can pass. No Pi was attached.

[Selected source](capture.sha256) used the same local scratch base and
toolchain as the [kit](../admission-kit/versions.txt). For the
[component results](checks.txt) run the host commands in the kit notes.
The [five Make invocations](parser.jsonl) used these inputs in order.

1. The synthetic [parser fixture](parser.fixture) passed the syntax check.
2. An actual QEMU virt node-fat.serial from the kit was rejected.
3. The raspi4b sd-board.serial from the same build was rejected.
4. A FIFO with no writer was rejected without waiting for input.
5. A sparse 16777216-byte file was rejected.

```sh
make qualification-pi5-capture PI5_PROFILE=admission PI5_ASSET=parser-fixture-only \
  PI5_CAPTURE="$PWD/docs/qualification/dec21/admission-capture/parser.fixture"
```

Repeat with the other files as PI5_CAPTURE and require a failed result.
The positive fixture is for parser testing only. Never use it as a
physical receipt.

The [ARM regression](regression.json) reran
`make qualification-arm-admission` in 83.672 s, including [fault
and SD controls](retest.jsonl). Its SHA256SUMS was identical to the
[kit build](../admission-kit/arm.sha256). The overlay also included the
independent UEFI manifest selection from issue 451. No firmware
installation path is exercised by this regression.
