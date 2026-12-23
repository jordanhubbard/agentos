# Mixed ARM soak restart after host reboot

[Issue 460](https://github.com/jordanhubbard/agentos/issues/460) requires
86400 uninterrupted seconds on clean source 6ec80363878f3f0b6bce95bd99c9835635fd5d0d.
The [journal](services.txt) shows a system reboot at 11:00:01 UTC on
December 22. One second later both jobs stopped. Neither has a final
result or demonstrated cleanup. A successful service stop cannot satisfy
the workload gate.

|Evidence|Completed pairs|Interrupted step|Duration before termination|
|---|---:|---|---|
|[Pinned run](soak-7qAVVg.json) and [events](soak-7qAVVg.jsonl)|27|mixed-27|8 h 13 min|
|[Separate modified control](soak-BbufAN.json) and [events](soak-BbufAN.jsonl)|48|move-48|13 h 54 min|

Both checks below correctly returned nonzero. The modified control
also fails the source check. No cycles are combined.

```sh
base=$HOME/.cache/agentos/next.ftY9dNpZ/period/preflight
export SOAK_REVISION=6ec80363878f3f0b6bce95bd99c9835635fd5d0d
SOAK_RUN="$base/soak-eoi/_build/evidence/soak-7qAVVg" make qualification-check-soak
SOAK_RUN="$base/clean/_build/evidence/soak-BbufAN" make qualification-check-soak
```

After confirming both services stopped, a free SSH port and an unchanged
clean checkout, a new run started on madmax at 22:17:26 UTC December 23.
The command was make qualification-soak QEMU_TEST_SSH_PORT=12748 in
the soak-eoi checkout with SDK 2.3.1-agentos-e60776ac-cr2, QEMU 10.2.1
and a 26-hour service timeout. The new evidence directory is soak-ztnXGi.
Inspect agentos-qualification-soak-eoi-1223.service before any restart.
