CLEAN_BUILD_DIR := $(BUILD)/work/check-clean-build
CLEAN_BUILD_TREE := $(CLEAN_BUILD_DIR)/tree
# CLEAN_BUILD_REV=<commit> checks that commit's files instead of the working tree.
CLEAN_BUILD_REV ?=
CLEAN_BUILD_LOCK := $(if $(RISTAR_HEAVY_LOCK_HELD),,flock $(CURDIR))
CLEAN_BUILD_MAKE = $(MAKE) --no-print-directory -C $(CLEAN_BUILD_TREE)

.PHONY: check-clean-build

# A full build from nothing takes minutes; translating for real, resolving every
# game binary's rules and preprocessing every game object (-MM, which needs each
# included header to exist) from an empty build directory finds the same missing
# rules in a fraction of the time.
check-clean-build: rom-check
	@set -e; tree=$(CLEAN_BUILD_TREE); out=$(CLEAN_BUILD_DIR); \
	rm -rf "$$tree"; mkdir -p "$$tree"; \
	if [ -n "$(CLEAN_BUILD_REV)" ]; then \
	  git archive "$(CLEAN_BUILD_REV)" | tar -x -C "$$tree"; \
	else \
	  git ls-files -z | tar --null --no-recursion --ignore-failed-read -T - -cf - | tar -x -C "$$tree"; \
	fi; \
	files=$$(cd "$$tree" && find . -type f | wc -l); \
	ln -s "$(abspath $(ROM))" "$$tree/$(ROM)"; \
	if ! $(CLEAN_BUILD_LOCK) $(CLEAN_BUILD_MAKE) translate > "$$out/translate.log" 2>&1; then \
	  tail -5 "$$out/translate.log"; \
	  echo "FAIL: check-clean-build translate from an empty build failed (see $$out/translate.log)"; exit 1; \
	fi; \
	gen=$$(ls "$$tree"/$(BUILD)/gen/gen_*.c | wc -l); \
	rc=0; $(CLEAN_BUILD_MAKE) -n -k game-binaries > "$$out/resolve.log" 2>&1 || rc=$$?; \
	if grep -q "No rule to make target" "$$out/resolve.log" || [ "$$rc" != 0 ]; then \
	  grep "No rule to make target\|\*\*\*" "$$out/resolve.log" | head -10; \
	  echo "FAIL: check-clean-build the game binaries do not resolve from an empty build (exit $$rc)"; exit 1; \
	fi; \
	deps=$$($(CLEAN_BUILD_MAKE) --eval 'clean-build-deps-list: ; @echo $$(GAME_DEPS)' clean-build-deps-list); \
	if ! $(CLEAN_BUILD_LOCK) $(CLEAN_BUILD_MAKE) -k -j$(JOBS) $$deps > "$$out/deps.log" 2>&1; then \
	  grep "error\|\*\*\*" "$$out/deps.log" | head -10; \
	  echo "FAIL: check-clean-build a game object does not preprocess from an empty build (see $$out/deps.log)"; exit 1; \
	fi; \
	echo "PASS: check-clean-build files=$$files gen=$$gen objects=$$(echo $$deps | wc -w) rev=$(if $(CLEAN_BUILD_REV),$(CLEAN_BUILD_REV),worktree)"
