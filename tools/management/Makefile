# Dedicated management VM only. No physical device or host disk is attached.
SHELL := /bin/bash
.SHELLFLAGS := -eu -o pipefail -c
.ONESHELL:
KVERSION := 7.0.0-48-generic
LIB := /usr/lib/x86_64-linux-gnu
stage_drivers = (cd ../.. && cargo run --locked --offline -p xtask --bin agentos-menu-drivers -- "$${MGMT_DRIVER_ROOT-/lib}" "$(1)" "$(KVERSION)" "$(2)")

.PHONY: installer-drivers
installer-drivers:
	umask 077
	$(call stage_drivers,$${DRIVER_OUT:?set DRIVER_OUT},export)
	install -m600 LICENCE.r8169 "$$DRIVER_OUT/firmware/"

.PHONY: test-installer-drivers
test-installer-drivers:
	umask 077
	work=$$(mktemp -d)
	trap 'rm -rf -- "$$work"' EXIT
	work=$$(realpath "$$work")
	$(call stage_drivers,$$work/lib,export)
	$(call stage_drivers,$$work/reference,usb-menu)
	export MGMT_DRIVER_ROOT="$$work/lib"
	$(call stage_drivers,$$work/check,usb-admission)
	diff -r "$$work/reference" "$$work/check"
	reject() {
	  local rc=0
	  /usr/bin/timeout 5 "$$tool" "$$MGMT_DRIVER_ROOT" "$$work/bad" "$(KVERSION)" usb-menu || rc=$$?
	  test "$$rc" = 1 && test ! -e "$$work/bad" || exit 1
	  echo "refused $$1"
	}
	tool=$$(realpath ../../_build/cargo/debug/agentos-menu-drivers)
	fw="$$work/lib/firmware/rtl_nic/rtl8105e-1.fw.zst"
	cp "$$fw" "$$work/saved"
	echo wrong | zstd -q >"$$fw"
	reject firmware
	mv "$$work/saved" "$$fw"
	hid="$$work/lib/modules/$(KVERSION)/kernel/drivers/hid/hid.ko.zst"
	mv "$$hid" "$$work/hid"
	reject missing
	ln -s "$$work/hid" "$$hid"
	reject symlink
	rm "$$hid"
	mkfifo "$$hid"
	reject fifo
	rm "$$hid"
	echo damaged >"$$hid"
	reject module
	mv "$$work/hid" "$$hid"
	rm -r "$$work/lib/firmware" "$$work/lib/modules/$(KVERSION)/kernel/drivers/"{net,usb}
	$(call stage_drivers,$$work/local,usb-local)
	test ! -e "$$work/local/firmware"
	test "$$(ls -1 "$$work/local/modules" | wc -l)" = 3
	for name in hid hid-generic usbhid; do cmp "$$work/"{reference,local}"/modules/$$name.ko"; done

.PHONY: image
image:
	umask 077
	test -n "$$MGMT_OUT" && test -n "$$MGMT_DEPS"
	# Reuse the local image's no-SSH policy for QEMU admission payloads.
	admission=0
	pressure=0
	pi_control=0
	case "$$MGMT_STAGE" in
	  usb-pi-control) pi_control=1; MGMT_STAGE=usb-menu ;;
	  usb-pi-control-local) pi_control=1; MGMT_STAGE=usb-local ;;
	  usb-primary-local) admission=2; MGMT_STAGE=usb-local ;;
	  usb-pressure-local) admission=2; pressure=1; MGMT_STAGE=usb-local ;;
	  usb-admission-local) admission=1; MGMT_STAGE=usb-local ;;
	  usb-admission) admission=1 ;;
	esac
	case "$$MGMT_STAGE" in installer|arm-installer|runtime|arm-runtime|pc-runtime|pc-usb-lab|pi-usb-lab|pc-usb-full|pi-usb-full|usb-menu|usb-local|usb-admission|fence-lab) ;; *) exit 1 ;; esac
	if [[ "$$MGMT_STAGE" != usb-local ]]; then
	  mapfile -t keys < "$$MGMT_PUB"
	  test "$${#keys[@]}" = 1
	  grep -Eq '^ssh-ed25519 [A-Za-z0-9+/]{68}( .*)?$$' "$$MGMT_PUB"
	  ssh-keygen -l -f "$$MGMT_PUB"
	fi
	if [[ "$$MGMT_STAGE" = usb-local ]]; then test -z "$${MGMT_PUB:-}"; fi
	mkdir -m 700 "$$MGMT_OUT"
	out=$$(realpath "$$MGMT_OUT")
	dep=$$(realpath "$$MGMT_DEPS")
	tree=$$out/rootfs
	mkdir -p "$$tree"/{bin,proc,sys,dev,run,tmp,etc,lib64,lib/x86_64-linux-gnu,root}
	if [[ "$$MGMT_STAGE" != usb-local ]]; then
	  mkdir -p "$$tree/root/.ssh"
	  printf "%s\n" "$${keys[0]}" >"$$tree/root/.ssh/authorized_keys"
	fi
	install -m 600 "$$dep/boot/vmlinuz-$(KVERSION)" "$$out/linux"
	flags=()
	if [[ "$$MGMT_STAGE" = pc-usb-lab || "$$MGMT_STAGE" = pi-usb-lab || "$$MGMT_STAGE" = pc-usb-full || "$$MGMT_STAGE" = pi-usb-full || "$$MGMT_STAGE" = usb-local || "$$MGMT_STAGE" = usb-menu || "$$MGMT_STAGE" = usb-admission ]]; then
	  # Keep the optional driver inside the enrollment and load only on admin request.
	  test -f "$$USB_MODULE" && test ! -L "$$USB_MODULE"
	  install -m600 "$$USB_MODULE" "$$out/usb.ko.zst"
	  (cd "$$out" && echo 'e7d9a142b84e15aca303510355f852c5a60ba63f16d37048439e140ae11b7393  usb.ko.zst' | sha256sum -c -)
	  zstd -dc "$$out/usb.ko.zst" >"$$tree/etc/usb.ko"
	  $(CC) -O2 -Wall -Wextra -Werror ../media-writer/writer.c -o "$$tree/bin/agentos-write" -lcrypto -lzstd
	  install $(LIB)/{libcrypto.so.3,libzstd.so.1} "$$tree/lib/x86_64-linux-gnu/"
	fi
	if [[ "$$MGMT_STAGE" = pc-runtime ]]; then
	  flags+=(-DAOS_PC_ADMIT -I../../kernel/agentos-root-task/include/contracts)
	  $(CC) -static -Os -Wall -Wextra -Werror -I../../kernel/agentos-root-task/include/contracts pc.c -o "$$tree/bin/aos-pc"
	fi
	if [[ "$$MGMT_STAGE" = fence-lab ]]; then
	  flags+=(-DAOS_FENCE_LAB)
	  $(CC) -static -Os -Wall -Wextra -Werror $(if $(filter live,$(AOS_RESOURCE_FENCE)),-DAOS_LIVE_VALIDATION) owner.c -o "$$tree/bin/aos-owner"
	  if [[ -f "$$MGMT_CREDS/data.key" ]]; then
	    if [[ "$${AOS_RESOURCE_FENCE:-}" = guest ]] && [[ -n "$$MGMT_CREDS" ]]; then touch "$$tree/etc/guest-io"; fi
	    if [[ "$${AOS_RESOURCE_FENCE:-}" = live ]]; then touch "$$tree/etc/guest-io" "$$tree/etc/live-io"; fi
	    $(CC) -Os -Wall -Wextra -Werror custody.c -o "$$tree/bin/aos-custody" -lssl -lcrypto
	    install $(LIB)/{libssl.so.3,libcrypto.so.3,libzstd.so.1} "$$tree/lib/x86_64-linux-gnu/"
	    install -m 600 "$$MGMT_CREDS"/{data.key,data.crt,*.data.crt,other.key,other.crt} "$$tree/etc/"
	  fi
	  install "$$(command -v etcdctl)" "$$tree/bin/"
	  for file in member.crt client.crt client.key; do install -m 600 "$$MGMT_CREDS/$$file" "$$tree/etc/"; done
	fi
	$(CC) -static -Os -Wall -Wextra -Werror "$${flags[@]}" init.c -o "$$tree/init"
	if [[ "$$MGMT_STAGE" = usb-local || "$$MGMT_STAGE" = usb-menu || "$$MGMT_STAGE" = usb-admission ]]; then
	  echo "f913bd9c704ac8a5fc7f06603d8edc5f93714e9ebadade2a846c4cb0beb410a3  $$out/linux" | sha256sum -c -
	  if (( admission )); then flags+=(-DAOS_USB_ADMISSION); fi
	  if (( admission == 2 )); then flags+=(-DAOS_PRIMARY_UART); fi
	  if (( pi_control )); then flags+=(-DAOS_PI_CONTROL); fi
	  if [[ "$$MGMT_STAGE" = usb-local ]]; then flags+=(-DAOS_USB_LOCAL); fi
	  $(CC) -static -Os -Wall -Wextra -Werror "$${flags[@]}" installer.c -o "$$tree/init"
	  if [[ "$$MGMT_STAGE" != usb-local ]]; then
	    $(CC) -static -Os -Wall -Wextra -Werror debug.c -o "$$tree/bin/agentos-debug"
	    if (( pi_control )); then
	      $(CC) -static -Os -Wall -Wextra -Werror -DAOS_USB_PROGRESS -I../../kernel/agentos-root-task/include/contracts node.c -o "$$tree/bin/aos-usb-progress"
	    fi
	    $(CC) -static -Os -Wall -Wextra -Werror -DAOS_USB_CONSOLE capture.c -o "$$tree/bin/aos-capture"
	  fi
	  ln "$$tree/init" "$$tree/bin/agentos-install"
	  $(call stage_drivers,$$out/drivers,$$MGMT_STAGE)
	  install -m600 "$$out/drivers/modules/"*.ko "$$tree/etc/"
	  # Retain the compressed input receipt alongside the image.
	  if [[ "$$MGMT_STAGE" = usb-local ]]; then
	    grep '  hid/' menu-modules.sha256 >"$$out/modules.sha256"
	  else
	    cp menu-modules.sha256 "$$out/modules.sha256"
	  fi
	  if [[ "$$MGMT_STAGE" != usb-local ]]; then
	    mkdir -p "$$tree/lib/firmware/rtl_nic"
	    install -m644 LICENCE.r8169 "$$tree/lib/firmware/"
	    install -m600 "$$out/drivers/firmware/rtl_nic/"*.fw "$$tree/lib/firmware/rtl_nic/"
	  fi
	  if (( admission )); then
	    for board in pc99 arm-virt; do
	      file="$$USB_ADMISSION_INPUT/$$board.raw"
	      test -f "$$file" && test ! -L "$$file"
	      # The two fixed admission images have no interchangeable physical board profile.
	      pin=37d7313c184fbb7ac673c4223cc3b1c00ab8ac74bf63f19f3e854b1144ba0a27
	      if [[ "$$board" = pc99 && "$$pressure" = 1 ]]; then pin=$$(cut -c1-64 ../../boards/installer/pc-pressure.sha256); fi
	      if [[ "$$board" = arm-virt ]]; then pin=$$(grep "  admission/port.raw$$" ../../boards/qemu-aarch64/admission.sha256 | cut -c1-64); fi
	      if [[ "$$board" = arm-virt && "$$admission" = 2 ]]; then pin=$$(grep "  qemu_virt_aarch64[.]raw$$" ../../boards/rpi5/primary.sha256 | cut -c1-64); fi
	      test "$$(sha256sum "$$file" | cut -c1-64)" = "$$pin" || { echo "Invalid $$board admission disk" >&2; exit 1; }
	      printf "%s %s\n" "$$pin" "$$(stat -c%s "$$file")" >"$$tree/etc/$$board.info"
	      zstd -q -3 --single-thread --check "$$file" -o "$$tree/etc/$$board.zst"
	    done
	  else
	    (cd ../.. && AOS_PI_CONTROL="$$pi_control" USB_STAGE="$$out" cargo xtask qualify installer-inputs)
	  fi
	fi
	if [[ "$$MGMT_STAGE" != fence-lab && "$$MGMT_STAGE" != usb-local && "$$MGMT_STAGE" != usb-menu && "$$MGMT_STAGE" != usb-admission ]]; then
	  $(CC) -static -Os -Wall -Wextra -Werror capture.c -o "$$tree/bin/aos-capture"
	fi
	if [[ "$$MGMT_STAGE" = arm-runtime ]]; then
	  $(CC) -static -Os -Wall -Wextra -Werror -I../../kernel/agentos-root-task/include/contracts node.c -o "$$tree/bin/aos-node"
	fi
	install /usr/bin/busybox "$$tree/bin/"
	install /lib64/ld-linux-x86-64.so.2 "$$tree/lib64/"
	install $(LIB)/{libc.so.6,libz.so.1} "$$tree/lib/x86_64-linux-gnu/"
	if [[ "$$MGMT_STAGE" != usb-local ]]; then
	  install "$$dep/usr/sbin/dropbear" "$$tree/bin/"
	  install $(LIB)/{libcrypt.so.1,libgmp.so.10} "$$dep$(LIB)"/{libtomcrypt.so.1,libtommath.so.1} "$$tree/lib/x86_64-linux-gnu/"
	  export LD_LIBRARY_PATH="$$dep$(LIB)"
	  "$$dep/usr/bin/dropbearkey" -t ed25519 -f "$$tree/etc/hostkey" > "$$out/key.info"
	  grep '^ssh-ed25519 ' "$$out/key.info" >"$$out/host.pub"
	  unset LD_LIBRARY_PATH
	fi
	cd "$$tree"
	printf '%s\n' 'root:x:0:0:root:/root:/bin/sh' >etc/passwd
	printf '%s\n' 'root:x:0:' >etc/group
	touch run/utmp
	mkdir -p var/log
	ln -s /run var/run
	touch var/log/wtmp
	printf '%s\n' /bin/sh >etc/shells
	printf '%s\n' "$$MGMT_STAGE" >etc/stage
	find . -print0 | cpio --null -o --format=newc --owner=0:0 >"$$out/initrd"
	# This one-use record stays outside the guest. Fence-lab has its own launcher.
	if [[ "$$MGMT_STAGE" != fence-lab && "$$MGMT_STAGE" != usb-local && "$$MGMT_STAGE" != usb-menu && "$$MGMT_STAGE" != usb-admission ]]; then
	  cd "$$out"
	  sha256sum linux initrd host.pub rootfs/etc/stage rootfs/root/.ssh/authorized_keys >enrollment.tmp
	  mv enrollment.tmp enrollment
	fi

.PHONY: custody-observer
custody-observer:
	test -n "$$MGMT_OUT"
	$(CC) -Wall -Wextra -Werror -O2 observe.c -o "$$MGMT_OUT/observer"
