# Disconnect the installed pair console during SSH transfer

[Criteria](criteria.txt) · [Base](base) · [Operator kit](../pair-watch/client-pins)
· [Implementation](../../../../xtask/tests/pair_console/transport.rs)

The [interrupted watch](../pair-watch/) stopped between requests.
This test cuts one TCP stream while the server is still sending data.
It runs the same packaged clients against the installed PC99 and Arm
virt pair via separate Linux managers on one QEMU host.

Each control fetch goes through a private single-connection loopback
relay. On a second connection the relay forwards the control's total
server-to-client byte count minus half the observed console payload
length. It requires at least one further byte from the server before
closing the connection. Counts include handshake and protocol traffic.
The relay never decodes SSH, so the cut does not identify a particular
plaintext byte or establish how much plaintext OpenSSH delivered.

For each fetch the harness creates a private manifest under disposable
operator scratch, gives the selected key a temporary hard link and
changes the port prefix of the host pin for forwarding. The host key
is unchanged. The test checks the key's link count and original
manifest after cleanup. No guest, firewall or production code changes.

| Role | Complete TCP bytes | Forwarded before cut | Published frames on failure | Console bytes on retry |
|---|---:|---:|---:|---:|
| arm-runtime | 5718 | 4180 | 0 | 3077 |
| pc-runtime | 13686 | 8200 | 0 | 10973 |

Both final runs with [umask 022](cut022.gz) and [077](cut077.gz)
gave these results. Each cut required a failed management SSH
request, exit 1, empty stdout and an empty archive. A direct retry
against the original endpoint returned the identical frame and
receipt, including the boot, offsets and archive digest. This assumes
a quiet console. Automatic failover, dynamically growing output,
power-loss durability and physical console access remain untested here.

The [initial compile](build.gz) failed on PathBuf conversion and
[passed](build2.gz) with explicit JSON serialization. The [first
run](cut.gz) passed under 077. Under [022](normal.gz) the relay
timed out waiting for a connection. Its new manifest directory
depended on the caller's umask. The final test explicitly sets 0700
and checks the directory before starting a watcher.

## Repeat

Use the [saved pair environment](../pair-runtime/) and authenticate
the [private kit](../pair-watch/). Set PAIR_CLIENTS to its extracted
absolute directory. A source build is also supported by unsetting
PAIR_CLIENTS. This test requires Linux, a private loopback network,
a hard-link capable scratch filesystem and no other operator activity.

    make GUEST_OS=none check-qemu-pair
    taskset -c 0-15 make GUEST_OS=none serve-qemu-pair PAIR_SECONDS=240

While the window is published run in a second terminal with the same
PAIR_STATE and client selection.

    (umask 022 && make GUEST_OS=none test-pair-console-cut)
    (umask 077 && make GUEST_OS=none test-pair-console-cut)
    make GUEST_OS=none test-pair-console-watch test-pair-console-resume

The [watch](watch.gz) and [resume](resume.gz) regressions passed in
this window before the final harness permission fix. Request stop
using the reviewed Arm boot, wait for supervisor success and rerun
check-qemu-pair. [Boot 6](serve.gz) completed [three checks](runtime.json).
[New logins were denied](operator.json) after revocation. That check
does not terminate existing shells. Endpoint details and console data
stay private. Preflight went from [6](pre.gz) to [7](post.gz).
The [host suite](host.gz) passed with 774 passed and 223 ignored
in the focused Rust suite.

    make -j4 GUEST_OS=none test-host BUILD_TMP_DIR="$(mktemp -d)"
