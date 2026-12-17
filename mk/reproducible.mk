.PHONY: check-reproducible-build check-reproducible-build-control

check-reproducible-build:
	@python3 tests/infra/check_reproducible_build.py

check-reproducible-build-control:
	@python3 tests/infra/check_reproducible_build_control.py
