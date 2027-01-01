# SPDX-License-Identifier: BSD-2-Clause
# Offline source kit. Keep Pi diagnostics separate from virt admission.
.DEFAULT_GOAL := control
.PHONY: control
control:
	sha256sum --strict -c control.sha256
	test ! -e admission && test ! -L admission
	$(MAKE) rebuild
	mkdir -m700 build/port
	cp build/qemu_virt_aarch64/manager.elf build/qemu_virt_aarch64/first.elf \
	  build/qemu_virt_aarch64/second.elf build/qemu_virt_aarch64/service.elf build/port/
	sed -e '/^<system>$$/r boards/rpi5/port.xml' \
	  -e 's|<protection_domain name="controller" priority="100">|<protection_domain name="controller" priority="97" budget="1000" period="10000">\n        <map mr="front" vaddr="0x5002000" perms="rw"/>|' \
	  boards/rpi5/admission.system >build/port/port.system
	$(MAKE) -f boards/rpi5/admission.mk port TARGET=qemu_virt_aarch64 \
	  SDK="$(CURDIR)/build/microkit-sdk-2.3.1" OUT="$(CURDIR)/build/port"
	sed -n '/^# CNode Details$$/,/^# Architecture Specific Details$$/{s/[[:space:]]*$$//;p;}' \
	  build/port/port-report.txt >build/port/port.caps
	cmp boards/rpi5/port.caps build/port/port.caps
	grep -F "'frame_mr_uart_000000000' @ 0x000009040000" build/port/port-report.txt
	mkdir -m700 build/control
	cp -r build/virtboot build/control/virtboot
	cp -r build/port build/control/port
	cp build/port/port.img build/control/port/agentos.img
	$(MAKE) -C build/control -f "$(CURDIR)/boards/rpi5/media.mk" port-boot
	mkdir -m700 admission
	cp build/control/virtboot/u-boot.bin admission/port-boot.bin
	cp build/pi.raw admission/port.raw
	mdel -i admission/port.raw@@1048576 ::agentos.img
	TZ=UTC SOURCE_DATE_EPOCH=1720396800 mcopy -i admission/port.raw@@1048576 build/port/port.img ::agentos.img
	sha256sum --strict -c boards/qemu-aarch64/admission.sha256
	cd build && sha256sum --strict -c ../boards/rpi5/rebuild.sha256
