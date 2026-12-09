VERIFY_GEN := $(BUILD)/verify/gen

.PHONY: check-verify-tree check-sync-lists

check-verify-tree: $(TRANSLATE_STAMP)
	@python3 tests/verify/check_tree.py --game $(BUILD)/gen --verify $(VERIFY_GEN) \
	  --hooks tests/verify/record_hooks.c

check-sync-lists:
	@python3 tests/verify/test_deferral.py
	@python3 tests/verify/test_sync.py
