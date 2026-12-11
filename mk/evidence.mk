EVIDENCE_OUT ?= $(CURDIR)/local/evidence
EVIDENCE_MOVIES ?= idle level1 round1_long user_round1_clear
EVIDENCE_WAV ?= 1

.PHONY: evidence
evidence: $(ROM) $(BUILD)/ristar-headless $(BUILD)/oracle/refemu
	@python3 tools/evidence.py --game "$(BUILD)/ristar-headless" --reference "$(BUILD)/oracle/refemu" --rom "$(ROM)" \
	  --out "$(EVIDENCE_OUT)" --work "$(CURDIR)/$(BUILD)/work/evidence" \
	  $(foreach movie,$(EVIDENCE_MOVIES),--movie $(movie)) $(if $(filter 0,$(EVIDENCE_WAV)),--no-wav)
