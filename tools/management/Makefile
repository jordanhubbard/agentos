# Dedicated management VM only. No physical device or host disk is attached.
SHELL := /bin/bash
.SHELLFLAGS := -eu -o pipefail -c
.ONESHELL:
KVERSION := 7.0.0-48-generic
LIB := /usr/lib/x86_64-linux-gnu
.PHONY: image
image:
	umask 077
	test -n "$$MGMT_OUT" && test -n "$$MGMT_DEPS"
	case "$$MGMT_STAGE" in installer|arm-installer|runtime|arm-runtime|pc-runtime|pc-usb-lab|pi-usb-lab|pc-usb-full|pi-usb-full|fence-lab) ;; *) exit 1 ;; esac
	mapfile -t keys < "$$MGMT_PUB"
	test "$${#keys[@]}" = 1
	grep -Eq '^ssh-ed25519 [A-Za-z0-9+/]{68}( .*)?$$' "$$MGMT_PUB"
	ssh-keygen -l -f "$$MGMT_PUB"
	mkdir -m 700 "$$MGMT_OUT"
	out=$$(realpath "$$MGMT_OUT")
	dep=$$(realpath "$$MGMT_DEPS")
	tree=$$out/rootfs
	mkdir -p "$$tree"/{bin,proc,sys,dev,run,tmp,etc,lib64,lib/x86_64-linux-gnu,root/.ssh}
	printf "%s\n" "$${keys[0]}" >"$$tree/root/.ssh/authorized_keys"
	install -m 600 "$$dep/boot/vmlinuz-$(KVERSION)" "$$out/linux"
	flags=()
	if [[ "$$MGMT_STAGE" = pc-usb-lab || "$$MGMT_STAGE" = pi-usb-lab || "$$MGMT_STAGE" = pc-usb-full || "$$MGMT_STAGE" = pi-usb-full ]]; then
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
	if [[ "$$MGMT_STAGE" != fence-lab ]]; then
	  $(CC) -static -Os -Wall -Wextra -Werror capture.c -o "$$tree/bin/aos-capture"
	fi
	if [[ "$$MGMT_STAGE" = arm-runtime ]]; then
	  $(CC) -static -Os -Wall -Wextra -Werror -I../../kernel/agentos-root-task/include/contracts node.c -o "$$tree/bin/aos-node"
	fi
	install /usr/bin/busybox "$$dep/usr/sbin/dropbear" "$$tree/bin/"
	install /lib64/ld-linux-x86-64.so.2 "$$tree/lib64/"
	install $(LIB)/{libc.so.6,libcrypt.so.1,libgmp.so.10,libz.so.1} "$$dep$(LIB)"/{libtomcrypt.so.1,libtommath.so.1} "$$tree/lib/x86_64-linux-gnu/"
	export LD_LIBRARY_PATH="$$dep$(LIB)"
	"$$dep/usr/bin/dropbearkey" -t ed25519 -f "$$tree/etc/hostkey" > "$$out/key.info"
	grep '^ssh-ed25519 ' "$$out/key.info" >"$$out/host.pub"
	unset LD_LIBRARY_PATH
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
	if [[ "$$MGMT_STAGE" != fence-lab ]]; then
	  cd "$$out"
	  sha256sum linux initrd host.pub rootfs/etc/stage rootfs/root/.ssh/authorized_keys >enrollment.tmp
	  mv enrollment.tmp enrollment
	fi

.PHONY: custody-observer
custody-observer:
	test -n "$$MGMT_OUT"
	$(CC) -Wall -Wextra -Werror -O2 observe.c -o "$$MGMT_OUT/observer"
