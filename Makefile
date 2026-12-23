.PHONY: help setup install lock test lint format typecheck run clean site-dev site-build site-test

# Global variables
PYTHON := python3
VENV := .venv
VENV_PYTHON := $(VENV)/bin/python
UV := uv

help: ## Show this help menu
	@grep -E '^[a-zA-Z_-]+:.*?## .*$$' $(MAKEFILE_LIST) | sort | awk 'BEGIN {FS = ":.*?## "}; {printf "\033[36m%-15s\033[0m %s\n", $$1, $$2}'

setup: ## First-time setup: virtualenv, hash-locked deps (runtime + dev), pre-commit hook
	@echo "=> Creating Python virtual environment..."
	$(PYTHON) -m venv $(VENV)
	$(VENV_PYTHON) -m pip install --upgrade pip
	$(MAKE) install
	@echo "=> Installing pre-commit hooks..."
	$(VENV_PYTHON) -m pre_commit install
	@echo "\n✅ Setup complete! Activate the environment using: source .venv/bin/activate (or .venv\\Scripts\\activate on Windows)"

install: ## Install hash-locked runtime + dev dependencies into .venv
	$(VENV_PYTHON) -m pip install --require-hashes -r requirements.txt -r requirements-dev.txt
	$(VENV_PYTHON) -m pip install -e . --no-deps

lock: ## Regenerate requirements*.txt from pyproject.toml (needs uv)
	$(UV) pip compile pyproject.toml --generate-hashes --python-version 3.11 --universal -o requirements.txt
	$(UV) pip compile pyproject.toml --extra dev -c requirements.txt --generate-hashes --python-version 3.11 --universal -o requirements-dev.txt

test: ## Run the pytest test suite (coverage floor enforced via pyproject)
	$(VENV_PYTHON) -m pytest tests/

lint: ## Run ruff and all pre-commit checks on all files
	$(VENV_PYTHON) -m ruff check
	$(VENV_PYTHON) -m pre_commit run --all-files

format: ## Apply ruff's safe autofixes (import sorting, pyupgrade, etc.)
	$(VENV_PYTHON) -m ruff check --fix

typecheck: ## Run mypy (non-strict) over scripts/
	$(VENV_PYTHON) -m mypy

run: ## Run the scraper locally (writes to $$NGJ_OUTPUT_DIR, default site/public)
	cd scripts && ../$(VENV_PYTHON) update_jobs.py

site-dev: ## Start the site dev server (site/)
	cd site && npm run dev

site-build: ## Build the site (site/dist)
	cd site && npm ci && npm run build

site-test: ## Run the site test suite
	cd site && npm test

clean: ## Remove virtualenv, caches, and build artifacts
	rm -rf $(VENV)
	rm -rf .pytest_cache .ruff_cache .mypy_cache
	rm -rf .coverage coverage.xml htmlcov *.egg-info
	rm -rf site/dist
	find . -name __pycache__ -type d -not -path './.git/*' -prune -exec rm -rf {} +
	@echo "Cleaned up all temporary files."

.PHONY: rust-test rust-ci rust-web rust-browser rust-parity rust-verify rust-release rust-providers
RUST_DATA ?= site/test/fixtures
NGJ_VERIFY = cargo run --locked --release --manifest-path rust/Cargo.toml --bin ngj -- verify

rust-test: ## Check the native Rust port without running the scraper
	cd rust && cargo fmt --check
	cd rust && cargo clippy --locked --all-targets -- -D warnings
	cd rust && cargo test --locked --all-targets

rust-ci: rust-test rust-web ## Check native code, browser results and fixture pages
	cd rust && cargo build --locked --bin ngj
	node rust/site-assets.mjs
	node rust/compare-seo.mjs site/test/fixtures --debug

rust-browser: ## Exercise the hybrid build on loopback with the installed Chromium browser
	cd site && NGJ_RUST_PREVIEW=1 NGJ_RUST_WASM=hybrid npm run test:e2e

rust-providers: ## Compare selected live public responses in both languages without writing a dataset
	cd rust && cargo build --locked --release --example board
	PYTHONPATH=scripts $(VENV_PYTHON) rust/reference.py --live \
		lever:Palantir greenhouse:Affirm ashby:OpenAI smartrecruiters:Afficiency \
		workable:Credence rippling:Reserv adp:Arcarithm 'paylocity:Concept Solutions' \
		'ukg:Aeroflow Health' workday:Adobe 'oracle_hcm:American Express' 'google:*' \
		'successfactors:Advanced Energy' icims:AMD icims:Berkley

rust-web: ## Run the browser bindings against the JavaScript reference
	cd rust && cargo build --locked --release --lib --target wasm32-unknown-unknown
	cd rust && wasm-bindgen --target web --out-dir target/web target/wasm32-unknown-unknown/release/ngj_core.wasm
	node rust/compare.mjs "$(RUST_DATA)/corpus-index.json"
	node rust/compare-geo.mjs "$(RUST_DATA)/corpus-index.json"
	node rust/compare-explore.mjs "$(RUST_DATA)/corpus-index.json"
	node rust/compare-hiring.mjs "$(RUST_DATA)"

rust-release: RUST_DATA = site/public
rust-release: ## Build the hybrid site in a new RUST_DIST directory and verify it before upload
	@test -n "$(RUST_DIST)" || { echo "Set RUST_DIST to a new directory"; exit 1; }
	$(VENV_PYTHON) scripts/check_integrity.py "$(RUST_DATA)"
	$(NGJ_VERIFY) "$(RUST_DATA)"
	NGJ_RUST_WASM=hybrid node site/scripts/build-rust.mjs "$(RUST_DATA)" --out "$(RUST_DIST)"
	$(MAKE) rust-verify RUST_DIST="$(RUST_DIST)" VENV_PYTHON="$(VENV_PYTHON)"

rust-verify: ## Verify a complete staged hybrid site in place (set RUST_DIST to the built directory)
	@test -n "$(RUST_DIST)" || { echo "Set RUST_DIST to a completed build directory"; exit 1; }
	$(VENV_PYTHON) scripts/check_integrity.py "$(RUST_DIST)"
	$(NGJ_VERIFY) "$(RUST_DIST)"
	PYTHONPATH=scripts $(VENV_PYTHON) rust/reference.py --readme "$(RUST_DIST)/jobs.json"
	node rust/compare-seo.mjs "$(RUST_DIST)" --built --hybrid

rust-parity: rust-test rust-web ## Compare native and Wasm results (set RUST_DATA=site/public for a cached snapshot)
	cd rust && cargo build --locked --release --bin ngj --examples
	PYTHONPATH=scripts $(VENV_PYTHON) rust/reference.py "$(RUST_DATA)"
	node rust/site-assets.mjs
	node rust/compare-seo.mjs "$(RUST_DATA)"
