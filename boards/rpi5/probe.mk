# Standalone diagnostic. Keep the upstream SDK separate from the OS SDK.
here := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
# Keep the tool's board lookup on the same SDK as the compiled PDs.
ifeq ($(strip $(SDK)),)
$(error Set SDK to the extracted ARM Microkit SDK)
endif
override export MICROKIT_SDK := $(abspath $(SDK))
platform := $(SDK)/board/$(TARGET)/debug
.PHONY: all cost pressure
all: private source := probe.c
all: private image := agentos.img
cost: private source := cost.c
cost: private image := cost.img
pressure: private source := probe.c
pressure: private image := pressure.elf
all cost pressure:
	@test "$(image)" = agentos.img || test "$(TARGET)" = qemu_virt_aarch64
	@mkdir -p "$(OUT)"
	@set -eu; for name in $(if $(filter pressure,$@),pressure,worker observer reader writer spinner successor collector); do \
	  extra="$(if $(filter pressure,$@),-Drole_collector -DAUDIT_PRESSURE,-Drole_$$name)"; \
	  clang --target=aarch64-none-elf -ffreestanding -mstrict-align -O2 -Wall -Werror \
	    -I$(here)../../kernel/agentos-root-task/include/contracts -I$(platform)/include -I$(here)../../platform/include -DBOARD_ID='"$(TARGET)"' \
	    $$extra -c $(here)$(source) -o "$(OUT)/$$name.o"; \
	  ld.lld -L$(platform)/lib "$(OUT)/$$name.o" -lmicrokit -Tmicrokit.ld -o "$(OUT)/$$name.elf"; \
	done
	@test "$(image)" = pressure.elf || $(SDK)/bin/microkit $(here)probe.system --search-path "$(OUT)" --board $(TARGET) --config debug -o "$(OUT)/$(image)" -r "$(OUT)/report.txt"
