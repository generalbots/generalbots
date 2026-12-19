#!/usr/bin/env bash
# Prepare the reviewed CPU-only BotModels test profile (#4168).
# Usage: bash botmodels/scripts/prepare_test_env.sh [VENV_DIR]
# This creates a test-only virtual environment; it never installs checkpoints.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
venv="${1:-$root/botmodels/.venv-test}"
python="${BOTMODELS_TEST_PYTHON:-python3}"

check_python_312() {
  local interpreter="$1"
  local version
  version="$("$interpreter" -c 'import sys; print("%d.%d" % sys.version_info[:2])')"
  if [ "$version" != "3.12" ]; then
    echo "error: BotModels test profile requires CPython 3.12, got $version from $interpreter" >&2
    exit 2
  fi
}

check_python_312 "$python"

if [ ! -x "$venv/bin/python" ]; then
  "$python" -m venv "$venv"
fi
check_python_312 "$venv/bin/python"

"$venv/bin/python" -m pip install \
  --disable-pip-version-check \
  --no-cache-dir \
  --requirement "$root/botmodels/requirements-test.txt"

# Fail early if the reviewed imports cannot be resolved in the CPU profile.
"$venv/bin/python" -c 'import fastapi, httpx, numpy, PIL, pydantic, pytest, structlog, torch; assert not torch.cuda.is_available(), "CPU test profile unexpectedly exposes CUDA"; print("BotModels test profile ready: Python 3.12 CPU-only")'
