LIVENESS_TABLE := $(BUILD)/gen/liveness.txt
LIVENESS_GEN_OBJS = $(patsubst $(BUILD)/gen/%.c,$(GAME_OBJDIR)/gen/%.o,$(GAME_TRANSLATED_SRCS))
LIVENESS_CHECK = python3 tools/liveness.py check \
  --cflags "$(GAME_CFLAGS)" \
  --link "$(filter-out $(LIVENESS_GEN_OBJS),$(HEADLESS_OBJS))"

.PHONY: liveness check-liveness check-liveness-full

$(LIVENESS_TABLE): $$(TRANSLATE_STAMP) $(BUILD)/analysis/callgraph.json \
  tools/liveness.py db/indirect.txt
	@python3 tools/liveness.py self-test >/dev/null
	@python3 tools/liveness.py table

liveness: $(LIVENESS_TABLE)

# Here because mk/hand.mk is read before this file: they run the leaf verifier, which reads
# the table and the call graph.
check-hand check-hand-corpus hand-accept hand-accept-batch hand-verify: $(LIVENESS_TABLE)

# The poisoned build is a private copy of build/gen under build/liveness/
# linked with the exact game's other objects; it never reaches the game.
check-liveness: rom-check
	+@$(MAKE) --no-print-directory $(HEADLESS_BIN)
	+@$(MAKE) --no-print-directory $(LIVENESS_TABLE)
	@python3 tools/liveness.py self-test | tail -1
	@python3 tools/liveness.py table-bounds | tail -1
	@$(LIVENESS_CHECK) --sample $(if $(SAMPLE),$(SAMPLE),240) \
	  $(if $(SEED),--seed $(SEED)) --movies $(if $(MOVIES),$(MOVIES),idle,level1,options)

check-liveness-full: rom-check
	+@$(MAKE) --no-print-directory $(HEADLESS_BIN)
	+@$(MAKE) --no-print-directory $(LIVENESS_TABLE)
	@$(LIVENESS_CHECK) --all $(if $(SEED),--seed $(SEED)) --movies all \
	  $(if $(TABLE),--table $(TABLE))

.PHONY: check-liveness-unknown-call
check-liveness-unknown-call:
	@python3 tests/liveness/check_liveness_unknown_call.py

.PHONY: check-liveness-table-control
check-liveness-table-control:
	@python3 tests/liveness/check_table_control.py
