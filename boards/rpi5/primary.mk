# SPDX-License-Identifier: BSD-2-Clause
# Run from the repo root. The normal diagnostic builds never select this.
here := boards/rpi5
sdk := $(abspath $(SDK_ROOT))/microkit-sdk-2.3.1
board := $(sdk)/board/$(TARGET)/release
ifeq ($(TARGET),rpi5b_2gb)
uart := 0x107d001000
hz := 9216000
else ifeq ($(TARGET),qemu_virt_aarch64)
uart := 0x9000000
hz := 24000000
else
$(error unsupported TARGET)
endif
override export MICROKIT_SDK := $(sdk)
.PHONY: all
all:
	@set -eu; test -n "$(SDK_ROOT)"; test -n "$(OUT)"; mkdir -m700 "$(OUT)"; \
	sed 's/0x9040000/$(uart)/' $(here)/port.xml >"$(OUT)/link.xml"; \
	sed -e '/^<system>$$/r $(OUT)/link.xml' \
	  -e 's|<protection_domain name="controller" priority="100">|<protection_domain name="controller" priority="97" budget="1000" period="10000">\n        <map mr="front" vaddr="0x5002000" perms="rw"/>|' \
	  $(here)/admission.system >"$(OUT)/link.system"; \
	for role in manager first second service controller serial_pd serial_virt; do \
	  case $$role in serial_pd) src=primary;; controller|serial_virt) src=port;; *) src=admission;; esac; \
	  clang --target=aarch64-none-elf -ffreestanding -mstrict-align -O2 -Wall -Werror \
	    -Ikernel/agentos-root-task/include/contracts -I$(board)/include \
	    -Iplatform/include -Ilibvmm/dep/sddf/include -Ilibvmm/dep/sddf/include/sddf/util/custom_libc \
	    -Drole_$$role -DUART_HZ=$(hz) -c $(here)/$$src.c -o "$(OUT)/$$role.o"; \
	  ld.lld -L$(board)/lib "$(OUT)/$$role.o" -lmicrokit -Tmicrokit.ld -o "$(OUT)/$$role.elf"; \
	done
	$(sdk)/bin/microkit "$(OUT)/link.system" --search-path "$(OUT)" --board $(TARGET) --config release -o "$(OUT)/agentos.img" -r "$(OUT)/report.txt"
	sed -n '/^# CNode Details$$/,/^# Architecture Specific Details$$/{s/[[:space:]]*$$//;p;}' "$(OUT)/report.txt" >"$(OUT)/link.caps"
	cmp $(here)/port.caps "$(OUT)/link.caps"
	@test "$$(grep -c frame_mr_uart_ "$(OUT)/report.txt")" = 1
	grep -F "'frame_mr_uart_000000000' @ $$(printf '0x%012x' $(uart))" "$(OUT)/report.txt"
