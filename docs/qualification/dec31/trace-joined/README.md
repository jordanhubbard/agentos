# Aligned requester and paired collector under trace pressure

[Issue #492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [UTC launches](order) · [Lab](base) ·
[Reader parent](reader) · [Environment](versions)

The [collector-only pilot](../trace-group/) missed one direct median.
At those fixed IPC measurements the remaining allowance was 111 ticks.
The [aligned writer](../trace-lanes/) had observed post-return medians
below that. We combined the two patches and rotated the order of stock,
collector only (group) and both changes (joined) across three rounds.
Each boot alternated the plain and traced arms over 100 generations
under pool exhaustion. Each arm has one direct STATUS and a batch of
64, with four denials. The active 2 ms per 50 ms reservations, one
wake and one second through drain remain required. Elapsed guest
counter intervals at 62.5 MHz include scheduling and host effects.

## Identity check

The group and stock requester hashes agree. The joined and group
collectors **fail full ELF identity**. The writer patch changes a
shared header. We saved both collector builds in the lab and compared
their [hashes](collector.sha256) at three levels. Both stripped ELFs
and both binary outputs matched byte for byte with cmp. See also
[group headers](group.headers.gz) and [joined headers](joined.headers.gz).
Those extra comparisons explain why the measurements are still of
interest. They do not replace the original check. The reader validates
each exact two-line hash receipt, then counts distinct experimental
collector identities for the screen. These files assume trusted storage.

## Reproduce

Use the [private clone procedure](../trace-asymmetric/#reproduction)
with the revision, versions and order above. Leave stock and restored
unpatched. Apply ../trace-group/trial.patch.gz for group and the
local trial.patch.gz for joined and rx. Reverse after each launch.
Record the two linked files before changing builds. For the first
group and joined builds save log_drain.elf outside the tree as
group.elf and joined.elf respectively and use llvm-objdump -d on the
requester for the archived assembly.

```sh
sha256sum _build/qemu_virt_aarch64/{child_spawn_parent,log_drain}.elf >"$SCHED_WORK/paired/$n.elf"
```

From the directory with the saved collectors run

```sh
for p in group joined; do
    llvm-objcopy --strip-debug "$p.elf" "$p.strip"
    llvm-objcopy -O binary "$p.elf" "$p.bin"
    llvm-readelf -S -l "$p.elf" >"$p.headers"
done
sha256sum {group,joined}.{elf,strip,bin}
cmp group.strip joined.strip
cmp group.bin joined.bin
```

From this checkout unset SCHED_WORK for the saved data or point it
at a fresh run with the same pinned images. Both Make targets also
run the writer and collector component tests.

```sh
make GUEST_OS=none qualification-trace-joined-replay
make GUEST_OS=none qualification-trace-joined-screen
cargo test --locked --offline -p xtask --lib stock_schedule_does_not_authorize_private_code -- --nocapture
make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
```

## Measurements

Each cell gives percent median rate loss / percent p99 latency growth.
Negative values indicate higher measured rate or lower latency.
Thresholds are strictly below 5% and 10% respectively, before rounding.

| Boot | Direct | Batch | Combined | Max drain ms |
|---|---:|---:|---:|---:|
| stock-1 | 9.89 / -91.87 | 2.59 / 30.66 | 2.8 / 30.76 | 441.49 |
| stock-2 | 6.56 / 6.13 | -1.57 / -24.52 | -0.38 / -24.51 | 299.45 |
| stock-3 | -2.75 / 4398.77 | 2.36 / 36.63 | 3.62 / 36.11 | 254.49 |
| group-1 | 7.03 / 4253.41 | 0.67 / -19.38 | 0.81 / -19.31 | 299.8 |
| group-2 | 4.35 / -96.37 | -0.18 / -19.16 | -0.72 / -19.45 | 304.68 |
| group-3 | 2.12 / 2252.02 | 10.47 / -16.66 | 8.83 / -16.63 | 302.83 |
| joined-1 | 2.39 / 2649.93 | 2.53 / 27.41 | 2.98 / 27.3 | 501.35 |
| joined-2 | 10.82 / 1230.43 | -325.57 / -0.11 | -63.17 / 0.2 | 99.28 |
| joined-3 | -0.32 / 4391.64 | 1.76 / 31.76 | 2.4 / 54.51 | 401.73 |

All three joined boots failed direct p99. Traced post-return medians
were 84, 85.5 and 90.5 ticks. At the traced **total** p99 ranks,
generations 6, 93 and 48 spent 2,676,906, 2,455,606 and 2,673,042
ticks in the IPC interval and 288, 77 and 204 ticks after return.
P99s of individual components cannot be added. Sorting IPC alone
leaves p99 above 110% of the plain total p99 for joined-1 and joined-3,
even charging zero after return. In joined-2 the IPC-only p99 is
132,681 against plain total p99 of 184,578. Removing post-return time
changes the rank there. These are fixed-sample bounds. The interval
includes descheduling and does not identify service CPU cost or predict
what would happen with a different schedule.

## Verdict

All eleven [boots](paired/) passed protocol including RX recovery and
restoration. [Replay](replay.gz) passed. The [screen](screen.gz)
returned Make status 2 with full collector identity false and zero of
three joined boots within all six limits. Fresh controls passed zero
of three stock and one of three group. For joined-2 generation 44
crossed the direct limit after IPC return while 93 crossed before
return. Both other joined boots already had three crossings by return.
A future test must address delays inside the direct call and preserve
the workload, scheduling bounds and both arms. No promotion, production
OS change, new OS gate, 30-boot qualification or physical claim.

[Negative replay](bad.gz) replaced joined-1.elf with group-1.elf in
a private copy of paired and failed specifically at joined-1.
[Host tests](host.gz) passed with 687 focused tests and 178 ignored.
The [stock guard](guard.gz) checks 24 private images. [Regression
replays](regress.gz) covered lanes, group, offset, twin and endpoints
during development. [Final group replay](group-final.gz) repeated the
shared link check after the RX pins and receipt comparison were final.
