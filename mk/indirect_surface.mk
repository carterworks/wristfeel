INDIRECT_SURFACE_RAMCODE := $(BUILD)/gen/ramcode_ff9000.bin
INDIRECT_SURFACE_ARGS = --rom $(ROM) --db db \
  --segment FF9000:$(INDIRECT_SURFACE_RAMCODE):ff9000 \
  --stored tests/indirect_surface/surface.txt

.PHONY: check-indirect-surface indirect-surface-report

check-indirect-surface: $(ROM) $(INDIRECT_SURFACE_RAMCODE)
	@python3 tests/indirect_surface/selftest.py $(INDIRECT_SURFACE_ARGS)
	@python3 tools/indirect_surface.py check $(INDIRECT_SURFACE_ARGS)

indirect-surface-report: $(ROM) $(INDIRECT_SURFACE_RAMCODE)
	@python3 tools/indirect_surface.py report $(INDIRECT_SURFACE_ARGS)
