.PHONY: check-db
check-db:
	python3 tests/test_db.py
	python3 tools/db.py check
