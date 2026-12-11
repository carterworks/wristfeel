LOCAL_KEPT_WORK := $(BUILD)/work/check-local-kept

.PHONY: check-local-kept
check-local-kept:
	@LOCAL_KEPT_BUILD_WORK=1 python3 tests/local/check_local_kept.py "$(CURDIR)" "$(CURDIR)/$(LOCAL_KEPT_WORK)"
