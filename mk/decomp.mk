# The decompiled build: its own translation, its own objects and its own
# binaries, beside the exact build. mk/decomp.mk is read before mk/game.mk, so
# every variable here is recursive and every prerequisite that needs a variable
# from mk/game.mk is expanded in secondary expansion.

.SECONDEXPANSION:

DECOMP_GEN_DIR = $(BUILD)/gen-decomp
DECOMP_VERIFY_GEN_DIR = $(BUILD)/gen-decomp-verify/gen
DECOMP_TRANSLATE_STAMP = $(BUILD)/gen-decomp/.translate-stamp
DECOMP_OBJDIR = $(BUILD)/decomp-obj
DECOMP_TRACE_OBJDIR = $(BUILD)/decomp-obj-trace

DECOMP_HEADLESS_BIN = $(BUILD)/ristar-decomp-headless
DECOMP_SDL_BIN = $(BUILD)/ristar-decomp
DECOMP_TRACE_BIN = $(BUILD)/ristar-decomp-trace
DECOMP_TRACE_DEFER_BIN = $(BUILD)/ristar-decomp-trace-defer

DECOMP_CFLAGS = $(filter-out -I$(BUILD)/gen,$(GAME_CFLAGS)) \
  -I$(BUILD)/gen-decomp -I$(BUILD)/gen
DECOMP_GAME_HDRS = $(filter-out $(BUILD)/gen/gen.h,$(GAME_HDRS)) \
  $(BUILD)/gen-decomp/gen.h $(BUILD)/gen/names.h

DECOMP_GEN_OBJS = $(patsubst $(BUILD)/gen/%.c,$(DECOMP_OBJDIR)/gen/%.o,$(GAME_GEN_SRCS))
DECOMP_SHARED_OBJS = $(patsubst %.c,$(DECOMP_OBJDIR)/%.o,$(GAME_SHARED_SRCS))
DECOMP_GAME_OBJS = $(patsubst %.c,$(DECOMP_OBJDIR)/%.o,$(GAME_GAME_SRCS) $(GAME_HAND_SRCS))
DECOMP_HEADLESS_BACKEND_OBJ = $(DECOMP_OBJDIR)/src/platform/backend_headless.o
DECOMP_SDL_BACKEND_OBJ = $(DECOMP_OBJDIR)/src/platform/backend_sdl.o
DECOMP_HEADLESS_OBJS = $(DECOMP_GEN_OBJS) $(DECOMP_SHARED_OBJS) \
  $(DECOMP_GAME_OBJS) $(DECOMP_HEADLESS_BACKEND_OBJ)
DECOMP_SDL_OBJS = $(DECOMP_GEN_OBJS) $(DECOMP_SHARED_OBJS) \
  $(DECOMP_GAME_OBJS) $(DECOMP_SDL_BACKEND_OBJ)

DECOMP_TRACE_GEN_OBJS = $(patsubst $(BUILD)/gen/%.c,$(DECOMP_TRACE_OBJDIR)/gen/%.o,$(GAME_GEN_SRCS))
DECOMP_TRACE_SHARED_OBJS = $(patsubst %.c,$(DECOMP_TRACE_OBJDIR)/%.o,$(GAME_SHARED_SRCS))
DECOMP_TRACE_GAME_OBJS = $(patsubst %.c,$(DECOMP_TRACE_OBJDIR)/%.o,$(GAME_GAME_SRCS) $(GAME_HAND_SRCS))
DECOMP_TRACE_BACKEND_OBJ = $(DECOMP_TRACE_OBJDIR)/src/platform/backend_headless.o
DECOMP_TRACE_OBJS = $(DECOMP_TRACE_GEN_OBJS) $(DECOMP_TRACE_SHARED_OBJS) \
  $(DECOMP_TRACE_GAME_OBJS) $(DECOMP_TRACE_BACKEND_OBJ)

DECOMP_DEFER_RT_TRACE_OBJ = $(DECOMP_TRACE_OBJDIR)/defer/rt/m68k_rt.o
DECOMP_TRACE_DEFER_TABLE = $(DECOMP_TRACE_OBJDIR)/defer/table/defer_set.c
DECOMP_TRACE_DEFER_OBJS = $(filter-out $(DECOMP_TRACE_OBJDIR)/src/platform/m68k_rt.o,$(DECOMP_TRACE_OBJS)) \
  $(DECOMP_DEFER_RT_TRACE_OBJ) $(DECOMP_TRACE_DEFER_TABLE:.c=.o)

PLANT_DIR := $(BUILD)/work/side-build/plant

.PHONY: decomp decomp-binaries decomp-defer-table-always \
  check-decomp-build check-decomp-build-control check-decomp-control \
  check-exact-pure check-play-exact

$(DECOMP_TRANSLATE_STAMP): mk/decomp.mk $(BUILD)/gen/.translate-stamp $$(TRANSLATE_INPUTS)
	@mkdir -p $(BUILD)/gen-decomp
	python3 tools/translate.py --rom $(ROM) --db db --out $(BUILD)/gen-decomp \
	  --verify-out $(BUILD)/gen-decomp-verify/gen \
	  --segment FF9000:$(TRANSLATE_RAMCODE):ff9000 \
	  --replacements src/game/replacements.txt
	@touch $@

# Every decompiled object is compiled again; only the include path and the
# object directory differ from the exact rule.
$(DECOMP_OBJDIR)/gen/%.o: $(BUILD)/gen-decomp/%.c $(BUILD)/gen-decomp/gen.h \
    $$(DECOMP_GAME_HDRS) | $(BUILD)/hand/shipped.stamp
	@mkdir -p $(dir $@)
	$(CC) $(DECOMP_CFLAGS) -MMD -MF $(@:.o=.d) -c $< -o $@

$(DECOMP_TRACE_OBJDIR)/gen/%.o: $(BUILD)/gen-decomp/%.c $(BUILD)/gen-decomp/gen.h \
    $$(DECOMP_GAME_HDRS) | $(BUILD)/hand/shipped.stamp
	@mkdir -p $(dir $@)
	$(CC) $(DECOMP_CFLAGS) -DM68K_TRACE -MMD -MF $(@:.o=.d) -c $< -o $@

$(DECOMP_OBJDIR)/gen/z80/z80_driver.o: $(BUILD)/gen/z80/z80_driver.c \
    $$(DECOMP_GAME_HDRS) | $(BUILD)/hand/shipped.stamp
	@mkdir -p $(dir $@)
	$(CC) $(DECOMP_CFLAGS) -MMD -MF $(@:.o=.d) -c $< -o $@

$(DECOMP_TRACE_OBJDIR)/gen/z80/z80_driver.o: $(BUILD)/gen/z80/z80_driver.c \
    $$(DECOMP_GAME_HDRS) | $(BUILD)/hand/shipped.stamp
	@mkdir -p $(dir $@)
	$(CC) $(DECOMP_CFLAGS) -DM68K_TRACE -MMD -MF $(@:.o=.d) -c $< -o $@

$(DECOMP_OBJDIR)/%.o: %.c $$(DECOMP_GAME_HDRS) | $(BUILD)/hand/shipped.stamp
	@mkdir -p $(dir $@)
	$(CC) $(DECOMP_CFLAGS) -MMD -MF $(@:.o=.d) -c $< -o $@

$(DECOMP_TRACE_OBJDIR)/%.o: %.c $$(DECOMP_GAME_HDRS) | $(BUILD)/hand/shipped.stamp
	@mkdir -p $(dir $@)
	$(CC) $(DECOMP_CFLAGS) -DM68K_TRACE -MMD -MF $(@:.o=.d) -c $< -o $@

$(DECOMP_OBJDIR)/src/platform/backend_sdl.o: src/platform/backend_sdl.c \
    $$(DECOMP_GAME_HDRS) | $(BUILD)/hand/shipped.stamp
	@mkdir -p $(dir $@)
	$(CC) $(DECOMP_CFLAGS) $(SDL2_CFLAGS) -MMD -MF $(@:.o=.d) -c $< -o $@

$(DECOMP_OBJDIR)/src/platform/trap_report.o \
    $(DECOMP_TRACE_OBJDIR)/src/platform/trap_report.o: $(BUILD)/trap_report/build_id.h
$(DECOMP_OBJDIR)/src/platform/trap_report.o \
    $(DECOMP_TRACE_OBJDIR)/src/platform/trap_report.o: DECOMP_CFLAGS += -include $(BUILD)/trap_report/build_id.h

$(DECOMP_DEFER_RT_TRACE_OBJ): src/platform/m68k_rt.c \
    $$(DECOMP_GAME_HDRS) | $(BUILD)/hand/shipped.stamp
	@mkdir -p $(dir $@)
	$(CC) $(DECOMP_CFLAGS) -DM68K_TRACE -DM68K_DEFER -MMD -MF $(@:.o=.d) -c $< -o $@

$(DECOMP_TRACE_DEFER_TABLE): decomp-defer-table-always $(BUILD)/gen-decomp/functions.json \
    $(DECOMP_TRANSLATE_STAMP)
	@mkdir -p $(dir $@)
	@python3 tools/m68k/deferral.py table --functions $(BUILD)/gen-decomp/functions.json \
	  --replacements src/game/replacements.txt --set $(BUILD)/gen-decomp/deferred.txt \
	  --out $@ --copy $(DECOMP_TRACE_DEFER_BIN).set

$(BUILD)/decomp-obj-trace/defer/table/defer_set.o: $(BUILD)/decomp-obj-trace/defer/table/defer_set.c \
    $(BUILD)/gen-decomp/gen.h $$(DECOMP_GAME_HDRS) | $(BUILD)/hand/shipped.stamp
	@mkdir -p $(dir $@)
	$(CC) $(DECOMP_CFLAGS) -MMD -MF $(@:.o=.d) -c $< -o $@

$(DECOMP_HEADLESS_BIN): $$(DECOMP_HEADLESS_OBJS) $(DECOMP_HEADLESS_BIN).objs \
    | $(BUILD)/hand/shipped.stamp
	$(CC) -g $(filter %.o,$^) -lm -o $@.tmp
	@mv $@.tmp $@

$(DECOMP_SDL_BIN): $$(DECOMP_SDL_OBJS) $(DECOMP_SDL_BIN).objs \
    | $(BUILD)/hand/shipped.stamp
	$(CC) -g $(filter %.o,$^) $(SDL2_LIBS) -lm -o $@.tmp
	@mv $@.tmp $@

$(DECOMP_TRACE_BIN): $$(DECOMP_TRACE_OBJS) $(DECOMP_TRACE_BIN).objs \
    | $(BUILD)/hand/shipped.stamp
	$(CC) -g $(filter %.o,$^) -lm -o $@.tmp
	@mv $@.tmp $@

$(DECOMP_TRACE_DEFER_BIN): $$(DECOMP_TRACE_DEFER_OBJS) $(DECOMP_TRACE_DEFER_BIN).objs \
    | $(BUILD)/hand/shipped.stamp
	$(CC) -g $(filter %.o,$^) -lm -o $@.tmp
	@mv $@.tmp $@

decomp: rom-check
	+@$(MAKE) --no-print-directory translate
	+@$(MAKE) --no-print-directory $(DECOMP_TRANSLATE_STAMP)
	+@$(MAKE) --no-print-directory -j$(JOBS) decomp-binaries
	@echo "PASS: decomp"

decomp-binaries: $(DECOMP_HEADLESS_BIN) $(DECOMP_SDL_BIN) $(DECOMP_TRACE_BIN) \
    $(DECOMP_TRACE_DEFER_BIN)

$(PLANT_DIR)/%.o: $(PLANT_DIR)/%.c $$(DECOMP_GAME_HDRS)
	@mkdir -p $(dir $@)
	$(CC) $(DECOMP_CFLAGS) -MMD -MF $(@:.o=.d) -c $< -o $@

check-decomp-build: build decomp
	@python3 tests/build/check_decomp_build.py

check-decomp-build-control: build decomp
	@python3 tests/build/check_decomp_build.py --control

check-decomp-control: decomp
	@python3 tests/build/check_decomp_control.py

check-exact-pure: build
	@python3 tests/build/check_exact_pure.py

check-play-exact: build
	@python3 tests/play/check_play_exact.py
