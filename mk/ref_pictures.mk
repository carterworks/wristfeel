# floors.txt is the strict table, measured in the z80-held test configuration;
# floors_sound.txt is the game as played (docs/notes/sound_wiring.md, "Two configurations").
REF_PICTURES_FLOORS := tests/ref_pictures/floors.txt
REF_PICTURES_FLOORS_SOUND := tests/ref_pictures/floors_sound.txt
TEST_RENDER_SPRITES := $(BUILD)/tests/test_render_sprites

REF_PICTURES_ARGS = --game $(HEADLESS_BIN) --reference $(ORACLE)/refemu \
  --rom $(ROM) --floors held=$(REF_PICTURES_FLOORS) --floors sound=$(REF_PICTURES_FLOORS_SOUND) \
  --cache $(BUILD)/cache/captures \
  $(if $(filter command line,$(origin MOVIE)),--movie "$(MOVIE)") \
  $(if $(REF_PICTURES_CONFIG),--config $(REF_PICTURES_CONFIG))
REF_PICTURES_PLAN := $(BUILD)/check-ref-pictures/plan.txt
SMOKE_PARTS := menu rush round1 time continue continue_yes round2_held round2_sound owner sample
SMOKE_TARGETS := $(addprefix check-ref-pictures-smoke-,$(SMOKE_PARTS))
SMOKE_CORE_PARTS := $(filter-out sample,$(SMOKE_PARTS))
SMOKE_CORE_FILES := $(addprefix tests/infra/core_segments_smoke_,$(addsuffix .txt,$(SMOKE_CORE_PARTS)))
SMOKE_RANGES_round2_held := 0:29000

.PHONY: $(SMOKE_TARGETS) check-platform-render

define SMOKE_CORE_RULE
check-ref-pictures-smoke-$(1): $(HEADLESS_BIN) $(ORACLE)/refemu $(REF_PICTURES_FLOORS) \
    $(REF_PICTURES_FLOORS_SOUND) tests/infra/core_segments_smoke_$(1).txt \
    tests/infra/pinned.txt tests/infra/equal_frames.txt
	@mkdir -p $(BUILD)/check-ref-pictures/$(1)
	@python3 tools/core_plan.py plan --title check-ref-pictures-smoke-$(1) \
	  --core tests/infra/core_segments_smoke_$(1).txt --sample-frames 0 --pinned none \
	  $(if $(SMOKE_RANGES_$(1)),--range $(SMOKE_RANGES_$(1))) \
	  --out $(BUILD)/check-ref-pictures/$(1)/plan.txt
	@python3 tools/ref_pictures.py $(REF_PICTURES_ARGS) \
	  --work $(BUILD)/check-ref-pictures/$(1) --plan $(BUILD)/check-ref-pictures/$(1)/plan.txt
endef
$(foreach part,$(SMOKE_CORE_PARTS),$(eval $(call SMOKE_CORE_RULE,$(part))))

.PHONY: check-ref-pictures-smoke-round2_held_tail
check-ref-pictures-smoke-round2_held_tail: $(HEADLESS_BIN) $(ORACLE)/refemu \
    $(REF_PICTURES_FLOORS) $(REF_PICTURES_FLOORS_SOUND) \
    tests/infra/core_segments_smoke_round2_held.txt tests/infra/pinned.txt \
    tests/infra/equal_frames.txt
	@mkdir -p $(BUILD)/check-ref-pictures/round2_held_tail
	@python3 tools/core_plan.py plan --title check-ref-pictures-smoke-round2_held_tail \
	  --core tests/infra/core_segments_smoke_round2_held.txt --sample-frames 0 --pinned none \
	  --range 29000:35400 --out $(BUILD)/check-ref-pictures/round2_held_tail/plan.txt
	@python3 tools/ref_pictures.py $(REF_PICTURES_ARGS) \
	  --work $(BUILD)/check-ref-pictures/round2_held_tail \
	  --plan $(BUILD)/check-ref-pictures/round2_held_tail/plan.txt

.PHONY: check-ref-pictures-smoke-sample check-ref-pictures-corpus check-core-selection check-core-coverage core-measure core-select check-platform-render test-warm
check-ref-pictures-smoke-sample: $(HEADLESS_BIN) $(ORACLE)/refemu $(REF_PICTURES_FLOORS) \
    $(REF_PICTURES_FLOORS_SOUND) tests/infra/core_segments_smoke_sample.txt \
    tests/infra/pinned.txt tests/infra/equal_frames.txt
	@mkdir -p $(BUILD)/check-ref-pictures/sample
	@python3 tools/core_plan.py plan --title check-ref-pictures-smoke-sample \
	  --core tests/infra/core_segments_smoke_sample.txt \
	  $(foreach f,$(SMOKE_CORE_FILES),--outside-core $(f)) \
	  --out $(BUILD)/check-ref-pictures/sample/plan.txt
	@python3 tools/ref_pictures.py $(REF_PICTURES_ARGS) \
	  --work $(BUILD)/check-ref-pictures/sample --plan $(BUILD)/check-ref-pictures/sample/plan.txt

# oracle/trace.mk sets a default MOVIE, so only a command-line MOVIE limits a run;
# REF_PICTURES_CONFIG=held or =sound limits it to one configuration.
# Each movie runs in the game, in each configuration, with every frame written,
# several movies at once (tools/run_jobs.py: RISTAR_JOBS, SERIAL=1), so it needs
# about 1 GB of scratch space per running movie; the frames are deleted as it goes.
# The reference's captures come from build/cache/captures (tools/capture_cache.py),
# keyed on the content of the reference binary, the ROM, the movie and every tool
# file the capture path imports or executes (tools/ref_pictures.py,
# tools/frame_pictures.py, tools/capture_cache.py, tools/run_jobs.py,
# tools/slot_pool.py); REFRESH=1 runs the reference on every movie and replaces
# the stored captures.
#
# check-ref-pictures replays the coverage core, a stratified random sample of the
# rest (SAMPLE_SEED=<n> repeats one) and the pinned regressions, each prefix held
# to the floors the last whole-corpus run gives it (tools/core_plan.py,
# docs/notes/test_speed.md).  check-ref-pictures-corpus replays every movie whole
# against floors.txt and floors_sound.txt and writes the per-frame map the
# integrator copies to tests/infra/equal_frames.txt (`./dev soak`).
# The warm state the record assumes, reachable through ./dev test-warm: build,
# measure the coverage core, and replay the whole corpus once so the capture cache
# holds the reference hashes and differing frames every planned prefix can ask for.
test-warm:
	@$(MAKE) --no-print-directory build
	@$(MAKE) --no-print-directory decomp
	@$(MAKE) --no-print-directory core-measure
	@$(MAKE) --no-print-directory check-ref-pictures-corpus
	@echo "PASS: test-warm"

check-ref-pictures-corpus: $(HEADLESS_BIN) $(ORACLE)/refemu $(REF_PICTURES_FLOORS) $(REF_PICTURES_FLOORS_SOUND)
	@mkdir -p $(BUILD)/check-ref-pictures-corpus
	@rm -rf $(BUILD)/check-ref-pictures-corpus/equal-map
	@python3 tools/ref_pictures.py $(REF_PICTURES_ARGS) --work $(BUILD)/check-ref-pictures-corpus \
	  --equal-map $(BUILD)/check-ref-pictures-corpus/equal-map > $(BUILD)/check-ref-pictures-corpus/output.txt; rc=$$?; \
	if [ $$rc -eq 0 ]; then \
	  python3 tools/core_plan.py merge-map $(BUILD)/check-ref-pictures-corpus/equal-map \
	    > $(BUILD)/check-ref-pictures-corpus/equal_frames.txt; \
	  if ! cmp -s $(BUILD)/check-ref-pictures-corpus/equal_frames.txt tests/infra/equal_frames.txt; then \
	    echo "check-ref-pictures-corpus: the per-frame map differs from tests/infra/equal_frames.txt; the integrator copies $(BUILD)/check-ref-pictures-corpus/equal_frames.txt there at landing"; \
	  fi; \
	  head -n -1 $(BUILD)/check-ref-pictures-corpus/output.txt; \
	  tail -n 1 $(BUILD)/check-ref-pictures-corpus/output.txt; \
	else \
	  cat $(BUILD)/check-ref-pictures-corpus/output.txt; \
	fi; exit $$rc

# The coverage of every movie, per window, measured on build/ristar-trace and kept
# in the capture cache by content (about 30 minutes for the corpus; run at landing
# or in the background, never inside a suite).  core-select chooses the core from
# it; check-core-selection recomputes the coverage from the newest measurement of
# each movie and fails when the core no longer covers the corpus.
core-measure: $(BUILD)/ristar-trace
	@python3 tools/segment_coverage.py measure --jobs 4

core-select: $(BUILD)/ristar-trace
	@python3 tools/segment_coverage.py select

check-core-selection: core-measure
	@python3 tests/infra/check_core_parts.py
	@python3 tools/segment_coverage.py check

# The newest measurement may come from an older binary, so test-exact's check can pass
# while the build under test executes something the core misses; soak measures this
# build (cached by the trace binary's hash) and checks against that.
check-core-coverage: $(BUILD)/ristar-trace
	@python3 tools/segment_coverage.py measure >/dev/null && python3 tools/segment_coverage.py check

$(TEST_RENDER_SPRITES): tests/platform/test_render_sprites.c src/platform/vdp_render.c src/platform/vdp.h
	@mkdir -p $(BUILD)/tests
	$(CC) -O1 -g -Wall -Wextra -Isrc/platform -o $@ tests/platform/test_render_sprites.c \
	  src/platform/vdp_render.c

check-platform-render: $(TEST_RENDER_SPRITES)
	@$(TEST_RENDER_SPRITES)
