# Standalone diagnostic. Keep the upstream SDK separate from the OS SDK.
here := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
platform := $(SDK)/board/$(TARGET)/debug
.PHONY: all
all:
	@mkdir -p "$(OUT)"
	@set -eu; for name in worker observer; do \
	  extra=; if test "$$name" = observer; then extra=-DOBSERVER; fi; \
	  clang --target=aarch64-none-elf -ffreestanding -mstrict-align -O2 -Wall -Werror \
	    -I$(platform)/include -I$(here)../../platform/include -DBOARD_ID='"$(TARGET)"' \
	    $$extra -c $(here)probe.c -o "$(OUT)/$$name.o"; \
	  ld.lld -L$(platform)/lib "$(OUT)/$$name.o" -lmicrokit -Tmicrokit.ld -o "$(OUT)/$$name.elf"; \
	done
	$(SDK)/bin/microkit $(here)probe.system --search-path "$(OUT)" --board $(TARGET) --config debug -o "$(OUT)/agentos.img" -r "$(OUT)/report.txt"
