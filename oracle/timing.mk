# Timing vectors (docs/hw/timing_spec_2.md): the same instruction vectors on the
# reference and on the rig's core with the rig's rules, which must agree, and
# the reference's own cycle table against the rig core's.
TV_DIR := $(BUILD)/oracle/timing
TV_REF_OBJS = $(filter-out $(REFEMU_OBJDIR)/main.o,$(REFEMU_OBJS))
TV_RIG_FLAGS = -O2 -Isrc/platform -Ioracle/rig -Ioracle/timing \
  -DMUSASHI_HEADER='"$(MUSASHI_SRC)/m68k.h"' -DMUSASHI_CNF='"m68kconf.h"' \
  -include oracle/m68k/m68kconf.h $(MUSASHI_INC)

.SECONDEXPANSION:

$(TV_DIR)/vectors_ref: oracle/timing/vectors_ref.c oracle/timing/vectors.h $$(TV_REF_OBJS)
	@mkdir -p $(dir $@)
	$(CC) $(REFEMU_CFLAGS) -Ioracle/timing $(REFEMU_INC) $< $(TV_REF_OBJS) -lm -o $@

$(TV_DIR)/vectors_rig: oracle/timing/vectors_rig.c oracle/timing/vectors.h oracle/rig/rules.h \
    oracle/m68k/timing.h src/platform/m68k.h src/platform/hw.h $$(MUSASHI_OBJS)
	@mkdir -p $(dir $@)
	$(CC) $(TV_RIG_FLAGS) $< $(MUSASHI_OBJS) -lm -o $@

# The reference's per-opcode base table, in CPU cycles, for the table comparison.
$(TV_DIR)/ref_cycles_dump: oracle/timing/ref_cycles_dump.c
	@mkdir -p $(dir $@)
	$(CC) -O2 -w -I$(GPGX)/m68k $< -o $@

$(TV_DIR)/ref_cycles.bin: $(TV_DIR)/ref_cycles_dump
	$< $@

.PHONY: check-timing-vectors
check-timing-vectors: $(TV_DIR)/vectors_ref $(TV_DIR)/vectors_rig $(TV_DIR)/ref_cycles.bin \
    $(BUILD)/oracle/musashi_cycles.bin
	@python3 tests/timing_lead/check_timing_vectors.py --ref $(TV_DIR)/vectors_ref \
	  --rig $(TV_DIR)/vectors_rig --ref-table $(TV_DIR)/ref_cycles.bin \
	  --rig-table $(BUILD)/oracle/musashi_cycles.bin --work $(TV_DIR)/work
