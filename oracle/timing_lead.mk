# refemu-time: refemu with -DTIMING_LEAD_TRACE (opt-in per-instruction 68000 time trace),
# for mk/timing_lead.mk.  Lives here because it needs REFEMU_OBJS from oracle/oracle.mk,
# which is read after mk/*.mk.

TL_REF_MAIN := $(BUILD)/oracle/timing_lead/obj/main.o

$(TL_REF_MAIN): oracle/refemu/main.c oracle/refemu/osd.h src/platform/movie.h src/platform/snapshot.h
	@mkdir -p $(dir $@)
	$(CC) -c $(REFEMU_CFLAGS) -DTIMING_LEAD_TRACE $(REFEMU_INC) $< -o $@

$(BUILD)/oracle/timing_lead/refemu-time: $(filter-out $(REFEMU_OBJDIR)/main.o,$(REFEMU_OBJS)) $(TL_REF_MAIN)
	@mkdir -p $(dir $@)
	$(CC) $^ -lm -o $@

# The same measurement with the rig in the game's place and no deferral set: every
# timing rule the rig shares with the game, against the reference.
TLR_ARGS = --ref-bin $(BUILD)/oracle/timing_lead/refemu-time --game-bin tests/timing_lead/rig_as_game.sh \
  --rom $(ROM) --movie level1 --frames 416 --polls 710 --work $(BUILD)/work/timing-lead/rig \
  --expect tests/timing_lead/expected_rig_level1.txt --check-name check-timing-lead-rig

.PHONY: check-timing-lead-rig timing-lead-rig-expect
check-timing-lead-rig: $(BUILD)/oracle/timing_lead/refemu-time $(RIG) $(BUILD)/oracle/musashi_cycles.bin
	@RIG=$(RIG) RIG_CYCLES=$(BUILD)/oracle/musashi_cycles.bin python3 tests/timing_lead/check_timing_lead.py $(TLR_ARGS)

timing-lead-rig-expect: $(BUILD)/oracle/timing_lead/refemu-time $(RIG) $(BUILD)/oracle/musashi_cycles.bin
	@RIG=$(RIG) RIG_CYCLES=$(BUILD)/oracle/musashi_cycles.bin python3 tests/timing_lead/check_timing_lead.py $(TLR_ARGS) --write-expect
