ORACLE ?= $(BUILD)/oracle

REF_RUNS := $(patsubst movies/%.txt,$(BUILD)/ref/%/hashes.txt,$(wildcard movies/*.txt))

$(BUILD)/ref/%/hashes.txt: movies/%.txt $(ORACLE)/refemu
	@mkdir -p $(BUILD)/ref
	@frames=$$(awk '/^# frames:/ { print $$3; exit }' $<); \
	if [ -z "$$frames" ]; then frames=3000; fi; \
	$(ORACLE)/refemu --rom $(ROM) --out $(BUILD)/ref/$* --movie $< --frames $$frames --frame-every 60 --state-every 300 --coverage

.PHONY: ref
ref: $(REF_RUNS)
