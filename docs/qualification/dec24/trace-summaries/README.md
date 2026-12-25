# Launcher timing integrity for #492

The runner prints peer, batch and, for paired workloads, combined costs
before the serial frame. Previously the release reader recomputed costs
but ignored missing or contradictory launcher reports. It now requires
canonical output in order, once each, before the frame. This assumes
the pinned launcher format. Replays of older formats can still recover
timings but cannot qualify without matching receipts. A consistent edit
of both sources could still fool this check. The runner remains trusted.

## Reproduction

From the repository root with the qualification toolchain, run in Bash.

```bash
replay=$(mktemp -d)
archive=docs/qualification/dec24/trace-snapshot/framing/series
for i in {1..30}; do
    gzip -dc "$archive/$i.log.gz" > "$replay/$i.log"
    cp "$archive/$i.rc" "$replay/"
done
AOS_TRACE_REPLAY="$replay" make -f mk/qualification.mk qualification-trace-paired
sed -n '/^\[xtask:test\] peer timing /p' "$replay/2.log" > "$replay/swap"
sed -i "/^\\[xtask:test\\] peer timing /{r $replay/swap
d;}" "$replay/1.log"
AOS_TRACE_REPLAY="$replay" make -f mk/qualification.mk qualification-trace-paired
```

Both commands must fail. [Original](frame.json) matched all 30 but
lacks current [image evidence](frame.out). [Substitution](swapped.json)
failed on boot 1 alone and [stopped at the new gate](swapped.out).

Repeat the extraction with `docs/qualification/dec24/trace-cutoff/bound/series`.
[Original](original.json) matched 27 and left deadline failures 27–29
unscored. Recomputed timings matched the archived offline.json byte for
byte. For [faults](faults.json) apply these edits to that private copy
and rerun. The four altered boots returned false. Both [original](original.out)
and [modified](faults.out) still failed the incomplete series check first.

```bash
sed -i '/^\[xtask:test\] peer timing /d' "$replay/1.log"
sed -i '/^\[xtask:test\] batch timing /p' "$replay/2.log"
sed -i '/^\[xtask:test\] paired timing /s/.$//' "$replay/3.log"
sed -i '/^\[xtask:test\] peer timing /s/"baseline_max":[0-9]*/"baseline_max":0/' "$replay/4.log"
```

The [first unit run](initial-fixture.txt) used a serial-only fixture
without launcher metrics. Switched to the complete cutoff capture.
[Source manifest](host.gz) covers the tested private copies. These are
host checks and archived QEMU replays. No new OS or cost claim.

[make test-host](host.log.gz) passed. [cargo test --locked --offline -p xtask](xtask.log.gz) passed 505 tests with 10 ignored.
