.PHONY: check-landing-gate-rom g5-scan

check-landing-gate-rom:
	python3 tests/landing_gate/rom_data_selftest.py

g5-scan:
	python3 tools/landing_rules/rom_data.py scan --repo . --base "$(BASE)" --tip "$(TIP)"
