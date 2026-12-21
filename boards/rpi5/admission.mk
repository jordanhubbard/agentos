here := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
platform := $(SDK)/board/$(TARGET)/debug
.PHONY: all exposed crash raw service-crash
all exposed crash raw service-crash:
	@test "$@" = all || test "$(TARGET)" = qemu_virt_aarch64
	@mkdir -p "$(OUT)"
	@set -eu; for role in manager controller service first second; do \
	  clang --target=aarch64-none-elf -ffreestanding -mstrict-align -O2 -Wall -Werror \
	    -I$(here)../../kernel/agentos-root-task/include/contracts -I$(platform)/include \
	    -Drole_$$role $(if $(filter exposed,$@),-DEXPOSE_SECOND) \
	    $(if $(filter crash,$@),-DINJECT_CRASH) $(if $(filter raw,$@),-DINJECT_RAW) $(if $(filter service-crash,$@),-DINJECT_SERVICE) \
	    -c $(here)admission.c -o "$(OUT)/$$role.o"; \
	  ld.lld -L$(platform)/lib "$(OUT)/$$role.o" -lmicrokit -Tmicrokit.ld -o "$(OUT)/$$role.elf"; \
	done
	$(SDK)/bin/microkit $(here)admission.system --search-path "$(OUT)" --board $(TARGET) --config debug -o "$(OUT)/agentos.img" -r "$(OUT)/report.txt"
