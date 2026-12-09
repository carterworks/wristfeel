Z80DIFF_DIR := $(BUILD)/z80difftest
Z80DIFF_GEN := $(Z80DIFF_DIR)/gen
Z80DIFF_SELFTEST := $(Z80DIFF_DIR)/selftest
Z80DIFF_GROUPS := main cb ed dd fd ddcb fdcb driver

Z80DIFF_CFLAGS := -O1 -w -std=gnu11 -Isrc/platform -Ioracle/z80 \
  -Ioracle/z80difftest -I$(Z80DIFF_GEN)
Z80DIFF_MAIN_CFLAGS := -O1 -std=gnu11 -Wall -Wextra -Werror \
  -Isrc/platform -Ioracle/z80 -Ioracle/z80difftest

# The oracle core and src/platform/z80_rt.c both define z80_run and z80_reset
# with different signatures; only the native runtime is renamed so both can
# live in one test binary.
Z80DIFF_NATIVE_DEFS := -Dz80_run=z80_native_run -Dz80_reset=z80_native_reset

Z80DIFF_GEN_C := $(foreach group,$(Z80DIFF_GROUPS), \
  $(Z80DIFF_GEN)/gen_$(group).c) $(Z80DIFF_GEN)/tables.c

$(Z80DIFF_DIR)/.gen.stamp: oracle/z80difftest/gen.py \
    oracle/z80difftest/z80difftest.h $(Z80_TOOLS) $(Z80_DB) $(ROM)
	@mkdir -p $(Z80DIFF_GEN)
	python3 oracle/z80difftest/gen.py $(Z80DIFF_GEN)
	@touch $@

$(Z80DIFF_GEN_C): $(Z80DIFF_DIR)/.gen.stamp
	@test -e $@ || python3 oracle/z80difftest/gen.py $(Z80DIFF_GEN)

$(Z80DIFF_DIR)/main.o: oracle/z80difftest/main.c \
    oracle/z80difftest/z80difftest.h src/platform/z80.h
	@mkdir -p $(dir $@)
	$(CC) $(Z80DIFF_MAIN_CFLAGS) $(Z80DIFF_NATIVE_DEFS) -c $< -o $@

$(Z80DIFF_DIR)/z80_rt.o: src/platform/z80_rt.c src/platform/z80.h
	@mkdir -p $(dir $@)
	$(CC) $(Z80DIFF_CFLAGS) $(Z80DIFF_NATIVE_DEFS) -c $< -o $@

$(Z80DIFF_DIR)/gen_%.o: $(Z80DIFF_GEN)/gen_%.c
	@mkdir -p $(dir $@)
	$(CC) $(Z80DIFF_CFLAGS) -c $< -o $@

$(Z80DIFF_DIR)/tables.o: $(Z80DIFF_GEN)/tables.c
	@mkdir -p $(dir $@)
	$(CC) $(Z80DIFF_CFLAGS) -c $< -o $@

Z80DIFF_OBJS := $(Z80DIFF_DIR)/main.o \
  $(foreach group,$(Z80DIFF_GROUPS),$(Z80DIFF_DIR)/gen_$(group).o) \
  $(Z80DIFF_DIR)/tables.o $(Z80DIFF_DIR)/z80_rt.o

$(Z80DIFF_DIR)/z80difftest: $(Z80DIFF_OBJS) $(Z80_ORACLE_LIB)
	$(CC) $(Z80DIFF_OBJS) $(Z80_ORACLE_LIB) -o $@

$(Z80DIFF_SELFTEST)/.stamp: oracle/z80difftest/selftest.py $(Z80_TOOLS)
	@mkdir -p $(Z80DIFF_SELFTEST)
	python3 oracle/z80difftest/selftest.py $(Z80DIFF_SELFTEST)
	@touch $@

$(Z80DIFF_SELFTEST)/selftest_cases.c: $(Z80DIFF_SELFTEST)/.stamp
	@test -e $@ || python3 oracle/z80difftest/selftest.py $(Z80DIFF_SELFTEST)

$(Z80DIFF_SELFTEST)/selftest_tables.c: $(Z80DIFF_SELFTEST)/.stamp
	@test -e $@ || python3 oracle/z80difftest/selftest.py $(Z80DIFF_SELFTEST)

$(Z80DIFF_SELFTEST)/selftest_cases.o: $(Z80DIFF_SELFTEST)/selftest_cases.c \
    oracle/z80difftest/z80difftest.h
	$(CC) $(Z80DIFF_CFLAGS) -c $< -o $@

$(Z80DIFF_SELFTEST)/selftest_tables.o: $(Z80DIFF_SELFTEST)/selftest_tables.c \
    oracle/z80difftest/z80difftest.h
	$(CC) $(Z80DIFF_CFLAGS) -c $< -o $@

$(Z80DIFF_DIR)/selftest.bin: $(Z80DIFF_DIR)/main.o $(Z80DIFF_DIR)/z80_rt.o \
    $(Z80DIFF_SELFTEST)/selftest_cases.o \
    $(Z80DIFF_SELFTEST)/selftest_tables.o $(Z80_ORACLE_LIB)
	$(CC) $^ -o $@

.PHONY: z80-difftest check-z80-difftest-selftest

z80-difftest: $(Z80DIFF_DIR)/z80difftest
	@-$(Z80DIFF_DIR)/z80difftest $(if $(SEED),--seed $(SEED)) \
	  $(if $(STATES),--states $(STATES)) $(if $(GROUP),--group $(GROUP))

check-z80-difftest-selftest: $(Z80DIFF_DIR)/selftest.bin
	@set -u; log=$(Z80DIFF_DIR)/selftest.log; \
	if $(Z80DIFF_DIR)/selftest.bin --states 64 --selftest \
	    --failures $(Z80DIFF_DIR)/selftest_failures.txt > $$log 2>&1; then \
	  status=0; else status=$$?; fi; \
	cat $$log; \
	if [ $$status -ne 1 ]; then \
	  echo "FAIL: check-z80-difftest-selftest exit status $$status, want 1"; \
	  exit 1; fi; \
	last=$$(tail -n 1 $$log); \
	if ! printf '%s\n' "$$last" | grep -Eq \
	    '^FAIL: z80-difftest encodings=3 cases=192 failed=[1-9][0-9]* '; then \
	  echo "FAIL: check-z80-difftest-selftest last line was '$$last'"; \
	  exit 1; fi; \
	for entry in \
	  "selftest_wrong_carry documented_flag" \
	  "selftest_one_tstate_off tstates" \
	  "selftest_missing_memory_write memory"; do \
	  set -- $$entry; name=$$1; kind=$$2; \
	  if ! grep -Eq "^FAIL encoding $$name .*kinds=.*$$kind" $$log; then \
	    echo "FAIL: check-z80-difftest-selftest planted error $$name was not reported as $$kind"; \
	    exit 1; fi; \
	done; \
	echo "PASS: check-z80-difftest-selftest"
