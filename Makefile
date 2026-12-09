# Run through ./dev (e.g. `./dev build`), which enters the nix dev shell.
ifndef RISTAR_DEV_SHELL
$(error run make through ./dev so the pinned toolchain is used)
endif

.DEFAULT_GOAL := build
BUILD := build
ROM := rom/ristar.md
CC := clang
JOBS ?= 4

.PHONY: build rom-check clean
rom-check:
	@sha1sum -c --quiet rom/SHA1SUMS 2>/dev/null >/dev/null || \
	  (cd rom && sha1sum -c --quiet SHA1SUMS) || \
	  (echo "rom/ristar.md is missing or is not the expected dump (see rom/SHA1SUMS)"; exit 1)

clean:
	rm -rf $(BUILD)

include $(sort $(wildcard mk/*.mk oracle/*.mk))
