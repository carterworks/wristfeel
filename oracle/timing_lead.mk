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
