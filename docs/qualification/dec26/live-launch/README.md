# Matching both QEMU launches in fenced replay

[Issue 556](https://github.com/jordanhubbard/agentos/issues/556) · [Criteria](criteria.txt)

At 7930d87b a shorter edit to the NIC command [failed the reserved
event length check](before.log.gz). Changing bus 16 to bus 15 in
both boards of one transfer preserved the length and [passed](before2.log.gz).
The previous comparisons checked a few selected arguments. Ordinary
fenced replay checked the accelerator and board prefix.

[Replay](../../../../xtask/src/qualification/receiver_series/tcg.rs)
now checks the rest of both launch strings, including memory sharing,
loader, console, NIC, disk and backend paths. Both launches must use
the same scratch and log directories. The check expects the current
argument order and quoting. Changes to the launcher require explicit
review of this contract. It cannot verify file contents behind paths,
authenticate local logs or prove that QEMU executed the logged command.

## Repeat

Follow the [block period replay](../receiver-block50/) through setting
CONTROL_PAIRS and CANDIDATE_PAIRS. In the disposable extraction run

```sh
cp "$p/t1/guest/events.jsonl" "$d/original"
sed 's/virtio-mmio-bus.16/virtio-mmio-bus.15/g' "$d/original" >"$p/t1/guest/events.jsonl"
FENCE_PAIRS="$CONTROL_PAIRS" make GUEST_OS=none qualification-check-live-fence
```

Expect [different source QEMU configuration](changed.log.gz). Restore
the file with `cp "$d/original" "$p/t1/guest/events.jsonl"` and finish
that replay. The [control](control.log.gz) passed three transfers.
The [candidate](candidate.log.gz), [block comparison](comparison.log.gz)
and [TCG comparison](tcg.log.gz) from the [TCG procedure](../live-tcg-inputs/)
all still failed the application deadline. These were archived transfers.
No new board boot, OS gate or deadline qualification is claimed.

* [cargo test --locked --offline -p xtask](all.log.gz) passed 621 with
  33 ignored, including device mutations on each role among the passes.
  An initial binary-only filter selected zero tests.
* [make GUEST_OS=none qualification-check-live-net36](net36.log.gz) passed.
* [make GUEST_OS=none policy-check](policy.log.gz) and [make test-host](host.log.gz)
  passed using the [pinned SDL binary](../cm5-join/remoteos-sdl.digest).
