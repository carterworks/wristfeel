INDIRECT_SURFACE_RAMCODE := $(BUILD)/gen/ramcode_ff9000.bin
INDIRECT_SURFACE_ARGS = --rom $(ROM) --db db \
  --segment FF9000:$(INDIRECT_SURFACE_RAMCODE):ff9000 \
  --stored tests/indirect_surface/surface.txt

INDIRECT_SURFACE_PARTS := low mid high top

.PHONY: check-indirect-surface $(addprefix check-indirect-surface-,$(INDIRECT_SURFACE_PARTS)) indirect-surface-report

check-indirect-surface: $(ROM) $(INDIRECT_SURFACE_RAMCODE)
	@python3 tests/indirect_surface/selftest.py $(INDIRECT_SURFACE_ARGS)
	@python3 tools/indirect_surface.py check $(INDIRECT_SURFACE_ARGS)

define INDIRECT_SURFACE_PART_RULE
check-indirect-surface-$(1): $(ROM) $(INDIRECT_SURFACE_RAMCODE)
	@python3 tests/indirect_surface/check_part.py $(INDIRECT_SURFACE_ARGS) --part $(1)
endef
$(foreach part,$(INDIRECT_SURFACE_PARTS),$(eval $(call INDIRECT_SURFACE_PART_RULE,$(part))))

indirect-surface-report: $(ROM) $(INDIRECT_SURFACE_RAMCODE)
	@python3 tools/indirect_surface.py report $(INDIRECT_SURFACE_ARGS)
