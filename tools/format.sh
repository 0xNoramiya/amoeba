#!/bin/bash
# SPDX-License-Identifier: Apache-2.0
# Formats all code in this repository, or with --check only reports what is not formatted. The versions are fixed,
# because other versions format differently. uvx (part of uv) and npx download the formatters on first use.
set -euo pipefail
cd "$(dirname "$0")/.."
check=${1:-}
files() { git ls-files -- "$@" ':!docs/evidence/m[0-9]' ':!docs/evidence/m[0-3]*' ':!docs/evidence/m4[0-2]'; }
mapfile -t python < <(files '*.py')
mapfile -t c < <(files '*.c' '*.h')
mapfile -t shell < <(files '*.sh')
mapfile -t web < <(files '*.js' '*.mjs' '*.ts' '*.css' 'demo/*.html' 'site/*.html')
if [ "$check" = --check ]; then
	ruff=--check clang='--dry-run -Werror' shfmt=-d prettier=--check
	cargo fmt --all --check
else
	ruff='' clang=-i shfmt=-w prettier=--write
	cargo fmt --all
fi
uvx ruff@0.14.10 format -q $ruff "${python[@]}"
uvx clang-format@21.1.8 $clang "${c[@]}"
uvx --from shfmt-py==3.12.0.2 shfmt $shfmt "${shell[@]}"
npx --yes prettier@3.10.3 --log-level warn $prettier "${web[@]}"
