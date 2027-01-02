# Private fitted keyboard rehearsal

For Linux x86-64 and QEMU only. No physical writes, SSH credentials or
production release. Setup and PC99 are both 8,000,000,000 bytes and
cannot be interchanged. The Pi 5B diagnostic is 16,000,000,000 bytes.
Allow at least 33 GB of free local storage for all raw files.

Obtain the private.tar SHA-256 separately through a trusted channel.
Compare it before extraction. Use a new private directory and run
these commands inside the verified, extracted kit.

    set -eu
    umask 077
    sha256sum --strict -c SHA256SUMS
    mkdir -m700 programs raw
    tar -xf setup-programs.tar -C programs
    make -C programs
    pin=dbe81f0edd491fb9cb94c76a07c59dc88d00b097a1f295ef370b207049eb4515
    for role in setup pc99 pi5b; do
      ./agentos-media --setup-bytes 8000000000 unpack transfer "$pin" 8000000000 16000000000 "$role" "$PWD/raw/$role.raw"
    done
    sha256sum --strict -c disks.sha256

The source replay needs GNU Make, a C compiler with static libc,
OpenSSL and Zstandard development libraries matching the original build.
The installer and writer run on the setup image. Readback remains a
separate host program. Treat any mismatch as a failed rehearsal.
