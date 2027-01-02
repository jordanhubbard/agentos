# Exercise the real offline verifier on separate private copies.
SHELL := /bin/bash
.ONESHELL:
.SHELLFLAGS := -eu -o pipefail -c
.PHONY: test
test:
	@umask 077
	test -d "$${INSTALLER_SOURCES:?set INSTALLER_SOURCES to the checked GCC archive directory}"
	work=$$(mktemp -d)
	trap 'rm -rf -- "$$work"' EXIT
	root=$$(realpath ../../../..)
	original=$$(realpath "$$INSTALLER_SOURCES")
	name=libstdc++-15-dev_15.2.0-16ubuntu1_amd64.deb
	for fault in byte link extra; do
		export INSTALLER_SOURCES="$$work/$$fault" MGMT_RESULT="$$work/$$fault-result"
		cp -a --reflink=auto "$$original" "$$INSTALLER_SOURCES"
		file="$$INSTALLER_SOURCES/$$name"
		case $$fault in
			byte) printf 'X' | dd of="$$file" bs=1 count=1 conv=notrunc status=none; reason='hash mismatch';;
			link) mv "$$file" "$$work/replaced"; ln -s "$$original/$$name" "$$file"; reason="stage $$name";;
			extra) touch "$$INSTALLER_SOURCES/extra"; reason='unexpected source entries';;
		esac
		rc=0
		$(MAKE) -C "$$root" GUEST_OS=none verify-installer-gcc >"$$work/log" 2>&1 || rc=$$?
		if [[ $$rc != 2 ]] || ! grep -Fq "$$reason" "$$work/log" || test -e "$$MGMT_RESULT/matched.json" || test -e "$$MGMT_RESULT/unpacked.json"; then
			cat "$$work/log"
			exit 1
		fi
		echo "PASS $$fault rejected before extraction ($$reason)"
	done
