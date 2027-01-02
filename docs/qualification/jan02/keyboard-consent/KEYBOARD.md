# Private keyboard rehearsal

These diagnostic images were prepared for emulation. No installation,
physical boot or Pi payload execution is established. SSH is disabled.
Keep this archive private. Use a compatible Linux build host and verify
the archive digest via a trusted separate channel before extraction.
Run as an ordinary user inside a fresh mode 0700 extraction directory.
Stop on any failure. Compare the setup, PC and Pi capacities in that order
with the independently reviewed inventory. Never pass a device path.
The setup-programs archive contains the agentOS installer and writer
sources only. It cannot rebuild the whole setup disk.

Verify the contents and all three decoded images before extracting.

**HP diagnostic startup** — On every boot press F10 then F6 within 12 seconds of the firmware prompt. Wrong or missing keys shut down the diagnostic. This checks local intent only. Anyone controlling the firmware keyboard can start it.

```sh
sha256sum -c SHA256SUMS
./agentos-media --setup-bytes 201327104 verify transfer 8beb1e6f9a558ba32f5524e46e38dfd4eef83a358b66bda82fd5f2f96e32083f 136315392 251659776
```

Optional extraction into this private directory requires 589302272 free bytes.

```sh
./agentos-media --setup-bytes 201327104 unpack transfer 8beb1e6f9a558ba32f5524e46e38dfd4eef83a358b66bda82fd5f2f96e32083f 136315392 251659776 setup "$PWD/setup.raw"
./agentos-media --setup-bytes 201327104 unpack transfer 8beb1e6f9a558ba32f5524e46e38dfd4eef83a358b66bda82fd5f2f96e32083f 136315392 251659776 pc99 "$PWD/pc99.raw"
./agentos-media --setup-bytes 201327104 unpack transfer 8beb1e6f9a558ba32f5524e46e38dfd4eef83a358b66bda82fd5f2f96e32083f 136315392 251659776 pi5b "$PWD/pi5b.raw"
sha256sum -c disks.sha256
```
