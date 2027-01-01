# SSH placement and console reads on private IPv4

[Criteria](criteria.txt) · [Input versions](versions) · [Cold restart](../usb-restart/) · [Issue 468](https://github.com/jordanhubbard/agentos/issues/468)

The placement CLI now accepts an optional address per member of MGMT_POOL.
The console reader accepts MGMT_ADDRESS for live reads only. Both default
to 127.0.0.1. Use literal RFC 1918 addresses on a separate management
network. The address filter provides no authentication. The operator
must protect this inventory, pin host keys independently and protect each
root identity. These keys grant administrative shells on the dedicated
Linux managers. Never use installation identities for runtime access.

For example, after enrollment, substitute actual boot IDs and credentials
in this Bash example. Use a dedicated known_hosts file with the address
for port 22 or [address]:port for a nonstandard port. Use absolute paths.

```bash
export MGMT_POOL='[
 {"address":"10.77.0.11","port":22,"boot":"11111111-1111-4111-8111-111111111111",
  "identity":"/private/arm/key","known_hosts":"/private/arm/pin"},
 {"address":"10.77.0.12","port":22,"boot":"22222222-2222-4222-8222-222222222222",
  "identity":"/private/pc/key","known_hosts":"/private/pc/pin"}
]'
make GUEST_OS=none management-place
make GUEST_OS=none management-place-pc
MGMT_ADDRESS=10.77.0.11 MGMT_PORT=22 MGMT_IDENTITY=/private/arm/key \
 MGMT_KNOWN_HOSTS=/private/arm/pin MGMT_ARCHIVE=/private/arm/new.frame \
 make GUEST_OS=none management-read
```

The two placement commands submit fixed diagnostic jobs. Reconcile an
uncertain outcome with management-reconcile-arm or management-reconcile-pc
using the original MGMT_MANAGER and MGMT_REQUEST. Never automatically
resubmit after a connection loss. Verify a replacement host out of band
before changing its pin or boot record. Inventory accepts 1–16 distinct
endpoints and boot IDs. DNS names, public addresses, link-local addresses,
IPv6 and zero ports are excluded.

## Reproduction

Use the [USB pair prerequisites](../usb-pair/) with compact profile,
offline Cargo dependencies, systemd socket utilities, iproute2, util-linux
and sudo permission for a temporary network namespace. Set MGMT_ARM,
PC99_ADMIT_DISK, USB_MODULE and MGMT_DEPS as in that lab.
Only namespace setup uses root. The sysctl applies inside that namespace.
No external interface is present. Adjust CPU affinity for the test host.

```bash
umask 077
export TMPDIR=/var/tmp MGMT_PROFILE=compact CARGO_NET_OFFLINE=true
work=$(mktemp -d)
run_private_manager_test(){ sudo -n /usr/bin/unshare --net /bin/sh -ec '
/usr/sbin/ip link set lo up
/usr/sbin/ip addr add 10.77.0.11/32 dev lo
/usr/sbin/ip addr add 10.77.0.12/32 dev lo
/usr/sbin/sysctl -qw net.ipv4.ip_unprivileged_port_start=0
uid=$1; gid=$2; shift 2
exec /usr/bin/setpriv --reuid "$uid" --regid "$gid" --init-groups --no-new-privs /usr/bin/env -i "$@"
' sh "$(id -u)" "$(id -g)" HOME="$HOME" USER="$USER" PATH="$PATH" TMPDIR=/var/tmp CARGO_NET_OFFLINE=true MGMT_ARM="$MGMT_ARM" PC99_ADMIT_DISK="$PC99_ADMIT_DISK" USB_MODULE="$USB_MODULE" MGMT_DEPS="$MGMT_DEPS" MGMT_PROFILE=compact MGMT_RESULT="$MGMT_RESULT" "$@"; };
MGMT_RESULT="$work/first" run_private_manager_test make GUEST_OS=none test-usb-placement-ip
MGMT_RESULT="$work/restart" run_private_manager_test taskset -c 8,10,12,14 make GUEST_OS=none test-usb-placement-ip-restart
MGMT_RESULT="$work/loop" taskset -c 0,2,4,6 make GUEST_OS=none test-usb-placement
make GUEST_OS=none test-management-place test-usb-placement-replay
cargo test --locked --offline -p xtask --bin agentos-console --bin agentos-place
cargo test --locked --offline -p xtask --test management
make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
```

## Observations

|Run|Elapsed in test runner|PC frame bytes|Arm frame bytes|
|---|---:|---:|---:|
|[Private pair](first/result.json)|58.55 s|10973|3077|
|[Cold restart](restart/result.json) including both boots|110.95 s|10973 → 10973|3077 → 3079|
|[Default loopback](loop/result.json)|54.26 s|Separate existing checks|Separate existing checks|

The first run preceded the added unavailable-peer and old-pin checks.
The restart test exercised both. Each previous host pin failed on reuse
of its IP. An unavailable second endpoint prevented PC placement even
with the eligible PC first. Crossed credentials, stale boots and wrong
roles were refused. Compare [initial](restart/addresses.json) and
[replacement](restart/restart/addresses.json) boot IDs. Each private
console frame matched an independent direct SSH read and a crossed pin
produced no frame. The loopback run used no address override.
Both CLI suites passed (8 and 12 tests), as did three archived placement
checks, management (21 passed, 27 ignored) and test-host (xtask library
718 passed, 195 ignored). Logs are gzip files with adjacent exit codes.
Treat captured terminal bytes as data. No private key is needed for replay.

Two TCP proxies on loopback aliases forward SSH to dedicated QEMU
managers. Placement, reconciliation and live console reads used these
proxies. Setup, installer and independent checks used local forwards.
This isolates the client addressing and identity checks. It provides
no evidence for physical NICs, a routed LAN, Pi firmware, real disk
writes, failover or the unresolved intermittent late Arm read.
No guest, kernel or target authority changed.
