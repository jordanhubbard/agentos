# Reuse of the prior drain position under serial pressure

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Base and tools](versions) ·
[Launch order](order.txt) · [QEMU captures](paired/)

## Question and boundary

The paired protocol waits until the consumer has taken the direct and
batch records. Can the next direct write use that empty position to
avoid a separate acquire and free space calculation? The
[trial patch](candidate.patch.gz) stores the matching acquired tail
inside the measured drain interval. The next traced call uses the
[private position](credit.h) if both cursors still match, magic is
valid and 94 bytes fit without wrap. Otherwise it uses the earlier
[checked reservation](../trace-pair-space/pair_space.h). Both paths
publish the 19-byte event immediately. The [batch](../trace-pair-span/span.h)
writes decisions in place when possible and publishes all 75 bytes
at once with one signal. The comparison against stock includes those
earlier changes too.

This optimization assumes one writer, one advancing consumer, no
intervening writes, no reset or remapping and an acquire from the same
ring. Equal indices cannot distinguish reuse across lifetimes. The
collector can see unpublished page bytes and must respect head. This
is a private paired experiment and supplies no general cross-tenant
buffer authority. No scheduling or capability changes were made.

## Host checks

[The host sequence](stale.c) counts 97 reuses and fallbacks at
generations 1, 44 and 87 for a 25-byte initial record followed by
100 pairs. This is a host count. There is no guest hit counter.
The check also forces seven stale or invalid cases at every offset,
comparing the whole page and token against the previous reservation.
The [other drivers](host.h) cover eight capacities and four consumer
positions per offset, 50,000 concurrent pairs, loss wrap and the
serial sink before and between releases. See [GCC](check-credit.gz),
[Clang ASan and UBSan](asan.gz) and [GCC ThreadSanitizer](tsan.gz).
The first runs before adding the sequence counter are [here](host-credit.gz)
and [here](san-credit.gz).

## Pilot result

Keep stock. All six paired boots, the separate sustained RX boot and
the restored stock boot passed functional checks. Zero of three
candidates met the six cost limits. Two of three initial controls did.
Do not promote the trial to the 30-boot campaign. Each row shows median
rate loss / p99 latency increase in percent against its own plain arm.
Thresholds are strictly below 5 / 10. Negative values favor tracing.
Maximum drain time includes any intervening control work.

| Boot | Direct | Batch | Combined | Max drain ms |
| --- | ---: | ---: | ---: | ---: |
| stock-1 | −32.87 / −3.03 | −30.95 / 2.85 | −30.51 / 1.75 | 350.34 |
| credit-1 | 13.06 / 5.44 | 46.57 / 2.72 | 47.99 / 2.65 | 546.14 |
| credit-2 | 13.85 / −1.30 | 48.88 / 25.83 | 48.90 / 47.47 | 451.15 |
| stock-2 | 2.02 / −67.01 | 5.87 / 22.80 | 5.99 / 0.57 | 445.87 |
| stock-3 | −19.38 / −5.72 | −0.17 / −15.69 | 0.04 / −15.60 | 453.44 |
| credit-3 | 14.77 / 4351.83 | 4.68 / −15.71 | 5.88 / −11.24 | 450.61 |
| RX | −7.12 / −95.83 | 8.77 / 48.14 | 6.60 / 2.03 | 203.19 |
| Restore | −5.48 / −91.10 | −1.01 / −2.83 | −0.58 / −2.89 | 348.95 |

At 62.5 MHz, the [replay](replay.gz) calculated direct rate budgets
of −170, −53 and −261 ticks for the candidates using the
[integer test](../trace-words/). Traced IPC medians alone were
4622.5, 4550 and 5146.5 ticks against plain total medians of 4230,
4272.5 and 4641.5. Even eliminating all post-return work cannot pass
those fixed samples. The third candidate also missed p99 by IPC return.
These measurements include scheduling and host contention. They do not
isolate a causal effect or predict timings after a service change.

Each ordinary Arm virt boot used one Cortex-A57 TCG vCPU, 100 pressure
generations and both arms of a direct STATUS request plus 64 calls.
The requester, serial service and collector kept their 2 ms per 50 ms
reservations. The six pilots cover 78,000 measured calls. RX injected
40 bursts of 1024 bytes. The restored image matched the initial SHA-256.
No kernel changes, full OS gate or bare metal results are claimed.

## Reproduction

From an initialized checkout use the SDK recorded in versions for both
MICROKIT_SDK and SEL4_SDK. For offline replay use cached Cargo crates.

```sh
p=docs/qualification/dec28/trace-drain-credit
make GUEST_OS=none qualification-trace-credit-replay
make GUEST_OS=none test-trace-drain-credit CC='clang -fsanitize=address,undefined -fno-sanitize-recover=all'
make GUEST_OS=none test-trace-drain-credit CC='gcc -fsanitize=thread -fno-pie -no-pie'
make -k GUEST_OS=none qualification-trace-turn-replay $(cat "$p/../trace-admission/targets.txt")
cargo test --offline --locked -p xtask --lib
make GUEST_OS=none test-host
make GUEST_OS=none policy-check
cargo fmt -p xtask -- --check
```

For fresh captures use a disposable checkout with the same source,
CPU topology and board build inputs. Keep all logs and exit codes.
Only use the patch for the two targets shown. A passing replay checks
evidence integrity and protocol behavior. Read PILOT_COSTS separately.

```sh
set -eu
p=docs/qualification/dec28/trace-drain-credit
w=$(mktemp -d)
mkdir "$w/paired"
gzip -dc "$p/candidate.patch.gz" > "$w/change.patch"
for name in stock-1 credit-1 credit-2 stock-2 stock-3 credit-3 rx restore; do
    case "$name" in
        credit-1|credit-3) git apply "$w/change.patch" ;;
        stock-2|restore) git apply -R "$w/change.patch" ;;
    esac
    target=test-trace-paired
    if test "$name" = rx; then target=test-serial-rx-pressure; fi
    rc=0
    timeout -k 15 580 taskset -c 8,10,12,14 make -j4 "$target" QEMU_TEST_TIMEOUT=300 >"$w/$name.log" 2>&1 || rc=$?
    echo "$rc" > "$w/paired/$name.rc"
    sha256sum _build/qemu_virt_aarch64/agentos.img > "$w/paired/$name.sha256"
    gzip -nc "$w/$name.log" > "$w/paired/$name.log.gz"
done
SCHED_WORK="$w" make GUEST_OS=none qualification-trace-credit-replay
```

[Negative checks](negative.gz) rejected a duplicate control substituted
for restoration, a control and matching hash substituted for credit-2,
and credit-3 without IPC rows. The [60 earlier replay targets](history.gz)
passed including reproduction of both historical M3 cost failures.
The [Rust library](lib.gz) passed 642 tests with 91 ignored. The
[host suite, policy and formatting](host.gz) passed. Host checks
overlapped portions of the live runs on other logical CPUs.
