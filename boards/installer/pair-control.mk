# SPDX-License-Identifier: BSD-2-Clause
# QEMU-only targets. No disks, signing keys or credentials from the operator.
.DEFAULT_GOAL := all
.PHONY: all pc-target arm-target verify
all: pc-target arm-target
	cd arm && sha256sum --strict -c boards/qemu-aarch64/admission.sha256
	cd pc/build && sha256sum --strict -c ../../pc-admission.sha256
	@printf '%s\n' '{"passed":true,"physical":false,"qemu_only":true}' >result.json

verify:
	sha256sum --strict -c SHA256SUMS
	test ! -e result.json && test ! -L result.json
	test ! -e arm && test ! -L arm && test ! -e pc && test ! -L pc

# Start from the exact diagnostic recipe whose digest is covered by the
# source tar. Select the admission build, retain debug data in the module
# and use the original GRUB configuration. Keep the input manifest intact.
pc-target: verify
	mkdir -m700 pc
	tar xf pc-sources.tar.zst -C pc
	sed -e 's/PC99_ADMIT=0/PC99_ADMIT=1/' \
	  -e 's/llvm-objcopy --strip-debug/cp/' \
	  -e '/sed .*gfxpayload/c\	cp src/boot/iso/boot/grub/grub.cfg build/boot/grub/grub.cfg; \\' \
	  -e 's|../pc-rebuild.sha256|../../pc-admission.sha256|' pc/Makefile >pc/admission.mk
	+timeout -k 10 600 $(MAKE) -C pc -f admission.mk -j4

arm-target: verify
	mkdir -m700 arm
	tar xf control-sources.tar -C arm
	+timeout -k 10 900 $(MAKE) -C arm -f boards/qemu-aarch64/control.mk
