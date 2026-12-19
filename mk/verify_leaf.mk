.PHONY: verify-leaf verify-leaf-eligible verify-leaf-lumps check-verify-leaf \
  check-verify-leaf-cases check-verify-leaf-mutants

VERIFY_SEED_ARG = $(if $(VERIFY_SEED),--seed $(VERIFY_SEED),$(if $(filter command line,$(origin SEED)),$(if $(SEED),--seed $(SEED))))

# CANDIDATE=<dir> verifies a directory holding fn_<FN>.c, meta.txt and an
# optional states.txt; SOURCE=<file> verifies one file anywhere, with META= or
# SYNC= and STATES_FILE= (defaults: candidates/fn_<FN>/ when it exists).
verify-leaf: $(ROM) $(LIVENESS_TABLE)
	@python3 tools/verify_leaf.py verify --fn "$(FN)" \
	  $(if $(STATES),--states $(STATES)) \
	  $(VERIFY_SEED_ARG) \
	  $(if $(CANDIDATE),--candidate "$(CANDIDATE)") \
	  $(if $(SOURCE),--source "$(SOURCE)") \
	  $(if $(META),--meta "$(META)") \
	  $(if $(filter command line,$(origin SYNC)),--sync "$(SYNC)") \
	  $(if $(STATES_FILE),--states-file "$(STATES_FILE)") \
	  $(if $(LABEL),--label "$(LABEL)") \
	  $(if $(LIVE),--live)

verify-leaf-eligible: $(ROM)
	@python3 tools/verify_leaf.py eligible \
	  $(if $(LIMIT),--limit $(LIMIT)) \
	  $(if $(SUBSYSTEM),--subsystem "$(SUBSYSTEM)") \
	  $(if $(FROM),--rank-from $(FROM)) \
	  $(if $(TO),--rank-to $(TO)) \
	  $(if $(TIER),--tier $(TIER)) $(if $(MAX_INSNS),--max-insns $(MAX_INSNS)) \
	  $(if $(MAX_SYNC),--max-sync $(MAX_SYNC)) \
	  $(if $(MAX_LOOPS),--max-loops $(MAX_LOOPS)) \
	  $(if $(MAX_BASES),--max-bases $(MAX_BASES)) \
	  $(if $(EXECUTED),--executed) $(if $(NO_STUBS),--no-stubs)

verify-leaf-lumps: $(ROM)
	@python3 tools/verify_leaf.py lumps --fn "$(FN)" \
	  $(if $(SYNC),--sync "$(SYNC)") \
	  $(if $(LABEL),--label "$(LABEL)")

check-verify-leaf: $(ROM) $(LIVENESS_TABLE)
	@python3 tests/verify/check_verify_leaf_jobs.py $(if $(ONLY),--only "$(ONLY)")

# The two halves of check-verify-leaf, one per suite (AGENTS rule 17).
check-verify-leaf-cases check-verify-leaf-mutants: $(ROM) $(LIVENESS_TABLE)
	@python3 tests/verify/check_verify_leaf_jobs.py --area $(patsubst check-verify-leaf-%,%,$@) \
	  $(if $(ONLY),--only "$(ONLY)")
