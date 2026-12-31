# Runtime target restart under SSH supervision · #468

Keep installer and runtime credentials and VMs separate. During each
runtime, hold one authenticated root SSH session through a forced stop
and cold restart of only the target. Require the same management boot
and responsive session before, while absent and after. Keep control
idle during disconnection. Check the original archive prefix, an empty
gap read, and exactly the fresh boot suffix without loss or rotation.
Require full PC99 survivor and display checks again. On Arm require a
fresh admission state and a second full worker lifecycle, with no
implicit replay of an old command. Keep all original pin, credential,
installed disk and enrollment assertions. Preserve timing brackets,
logs and failures. This is a QEMU process cut, no physical reset.
