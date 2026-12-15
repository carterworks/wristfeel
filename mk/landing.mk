.PHONY: landing-gate check-landing-gate land

landing-gate:
	python3 tools/landing_gate.py --repo . --base "$(BASE)" --tip "$(TIP)" --manifest "$(MANIFEST)" --manifest-sha256 "$(MANIFEST_SHA256)"

land:
	python3 tools/landing_gate.py land --repo . --main "$(MAIN)" --base "$(BASE)" --tip "$(TIP)" --manifest "$(MANIFEST)" --manifest-sha256 "$(MANIFEST_SHA256)"

check-landing-gate:
	python3 tests/landing_gate/selftest.py
