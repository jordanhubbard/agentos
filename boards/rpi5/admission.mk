here := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
# Keep the tool's board lookup on the same SDK as the compiled PDs.
ifeq ($(strip $(SDK)),)
$(error Set SDK to the extracted ARM Microkit SDK)
endif
override export MICROKIT_SDK := $(abspath $(SDK))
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

.PHONY: port
port:
	@test "$(TARGET)" = qemu_virt_aarch64
	@set -eu; for role in serial_pd serial_virt controller; do \
	  clang --target=aarch64-none-elf -ffreestanding -mstrict-align -O2 -Wall -Werror \
	    -I$(here)../../kernel/agentos-root-task/include/contracts -I$(platform)/include \
	    -I$(here)../../platform/include -I$(here)../../libvmm/dep/sddf/include \
	    -I$(here)../../libvmm/dep/sddf/include/sddf/util/custom_libc \
	    -Drole_$$role -c $(here)port.c -o "$(OUT)/$$role.o"; \
	  ld.lld -L$(platform)/lib "$(OUT)/$$role.o" -lmicrokit -Tmicrokit.ld -o "$(OUT)/$$role.elf"; \
	done
	$(SDK)/bin/microkit "$(OUT)/port.system" --search-path "$(OUT)" --board $(TARGET) --config debug -o "$(OUT)/port.img" -r "$(OUT)/port-report.txt"
