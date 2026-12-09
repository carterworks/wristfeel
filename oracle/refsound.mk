# Sound-side capture from the reference harness. Test data only, never committed.
# refemu-sound is the same frontend as refemu with the Z80 instruction hook wrapped
# at link time (--wrap=z80_run); the plain refemu binary and its outputs are unchanged.

REFSOUND := $(BUILD)/oracle/refsound
REFSOUND_MAIN := $(REFSOUND)/obj/main.o
REFEMU_CORE_OBJS := $(filter-out $(REFEMU_OBJDIR)/main.o,$(REFEMU_OBJS))
REF_SOUND_DIR := $(BUILD)/ref-sound
REF_SOUND_DEFAULT_MOVIES := idle level1
REF_SOUND_MOVIES := $(if $(strip $(MOVIE)),$(strip $(MOVIE)),$(REF_SOUND_DEFAULT_MOVIES))
REF_SOUND_CHECK_MOVIES := idle level1
REF_SOUND_STAMPS := $(addprefix $(REF_SOUND_DIR)/,$(addsuffix /capture.stamp,$(REF_SOUND_MOVIES)))

$(REFSOUND_MAIN): oracle/refemu/main.c oracle/refemu/osd.h src/platform/movie.h src/platform/snapshot.h
	@mkdir -p $(dir $@)
	$(CC) -c $(REFEMU_CFLAGS) -DREFSOUND_Z80_TRACE $(REFEMU_INC) $< -o $@

$(REFSOUND)/refemu-sound: $(REFEMU_CORE_OBJS) $(REFSOUND_MAIN)
	@mkdir -p $(dir $@)
	$(CC) -Wl,--wrap=z80_run $^ -lm -o $@

$(REF_SOUND_DIR)/%/capture.stamp: movies/%.txt $(REFSOUND)/refemu-sound
	@mkdir -p $(REF_SOUND_DIR)/$*
	@frames=$$(awk '/^# frames:/ { print $$3; exit }' $<); \
	if [ -z "$$frames" ]; then frames=3000; fi; \
	$(REFSOUND)/refemu-sound --rom $(ROM) --out $(REF_SOUND_DIR)/$*/run \
	  --movie $< --frames $$frames --frame-every 60 --state-every 300 \
	  --ym-log $(REF_SOUND_DIR)/$*/ym.log \
	  --ym-render-log $(REF_SOUND_DIR)/$*/ym_render.log \
	  --audio-wav $(REF_SOUND_DIR)/$*/audio.wav \
	  --z80-trace $(REF_SOUND_DIR)/$*/z80_trace.txt \
	  --z80-trace-from 166 --z80-trace-to 172 \
	  --z80-ram-dump $(REF_SOUND_DIR)/$*/z80ram_0170.bin --at-frame 170 \
	  --z80-bus-log $(REF_SOUND_DIR)/$*/z80_bus.log
	$(REFSOUND)/refemu-sound --rom $(ROM) --out $(REF_SOUND_DIR)/$*/run-z80trace \
	  --movie $< --frames 417 \
	  --z80-trace $(REF_SOUND_DIR)/$*/z80_trace_dac.txt \
	  --z80-trace-from 414 --z80-trace-to 416
	@touch $@

.PHONY: ref-sound check-ref-sound

ref-sound: $(REF_SOUND_STAMPS)

check-ref-sound: $(addprefix $(REF_SOUND_DIR)/,$(addsuffix /capture.stamp,$(REF_SOUND_CHECK_MOVIES))) $(addprefix $(BUILD)/ref/,$(addsuffix /hashes.txt,$(REF_SOUND_CHECK_MOVIES)))
	@fail=""; \
	for m in $(REF_SOUND_CHECK_MOVIES); do \
	  python3 tools/sound_log.py check-run --movie $$m --movie-file movies/$$m.txt \
	    --run $(REF_SOUND_DIR)/$$m/run --reference $(BUILD)/ref/$$m \
	    --log $(REF_SOUND_DIR)/$$m/ym.log \
	    --wav $(REF_SOUND_DIR)/$$m/audio.wav \
	    --bus $(REF_SOUND_DIR)/$$m/z80_bus.log \
	    --z80ram $(REF_SOUND_DIR)/$$m/z80ram_0170.bin \
	    --z80ram-frame 170 --rom $(ROM) \
	    --z80ram-offset 0x0CC599 --z80ram-size 0x2DC \
	    --z80trace $(REF_SOUND_DIR)/$$m/z80_trace.txt \
	    --z80trace-dac $(REF_SOUND_DIR)/$$m/z80_trace_dac.txt \
	    || fail="$$fail $$m"; \
	done; \
	if [ -n "$$fail" ]; then echo "FAIL: check-ref-sound$$fail"; exit 1; fi; \
	echo "PASS: check-ref-sound"
