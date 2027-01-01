# Private agentOS keyboard installation rehearsal

This is a private engineering kit. The only inputs are diagnostic
payloads. No SSH keys or live operating cluster are included. Physical
boot and hardware isolation remain untested. Do not deploy without an
approved operation, device identities, impact assessment and recovery
procedure. Do not distribute outside the authorized test environment.

Use a trusted Linux x86-64 host. Match the tar hash against independent
evidence before extracting into a fresh private directory. Verify the
contents with sha256sum --strict -c SHA256SUMS. The transfer is for a
separate 8000000000-byte setup disk, an 8000000000-byte PC99 disk and
a 16000000000-byte Pi 5B disk. These are exact bytes. Never substitute
nominal product sizes. The setup and PC images have different digests.
Use tested.json for the three raw hashes.

To verify the transfer without opening a device, run from this directory.

    umask 077
    ./agentos-media --setup-bytes 8000000000 verify "$PWD/transfer" \
      224d9304797e726594042aa96b4e4820f783f52f0ebccc21305a4b16e74f911b \
      8000000000 16000000000

See UNPACK.md for file extraction, WRITER.md for restrictions and
READBACK.md for independent verification. Use ./agentos-readback here.
The source replay is setup-programs.tar. Extract separately into a
fresh directory and run make with GNU C, static glibc, Linux headers,
OpenSSL and libzstd development libraries. The built readback program
runs on the workstation only.
