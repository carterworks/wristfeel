DIFFTEST_DIR := $(BUILD)/oracle/difftest
DIFFTEST_CASE_FLAGS = -O1 -w -DM68K_BUS_EXTERN -Isrc/platform -Ioracle/difftest

# Musashi's m68k.h has the same name as the game's, so the harness must be told its absolute path.
DIFFTEST_HARNESS_FLAGS = -O1 -w -DM68K_BUS_EXTERN -Isrc/platform -Ioracle/difftest \
  -DMUSASHI_HEADER='"$(MUSASHI_SRC)/m68k.h"' -DMUSASHI_CNF='"m68kconf.h"' \
  -Ioracle/m68k $(MUSASHI_INC)

# Musashi only tells instruction fetches apart from data reads when
# M68K_SEPARATE_READS is on: fetches then arrive on m68k_read_immediate_16/32
# (opcode, extension words, displacements, absolute addresses, reset vectors)
# and PC-relative data reads on m68k_read_pcrelative_8/16/32, while all other
# reads use m68k_read_memory_*. The shared core keeps its configuration, so the
# difftest links its own copy of the two core objects that are built with it.
# PMMU emulation is compiled out because the upstream separate-reads path
# references an undeclared variable inside its PMMU block; a 68000 has no PMMU,
# so the 68000 oracle behaves the same either way.
DIFFTEST_MUSASHI_DIR := $(DIFFTEST_DIR)/musashi
DIFFTEST_MUSASHI_FLAGS = $(MUSASHI_CFLAGS) -DM68K_SEPARATE_READS=1 -DM68K_EMULATE_PMMU=0
DIFFTEST_MUSASHI_OBJS = $(DIFFTEST_MUSASHI_DIR)/m68kcpu.o $(DIFFTEST_MUSASHI_DIR)/m68kops.o \
  $(DIFFTEST_MUSASHI_DIR)/timing.o $(MUSASHI_OBJDIR)/m68kdasm.o $(MUSASHI_OBJDIR)/softfloat.o

# MUSASHI_OBJS comes from oracle/m68k.mk, which is read after this file.
.SECONDEXPANSION:

DIFFTEST_HARNESS_SRCS := oracle/difftest/difftest.c oracle/difftest/difftest.h \
    oracle/difftest/selftest_cases.c oracle/m68k/timing.h src/platform/m68k.h src/platform/bus.h

$(DIFFTEST_DIR)/difftest.o: $(DIFFTEST_HARNESS_SRCS)
	@mkdir -p $(dir $@)
	$(CC) $(DIFFTEST_HARNESS_FLAGS) -c $< -o $@

$(DIFFTEST_MUSASHI_DIR)/m68kcpu.o: $(MUSASHI_SRC)/m68kcpu.c $(MUSASHI_SRC)/m68kfpu.c \
    $(MUSASHI_SRC)/m68kmmu.h $$(MUSASHI_OPS_STAMP) oracle/m68k/m68kconf.h
	@mkdir -p $(dir $@)
	$(CC) -c $(DIFFTEST_MUSASHI_FLAGS) $(MUSASHI_INC) $< -o $@

$(DIFFTEST_MUSASHI_DIR)/m68kops.o: $$(MUSASHI_OBJDIR)/m68kops.c $$(MUSASHI_OPS_STAMP) oracle/m68k/m68kconf.h
	@mkdir -p $(dir $@)
	$(CC) -c $(DIFFTEST_MUSASHI_FLAGS) $(MUSASHI_INC) $< -o $@

# The cost layer reads operands through the core's inline accessors, so it is
# built with the same configuration as the core it wraps.
$(DIFFTEST_MUSASHI_DIR)/timing.o: oracle/m68k/timing.c oracle/m68k/timing.h $$(MUSASHI_OPS_STAMP) oracle/m68k/m68kconf.h
	@mkdir -p $(dir $@)
	$(CC) -c $(DIFFTEST_MUSASHI_FLAGS) $(MUSASHI_INC) $< -o $@

$(DIFFTEST_DIR)/selftest_cases.c: oracle/difftest/selftest_cases.c oracle/difftest/difftest.h
	@mkdir -p $(dir $@)
	cp $< $@

# The generator imports every module under tools/m68k, so any of them can change
# the emitted cases. The wildcards are deferred so a family file added after this
# file was read still triggers regeneration on the next run.
# Without this make deletes the generated cases file as an intermediate after
# every run and then cannot tell whether the binary is stale.
.NOTINTERMEDIATE: $(DIFFTEST_DIR)/%_cases.c

$(DIFFTEST_DIR)/%_cases.c: tools/difftest_gen.py \
    $$(wildcard tools/m68k/*.py) $$(wildcard tools/m68k/families/*.py)
	@mkdir -p $(dir $@)
	python3 tools/difftest_gen.py $* $@

tools/difftest_gen.py:
	@echo "FAIL: tools/difftest_gen.py does not exist; run './dev difftest FAMILY=<name>' once the generator task has landed"
	@exit 1

$(DIFFTEST_DIR)/%.bin: $(DIFFTEST_DIR)/%_cases.c $(DIFFTEST_DIR)/difftest.o \
    $(DIFFTEST_HARNESS_SRCS) $$(DIFFTEST_MUSASHI_OBJS)
	@mkdir -p $(dir $@)
	$(CC) $(DIFFTEST_CASE_FLAGS) $(DIFFTEST_DIR)/difftest.o $< $(DIFFTEST_MUSASHI_OBJS) -lm -o $@

.PHONY: check-difftest-selftest
check-difftest-selftest: $(DIFFTEST_DIR)/selftest.bin
	@set -u; log=$(DIFFTEST_DIR)/selftest.log; cyclog=$(DIFFTEST_DIR)/selftest_cycles.log; \
	acclog=$(DIFFTEST_DIR)/selftest_access.log; oddlog=$(DIFFTEST_DIR)/selftest_odd.log; \
	imasklog=$(DIFFTEST_DIR)/selftest_imask.log; alllog=$(DIFFTEST_DIR)/selftest_all.log; \
	pendlog=$(DIFFTEST_DIR)/selftest_pending.log; \
	if $(DIFFTEST_DIR)/selftest.bin --states 200 --max-report 1200 > $$log 2>&1; then status=0; else status=$$?; fi; \
	cat $$log; \
	last=$$(tail -n 1 $$log); \
	if [ "$$last" != "FAIL: difftest failed_cases=3" ]; then \
	  echo "FAIL: check-difftest-selftest last line was '$$last'"; exit 1; fi; \
	if [ "$$status" -ne 1 ]; then \
	  echo "FAIL: check-difftest-selftest exit status was $$status, want 1"; exit 1; fi; \
	if ! grep -q '^seed: 1$$' $$log; then \
	  echo "FAIL: check-difftest-selftest printed no seed line"; exit 1; fi; \
	if ! grep -q '^family selftest: cases=12 failed=3 ' $$log; then \
	  echo "FAIL: check-difftest-selftest family summary line is missing or wrong"; exit 1; fi; \
	if ! grep -q '^SUMMARY family=selftest cases=12 states_per_case=200 case_pass=9 case_fail=3 cycles_checked=0 access_checked=0 odd_addresses=0 imask_varied=0 seed=1$$' $$log; then \
	  echo "FAIL: check-difftest-selftest summary line is missing or wrong"; exit 1; fi; \
	if ! grep -q '^SUMMARY family=cycles cases=5 states_per_case=200 case_pass=5 case_fail=0 cycles_checked=0 access_checked=0 odd_addresses=0 imask_varied=0 seed=1$$' $$log; then \
	  echo "FAIL: check-difftest-selftest cycles were not ignored without --check-cycles"; exit 1; fi; \
	if ! grep -q '^SUMMARY family=access cases=6 states_per_case=200 case_pass=6 case_fail=0 cycles_checked=0 access_checked=0 odd_addresses=0 imask_varied=0 seed=1$$' $$log; then \
	  echo "FAIL: check-difftest-selftest access cases do not pass without --check-access"; exit 1; fi; \
	if ! grep -q '^SUMMARY family=odd cases=1 states_per_case=200 case_pass=1 case_fail=0 cycles_checked=0 access_checked=0 odd_addresses=0 imask_varied=0 seed=1$$' $$log; then \
	  echo "FAIL: check-difftest-selftest odd case does not pass without --odd-addresses"; exit 1; fi; \
	if ! grep -q '^SUMMARY family=imask cases=1 states_per_case=200 case_pass=1 case_fail=0 cycles_checked=0 access_checked=0 odd_addresses=0 imask_varied=0 seed=1$$' $$log; then \
	  echo "FAIL: check-difftest-selftest imask case does not pass without --vary-imask"; exit 1; fi; \
	if ! grep -q '^  outcome: expected exception vector 5 got no trap$$' $$log; then \
	  echo "FAIL: check-difftest-selftest a real reference exception was not reported as a missing trap"; exit 1; fi; \
	names=$$(sed -n 's/^FAIL case \([^ ]*\) .*/\1/p' $$log | sort -u | tr '\n' ' '); \
	if [ "$$names" != "divu_by_zero_no_trap move_a0_to_usp_wrong wrong_add " ]; then \
	  echo "FAIL: check-difftest-selftest failing cases were '$$names'"; exit 1; fi; \
	if ! grep -q '^  sr: expected [0-9A-F][0-9A-F][0-9A-F][0-9A-F] got [0-9A-F][0-9A-F][0-9A-F][0-9A-F]' $$log; then \
	  echo "FAIL: check-difftest-selftest the wrong_add report has no SR difference line"; exit 1; fi; \
	if ! grep -q '^  usp: expected [0-9A-F][0-9A-F][0-9A-F][0-9A-F][0-9A-F][0-9A-F][0-9A-F][0-9A-F] got [0-9A-F][0-9A-F][0-9A-F][0-9A-F][0-9A-F][0-9A-F][0-9A-F][0-9A-F]' $$log; then \
	  echo "FAIL: check-difftest-selftest the move_a0_to_usp_wrong report has no usp difference line"; exit 1; fi; \
	if $(DIFFTEST_DIR)/selftest.bin --states 200 --check-cycles --max-report 3 > $$cyclog 2>&1; then cstatus=0; else cstatus=$$?; fi; \
	cat $$cyclog; \
	clast=$$(tail -n 1 $$cyclog); \
	if [ "$$clast" != "FAIL: difftest failed_cases=5" ]; then \
	  echo "FAIL: check-difftest-selftest run with --check-cycles last line was '$$clast'"; exit 1; fi; \
	if [ "$$cstatus" -ne 1 ]; then \
	  echo "FAIL: check-difftest-selftest run with --check-cycles exit status was $$cstatus, want 1"; exit 1; fi; \
	if ! grep -q '^family cycles: cases=5 failed=2 ' $$cyclog; then \
	  echo "FAIL: check-difftest-selftest --check-cycles did not fail the wrong-extra case"; exit 1; fi; \
	if ! grep -q '^family selftest: cases=12 failed=3 ' $$cyclog; then \
	  echo "FAIL: check-difftest-selftest --check-cycles lost the wrong_add failure"; exit 1; fi; \
	if ! grep -q '^SUMMARY family=cycles cases=5 states_per_case=200 case_pass=3 case_fail=2 cycles_checked=1 access_checked=0 odd_addresses=0 imask_varied=0 seed=1$$' $$cyclog; then \
	  echo "FAIL: check-difftest-selftest cycle summary line is missing or wrong"; exit 1; fi; \
	if ! grep -q '^SUMMARY family=selftest cases=12 states_per_case=200 case_pass=9 case_fail=3 cycles_checked=1 access_checked=0 odd_addresses=0 imask_varied=0 seed=1$$' $$cyclog; then \
	  echo "FAIL: check-difftest-selftest cycle run selftest summary is missing or wrong"; exit 1; fi; \
	cnames=$$(sed -n 's/^FAIL case \([^ ]*\) .*/\1/p' $$cyclog | sort -u | tr '\n' ' '); \
	if [ "$$cnames" != "lsl_w_imm3_wrong_extra " ]; then \
	  echo "FAIL: check-difftest-selftest --check-cycles failing cases were '$$cnames'"; exit 1; fi; \
	if ! grep -q '^  cycles: expected extra 6 cpu cycles got extra 0 cpu cycles' $$cyclog; then \
	  echo "FAIL: check-difftest-selftest the wrong-extra report has no cycle difference line"; exit 1; fi; \
	if $(DIFFTEST_DIR)/selftest.bin --states 2 --check-cycles --max-report 400 > $$pendlog 2>&1; then pstatus=0; else pstatus=$$?; fi; \
	grep -E '^(family|total|SUMMARY|FAIL: difftest)' $$pendlog; \
	plast=$$(tail -n 1 $$pendlog); \
	if [ "$$plast" != "FAIL: difftest failed_cases=5" ]; then \
	  echo "FAIL: check-difftest-selftest pending-only run last line was '$$plast'"; exit 1; fi; \
	if [ "$$pstatus" -ne 1 ]; then \
	  echo "FAIL: check-difftest-selftest pending-only run exit status was $$pstatus, want 1"; exit 1; fi; \
	if ! grep -q '^  cycles: expected extra 6 cpu cycles got extra 7 cpu cycles' $$pendlog; then \
	  echo "FAIL: check-difftest-selftest the pending-only wrong extra has no cycle difference line"; exit 1; fi; \
	pnames=$$(sed -n 's/^FAIL case \([^ ]*\) .*/\1/p' $$pendlog | sort -u | tr '\n' ' '); \
	if [ "$$pnames" != "divu_by_zero_no_trap lsl_w_imm3_pending_wrong_extra lsl_w_imm3_wrong_extra move_a0_to_usp_wrong wrong_add " ]; then \
	  echo "FAIL: check-difftest-selftest pending-only failing cases were '$$pnames'"; exit 1; fi; \
	if $(DIFFTEST_DIR)/selftest.bin --states 20 --check-access --max-report 400 > $$acclog 2>&1; then astatus=0; else astatus=$$?; fi; \
	grep -E '^(family|total|SUMMARY|FAIL: difftest)' $$acclog; \
	alast=$$(tail -n 1 $$acclog); \
	if [ "$$alast" != "FAIL: difftest failed_cases=6" ]; then \
	  echo "FAIL: check-difftest-selftest --check-access last line was '$$alast'"; exit 1; fi; \
	if [ "$$astatus" -ne 1 ]; then \
	  echo "FAIL: check-difftest-selftest --check-access exit status was $$astatus, want 1"; exit 1; fi; \
	if ! grep -q '^family access: cases=6 failed=3 ' $$acclog; then \
	  echo "FAIL: check-difftest-selftest --check-access did not fail the three wrong sequences"; exit 1; fi; \
	if ! grep -q '^SUMMARY family=access cases=6 states_per_case=20 case_pass=3 case_fail=3 cycles_checked=0 access_checked=1 odd_addresses=0 imask_varied=0 seed=1$$' $$acclog; then \
	  echo "FAIL: check-difftest-selftest --check-access summary line is missing or wrong"; exit 1; fi; \
	anames=$$(sed -n 's/^FAIL case \([^ ]*\) .*/\1/p' $$acclog | sort -u | tr '\n' ' '); \
	if [ "$$anames" != "clr_w_with_read divu_by_zero_no_trap move_a0_to_usp_wrong move_l_to_mem_low_first move_w_from_mem_twice wrong_add " ]; then \
	  echo "FAIL: check-difftest-selftest --check-access failing cases were '$$anames'"; exit 1; fi; \
	if ! grep -q '^  access oracle (Musashi):' $$acclog; then \
	  echo "FAIL: check-difftest-selftest --check-access printed no oracle sequence"; exit 1; fi; \
	if ! grep -q '^  access native (generated C):' $$acclog; then \
	  echo "FAIL: check-difftest-selftest --check-access printed no native sequence"; exit 1; fi; \
	if ! grep -q '^    >>\[[0-9]*\] ' $$acclog; then \
	  echo "FAIL: check-difftest-selftest --check-access marked no differing cycle"; exit 1; fi; \
	if ! grep -q '^  access: first difference at cycle 0 (oracle 1 cycles, native 2 cycles)$$' $$acclog; then \
	  echo "FAIL: check-difftest-selftest --check-access does not show Musashi's CLR writing without a read"; exit 1; fi; \
	if ! awk '/^FAIL case clr_w_with_read /{p=1;next} /^FAIL case /{p=0} p' $$acclog | grep -q '^    >>\[0\] R16 @'; then \
	  echo "FAIL: check-difftest-selftest --check-access did not mark the native CLR read"; exit 1; fi; \
	if $(DIFFTEST_DIR)/selftest.bin --states 20 --odd-addresses --max-report 400 > $$oddlog 2>&1; then ostatus=0; else ostatus=$$?; fi; \
	grep -E '^(family|total|SUMMARY|FAIL: difftest)' $$oddlog; \
	olast=$$(tail -n 1 $$oddlog); \
	if [ "$$olast" != "FAIL: difftest failed_cases=4" ]; then \
	  echo "FAIL: check-difftest-selftest --odd-addresses last line was '$$olast'"; exit 1; fi; \
	if [ "$$ostatus" -ne 1 ]; then \
	  echo "FAIL: check-difftest-selftest --odd-addresses exit status was $$ostatus, want 1"; exit 1; fi; \
	if ! grep -q '^family odd: cases=1 failed=1 ' $$oddlog; then \
	  echo "FAIL: check-difftest-selftest --odd-addresses did not fail the odd-only case"; exit 1; fi; \
	if ! grep -q '^SUMMARY family=odd cases=1 states_per_case=20 case_pass=0 case_fail=1 cycles_checked=0 access_checked=0 odd_addresses=1 imask_varied=0 seed=1$$' $$oddlog; then \
	  echo "FAIL: check-difftest-selftest --odd-addresses summary line is missing or wrong"; exit 1; fi; \
	onames=$$(sed -n 's/^FAIL case \([^ ]*\) .*/\1/p' $$oddlog | sort -u | tr '\n' ' '); \
	if [ "$$onames" != "divu_by_zero_no_trap move_a0_to_usp_wrong move_b_odd_only_wrong wrong_add " ]; then \
	  echo "FAIL: check-difftest-selftest --odd-addresses failing cases were '$$onames'"; exit 1; fi; \
	if $(DIFFTEST_DIR)/selftest.bin --states 20 --vary-imask --max-report 400 > $$imasklog 2>&1; then istatus=0; else istatus=$$?; fi; \
	grep -E '^(family|total|SUMMARY|FAIL: difftest)' $$imasklog; \
	ilast=$$(tail -n 1 $$imasklog); \
	if [ "$$ilast" != "FAIL: difftest failed_cases=4" ]; then \
	  echo "FAIL: check-difftest-selftest --vary-imask last line was '$$ilast'"; exit 1; fi; \
	if [ "$$istatus" -ne 1 ]; then \
	  echo "FAIL: check-difftest-selftest --vary-imask exit status was $$istatus, want 1"; exit 1; fi; \
	if ! grep -q '^family imask: cases=1 failed=1 ' $$imasklog; then \
	  echo "FAIL: check-difftest-selftest --vary-imask did not fail the fixed-mask case"; exit 1; fi; \
	if ! grep -q '^SUMMARY family=imask cases=1 states_per_case=20 case_pass=0 case_fail=1 cycles_checked=0 access_checked=0 odd_addresses=0 imask_varied=1 seed=1$$' $$imasklog; then \
	  echo "FAIL: check-difftest-selftest --vary-imask summary line is missing or wrong"; exit 1; fi; \
	inames=$$(sed -n 's/^FAIL case \([^ ]*\) .*/\1/p' $$imasklog | sort -u | tr '\n' ' '); \
	if [ "$$inames" != "divu_by_zero_no_trap move_a0_to_usp_wrong move_w_d0_d1_forces_imask7 wrong_add " ]; then \
	  echo "FAIL: check-difftest-selftest --vary-imask failing cases were '$$inames'"; exit 1; fi; \
	if ! awk '/^FAIL case move_w_d0_d1_forces_imask7 /{p=1;next} /^FAIL case /{p=0} p' $$imasklog | grep -q '^  sr: expected '; then \
	  echo "FAIL: check-difftest-selftest --vary-imask report has no SR difference line"; exit 1; fi; \
	masks=$$(grep -o 'imask=[0-7]' $$imasklog | sort -u | wc -l | tr -d ' '); \
	if [ "$$masks" -lt 2 ]; then \
	  echo "FAIL: check-difftest-selftest --vary-imask saw only $$masks distinct interrupt masks"; exit 1; fi; \
	if $(DIFFTEST_DIR)/selftest.bin --states 20 --check-access --odd-addresses --vary-imask \
	    --max-report 400 > $$alllog 2>&1; then xstatus=0; else xstatus=$$?; fi; \
	grep -E '^(family|total|SUMMARY|FAIL: difftest)' $$alllog; \
	xlast=$$(tail -n 1 $$alllog); \
	if [ "$$xlast" != "FAIL: difftest failed_cases=8" ]; then \
	  echo "FAIL: check-difftest-selftest all-options last line was '$$xlast'"; exit 1; fi; \
	if [ "$$xstatus" -ne 1 ]; then \
	  echo "FAIL: check-difftest-selftest all-options exit status was $$xstatus, want 1"; exit 1; fi; \
	if ! grep -q '^SUMMARY family=odd cases=1 states_per_case=20 case_pass=0 case_fail=1 cycles_checked=0 access_checked=1 odd_addresses=1 imask_varied=1 seed=1$$' $$alllog; then \
	  echo "FAIL: check-difftest-selftest all-options summary line is missing or wrong"; exit 1; fi; \
	if ! grep -Eq '^    >>\[[0-9]+\] (R|W)8 @[0-9A-F]{5}[13579BDF]' $$alllog; then \
	  echo "FAIL: check-difftest-selftest all-options never touched an odd byte address"; exit 1; fi; \
	xnames=$$(sed -n 's/^FAIL case \([^ ]*\) .*/\1/p' $$alllog | sort -u | tr '\n' ' '); \
	if [ "$$xnames" != "clr_w_with_read divu_by_zero_no_trap move_a0_to_usp_wrong move_b_odd_only_wrong move_l_to_mem_low_first move_w_d0_d1_forces_imask7 move_w_from_mem_twice wrong_add " ]; then \
	  echo "FAIL: check-difftest-selftest all-options failing cases were '$$xnames'"; exit 1; fi; \
	echo "PASS: check-difftest-selftest"

FAMILY ?=
CYCLES ?=
ACCESS ?=
ODD ?=
IMASK ?=
SEED ?=

.PHONY: difftest
difftest: $(if $(FAMILY),$(DIFFTEST_DIR)/$(FAMILY).bin,)
	@if [ -z "$(FAMILY)" ]; then \
	  echo "FAIL: difftest needs a family, e.g. ./dev difftest FAMILY=move"; exit 1; fi
	@$(DIFFTEST_DIR)/$(FAMILY).bin $(if $(SEED),--seed $(SEED)) \
	  $(if $(CYCLES),--check-cycles) $(if $(ACCESS),--check-access) $(if $(ODD),--odd-addresses) $(if $(IMASK),--vary-imask)
