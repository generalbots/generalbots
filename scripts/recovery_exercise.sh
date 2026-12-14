#!/usr/bin/env bash
# End-to-end recovery exercise checks against approved objectives (#3586).
#
# The Python checker owns the schema and the measurements; this wrapper is the
# operator entry point that also works from a checkout without the repo's
# Python path configuration.
#
# Usage:
#   scripts/recovery_exercise.sh --self-test
#   scripts/recovery_exercise.sh --template objectives > /tmp/recovery-objectives.json
#   scripts/recovery_exercise.sh --template exercise > /tmp/recovery-exercise.json
#   scripts/recovery_exercise.sh --objectives /tmp/recovery-objectives.json
#   scripts/recovery_exercise.sh --objectives /tmp/recovery-objectives.json \
#       --exercise /tmp/recovery-exercise.json --report /tmp/recovery-exercise.md
#
# Exit codes match the Python checker: 0 pass, 1 finding/missed objective,
# 2 unusable input.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

if ! command -v python3 >/dev/null 2>&1; then
  echo "error: python3 is required" >&2
  exit 2
fi

exec python3 "$here/recovery_exercise.py" "$@"
