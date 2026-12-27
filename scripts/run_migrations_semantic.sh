#!/usr/bin/env bash
# Apply embedded migrations in the same numeric-component order as
# botserver/src/main_module/migrations.rs (semantic_migration_key).
#
# diesel CLI sorts migration directory names as strings, so 6.10.x runs before
# 6.5.x and fails on fresh databases. The runtime runner already sorts by
# numeric version components; CI must exercise the same order. Keep on-disk
# migration names stable (they are deployed identifiers) and apply one
# migration directory at a time in semantic order.
set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
migrations_dir="$repo_root/botserver/migrations"

mapfile -t ordered < <(python3 - "$migrations_dir" <<'PY'
import os, sys
root = sys.argv[1]

def key(name):
    if name == "6.0.2-01-core":
        return ((6, 0, 10, 1), name)
    version = name.split("-", 1)[0]
    parts = []
    for part in version.split("."):
        try:
            parts.append(int(part))
        except ValueError:
            parts.append(2**64 - 1)
    return (tuple(parts), name)

for name in sorted((n for n in os.listdir(root) if os.path.isdir(os.path.join(root, n))), key=key):
    print(name)
PY
)

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

for name in "${ordered[@]}"; do
  dir="$work/one"
  rm -rf "$dir"
  mkdir -p "$dir/migrations"
  printf '[migrations_directory]\ndir = "migrations"\n' > "$dir/diesel.toml"
  ln -s "$migrations_dir/$name" "$dir/migrations/$name"
  (cd "$dir" && diesel migration run >/dev/null)
done
echo "Applied ${#ordered[@]} migrations in semantic order"
