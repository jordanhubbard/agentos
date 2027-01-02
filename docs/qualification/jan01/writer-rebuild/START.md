# Private keyboard rehearsal on Linux x86-64

For a disposable QEMU lab only. The setup disk boots on x86-64 UEFI.
It offers a local menu to prepare a PC99 or Raspberry Pi 5B diagnostic
disk. These are synthetic capacities. There are no enrolled SSH keys.
No physical write, installation or hardware qualification is authorized.

Verify the archive SHA-256 against a trusted independent receipt before
extracting into a fresh private directory. In that directory, use a
compatible Linux toolchain with GCC, static glibc, Linux headers,
GNU Make, OpenSSL and libzstd development libraries.

    set -eu
    umask 077
    sha256sum --strict -c SHA256SUMS
    mkdir source
    tar -xf setup-programs.tar -C source
    make -C source
    pin=5d2f2b445c3f16d5990556411209c83b7216556baedb66b706672643f26ca7fc
    ./agentos-media verify transfer "$pin" 136315392 251659776
    mkdir raw
    for role in setup pc99 pi5b; do
        ./agentos-media unpack transfer "$pin" 136315392 251659776 "$role" "$PWD/raw/$role.raw"
    done
    sha256sum --strict -c disks.sha256

The source rebuild checks the keyboard installer, writer and separate
host readback tool. The installer and writer are in the setup initrd.
The included agentos-media receiver is a Linux executable built from
the agentOS checkout. The source archive covers the three C programs
only. Treat checksums as integrity checks, not signatures. Do not run
the writer or attach a physical device. Keep this kit private.
