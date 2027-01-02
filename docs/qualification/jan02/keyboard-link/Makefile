# Run in this evidence directory on the trusted Ubuntu builder.
SHELL := /bin/bash
.ONESHELL:
.SHELLFLAGS := -eu -o pipefail -c
export LC_ALL := C
.PHONY: check inventory

check:
	@umask 077
	test -n "$${LAB:?set LAB to the private build root}"
	pins=$$PWD
	scratch=$$(mktemp -d)
	trap 'rm -rf -- "$$scratch"' EXIT
	cd "$$LAB"
	sha256sum --strict -c "$$pins/outputs.sha256"
	for profile in diag pair; do
		maps=maps
		if [[ $$profile = pair ]]; then maps=mapp; fi
		for obj in init bin/agentos-install bin/agentos-write; do
			name=$${obj##*/}
			echo "$$profile $$obj" >>"$$scratch/needed"
			readelf -dW "$$profile/tree/$$obj" | sed -n "/NEEDED/p" >>"$$scratch/needed"
			cpio -i --quiet --to-stdout "$$obj" <"$$profile/initrd" | cmp - "$$profile/tree/$$obj"
			grep -E '^(LOAD |/.*\.a\()' "$$maps/$$name.map" |
				sed -E 's@^LOAD /var/tmp/cc[[:alnum:]]{6}\.o$$@LOAD compiler-temp.o@' >"$$scratch/$$name"
			gzip -dc "$$pins/$$name.inputs.gz" | cmp - "$$scratch/$$name" || { echo "link inputs differ for $$profile/$$name"; exit 1; }
		done
	done
	cd "$$pins"
	cmp needed "$$scratch/needed"
	$(MAKE) --no-print-directory inventory >"$$scratch/observed"
	diff -u packages.tsv "$$scratch/observed" || { echo "package inventory mismatch"; exit 1; }
	echo 'PASS keyboard disk, initrd, embedded binaries, linker inputs and package inventory'

inventory:
	@for obj in init agentos-install agentos-write; do
		gzip -dc "$$obj.inputs.gz"
	done | sed -n 's,^LOAD \(/usr/.*\|/lib64/.*\)$$,\1,p' |
	while read -r path; do realpath -e "$$path"; done | sort -u |
	while read -r file; do
		owner=$$(dpkg-query -S "$$file")
		pkg=$${owner%: *}
		version=$$(dpkg-query -W -f='$${Version}\t$${source:Package}\t$${source:Version}' "$$pkg")
		notice="/usr/share/doc/$${pkg%%:*}/copyright"
		sha=$$(sha256sum "$$file")
		text=$$(sha256sum "$$notice")
		printf '%s\t%s\t%s\t%s\t%s\n' "$$file" "$${sha:0:64}" "$$pkg" "$$version" "$${text:0:64}"
	done

# Copy only the pinned local notice files for private review.
.PHONY: notices
notices: check
	@umask 077
	pins=$$PWD
	test -n "$${PREP:?set PREP to the private receiver source}"
	(cd "$$PREP" && sha256sum --strict -c "$$pins/frontend.sha256")
	mkdir -m700 "$$LAB/notices.partial"
	stage=$$LAB/notices.partial
	cp "$$PREP/vendor/LICENSE" "$$stage/daemonarchy.LICENSE"
	cut -f3,7 packages.tsv | sort -u |
	while read -r pkg digest; do
		cp "/usr/share/doc/$${pkg%%:*}/copyright" "$$stage/$$pkg.copyright"
		(cd "$$stage" && echo "$$digest  $$pkg.copyright" | sha256sum --strict -c -)
	done
	(cd "$$stage" && head -1 "$$pins/frontend.sha256" | sed 's@vendor/LICENSE@daemonarchy.LICENSE@' | sha256sum --strict -c -)
	mv -T --no-clobber "$$stage" "$$LAB/notices"
	test ! -e "$$stage"

.PHONY: test
test: check
	@umask 077
	work=$$(mktemp -d)
	trap 'rm -rf -- "$$work"' EXIT
	mkdir "$$work"/{pins,lab,source}
	cp Makefile needed *.sha256 *.inputs.gz packages.tsv "$$work/pins/"
	cp -a --reflink=auto "$$LAB"/{maps,mapp} "$$work/lab/"
	while read -r hash path; do
		(cd "$$LAB" && cp --parents --reflink=auto "$$path" "$$work/lab/")
	done <outputs.sha256
	while read -r hash path; do
		(cd "$$PREP" && cp --parents "$$path" "$$work/source/")
	done <frontend.sha256
	cd "$$work"
	run() {
		$(MAKE) --no-print-directory -C pins LAB="$$work/lab" PREP="$$work/source" notices >result 2>&1
	}
	refuse() {
		if run || ! grep -Fq "$$1" result || test -e lab/notices || test -e lab/notices.partial; then
			cat result
			exit 1
		fi
		echo "PASS rejected $$2"
	}
	cp lab/mapp/agentos-install.map original
	sed -i '/^\/.*libstdc++\.a(del_ops.o)$$/d' lab/mapp/agentos-install.map
	refuse 'link inputs differ for pair/agentos-install' 'missing C++ member'
	mv original lab/mapp/agentos-install.map
	cp lab/diag/tree/init original
	printf x >>lab/diag/tree/init
	refuse 'diag/tree/init: FAILED' 'changed init'
	mv original lab/diag/tree/init
	cp pins/packages.tsv original
	sed -i '1s/\t./\tX/' pins/packages.tsv
	refuse 'package inventory mismatch' 'changed dependency digest'
	mv original pins/packages.tsv
	cp source/vendor/LICENSE original
	printf x >>source/vendor/LICENSE
	refuse 'vendor/LICENSE: FAILED' 'changed frontend notice'
	mv original source/vendor/LICENSE
	run || { cat result; exit 1; }
	(cd lab/notices && sha256sum --strict -c ../../pins/notices.sha256)
	if run || ! test -d lab/notices.partial; then cat result; exit 1; fi
	(cd lab/notices && sha256sum --quiet --strict -c ../../pins/notices.sha256)
	echo 'PASS existing notice directory preserved'
