# Standalone diagnostic. Keep the upstream SDK separate from the OS SDK.
here := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
platform := $(SDK)/board/$(TARGET)/debug
.PHONY: all cost
all: private source := probe.c
all: private image := agentos.img
cost: private source := cost.c
cost: private image := cost.img
all cost:
	@test "$(image)" != cost.img || test "$(TARGET)" = qemu_virt_aarch64
	@mkdir -p "$(OUT)"
	@set -eu; for name in worker observer reader writer spinner successor collector; do \
	  extra=-Drole_$$name; \
	  clang --target=aarch64-none-elf -ffreestanding -mstrict-align -O2 -Wall -Werror \
	    -I$(here)../../kernel/agentos-root-task/include/contracts -I$(platform)/include -I$(here)../../platform/include -DBOARD_ID='"$(TARGET)"' \
	    $$extra -c $(here)$(source) -o "$(OUT)/$$name.o"; \
	  ld.lld -L$(platform)/lib "$(OUT)/$$name.o" -lmicrokit -Tmicrokit.ld -o "$(OUT)/$$name.elf"; \
	done
	$(SDK)/bin/microkit $(here)probe.system --search-path "$(OUT)" --board $(TARGET) --config debug -o "$(OUT)/$(image)" -r "$(OUT)/report.txt"
