# GCC package check for keyboard setup

Keep the 35-file keyboard bundle and the GRUB profile unchanged.
Use the signed snapshot chain for both GCC source versions and their
three amd64 binary packages. Match all nine GCC system inputs in
the keyboard linker inventory and the package notices to extracted
files. Unpack both source packages and check changelogs offline. Reject
wrong package selection, changed members, substituted symlinks and extra
archives. Retain failures. No package installation or compiler rebuild.

Inspection of the installed copyright paths showed two links into
gcc-15-base and gcc-16-base. Include those two notice providers
alongside the three binary packages, for five .deb files in total.
