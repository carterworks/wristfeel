.PHONY: rom-scan-tree check-rom-scan-tree

rom-scan-tree:
	python3 tools/rom_scan_tree.py --repo . --rev HEAD

check-rom-scan-tree:
	python3 tests/rom_scan_tree/selftest.py
