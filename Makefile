# Run through ./dev (e.g. `./dev build`), which enters the nix dev shell.
ifndef RISTAR_DEV_SHELL
$(error run make through ./dev so the pinned toolchain is used)
endif

.DEFAULT_GOAL := build
BUILD := build
ROM := rom/ristar.md
CC := clang
JOBS ?= 4

REPRO_ROOT := $(CURDIR)
export NIX_CFLAGS_COMPILE := $(NIX_CFLAGS_COMPILE) -ffile-prefix-map=$(REPRO_ROOT)=.
export NIX_LDFLAGS := $(filter-out -rpath $(REPRO_ROOT)/outputs/out/lib,$(NIX_LDFLAGS))

.PHONY: build rom-check clean
rom-check:
	@sha1sum -c --quiet rom/SHA1SUMS 2>/dev/null >/dev/null || \
	  (cd rom && sha1sum -c --quiet SHA1SUMS) || \
	  (echo "rom/ristar.md is missing or is not the expected dump (see rom/SHA1SUMS)"; exit 1)

# First, because the translation rules of the other files name its binaries in
# their prerequisites, which make expands as it reads them.
include mk/translator.mk
include $(sort $(filter-out mk/translator.mk,$(wildcard mk/*.mk oracle/*.mk)))
