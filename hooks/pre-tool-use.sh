#!/usr/bin/env bash
# PreToolUse hook for Claude Code — refuses destructive shell commands.
#
# Claude Code runs this before every Bash tool call, passing the tool input as
# JSON on stdin (`{"tool_name":"Bash","tool_input":{"command":"…"}}`). A
# non-zero exit aborts the call and shows the reason to the agent.
#
# Design:
#   * deny-list of patterns that erase data, rewrite history or pipe the
#     filesystem into a shell — the classes that cost work when run by mistake;
#   * allow-list of the exact same words used safely (e.g. `rm -rf target/`,
#     `git push --force-with-lease`) is impossible to express safely, so the
#     hook matches only the dangerous *shape*, not the word;
#   * fail closed on unparsable input: a hook that cannot read the command
#     must not silently allow it.
#
# Exit codes: 0 allow, 2 block (Claude Code shows stderr and skips the call).

set -euo pipefail

payload=$(cat)

if ! command -v python3 >/dev/null 2>&1; then
  echo "pre-tool-use: python3 is required to inspect the command" >&2
  exit 2
fi

python3 - "$payload" <<'PY'
import json
import re
import sys

raw = sys.argv[1] if len(sys.argv) > 1 else ""

try:
    payload = json.loads(raw) if raw.strip() else {}
except json.JSONDecodeError:
    # Fail closed: an unreadable payload could hide any command.
    sys.stderr.write("pre-tool-use: cannot parse the tool input; refusing the call\n")
    raise SystemExit(2)

if not isinstance(payload, dict) or payload.get("tool_name") != "Bash":
    raise SystemExit(0)

tool_input = payload.get("tool_input")
if not isinstance(tool_input, dict):
    sys.stderr.write("pre-tool-use: missing tool_input; refusing the call\n")
    raise SystemExit(2)

command = tool_input.get("command")
if not isinstance(command, str):
    sys.stderr.write("pre-tool-use: missing command; refusing the call\n")
    raise SystemExit(2)

# Normalise so spacing and quoting cannot slip a pattern through.
flat = re.sub(r"\s+", " ", command).strip().lower()

RULES = [
    (r"\brm\s+(-[a-z]*\s+)*-?[a-z]*r[a-z]*f|\brm\s+(-[a-z]*\s+)*-?[a-z]*f[a-z]*r",
     "rm -rf (recursive force delete)"),
    (r"\brm\s+(-[a-z]*\s+)*-[a-z]*r\b.*\s(/|~|\$home|/\*)(\s|$)",
     "recursive delete of an absolute or home path"),
    (r"\bmkfs(\.[a-z0-9]+)?\s", "mkfs (formats a filesystem)"),
    (r"\bdd\b[^|;]*\bof\s*=\s*/dev/", "dd writing to a device"),
    (r">\s*/dev/(sd|nvme|hd)", "redirect into a block device"),
    (r":\(\)\s*\{\s*:\s*\|\s*:\s*&\s*\}\s*;\s*:", "fork bomb"),
    (r"\bchmod\s+(-[a-z]+\s+)*-r\s+777\s+/\s*($|;|\|)", "chmod -R 777 /"),
    (r"\bchown\s+(-[a-z]+\s+)*-r\s+[^ ]+\s+/\s*($|;|\|)", "chown -R on /"),
    (r"\bgit\s+push\b[^|;]*(\s--force\b|\s-f\b)(?!-with-lease)", "git push --force without --force-with-lease"),
    (r"\bgit\s+reset\s+--hard\b", "git reset --hard (discards uncommitted work)"),
    (r"\bgit\s+clean\s+-[a-z]*[dfx]", "git clean -d/-f/-x (deletes untracked files)"),
    (r"\bgit\s+checkout\s+--\s+\.", "git checkout -- . (discards working-tree edits)"),
    (r"\bgit\s+branch\s+-d\b", "git branch -d (deletes a branch)"),
    (r"\b(shutdown|reboot|halt|poweroff)\b", "shutdown/reboot"),
    (r"\bkill(all)?\s+-9\s+-1\b", "kill -9 -1 (kills every process)"),
    (r"\b(curl|wget)\b[^|;]*\|\s*(sudo\s+)?(ba)?sh\b", "piping a download into a shell"),
    (r"\btruncate\s+-s\s*0\s+/", "truncating a system file"),
    (r"\bincus\s+delete\b[^|;]*--force", "incus delete --force (destroys a container)"),
    (r"\bdrop\s+database\b", "DROP DATABASE"),
    (r"\bdelete\s+from\s+\w+\s*(;|$)", "DELETE FROM without a WHERE clause"),
]

for pattern, label in RULES:
    if re.search(pattern, flat):
        sys.stderr.write(
            "pre-tool-use: blocked destructive command (%s).\n"
            "If this is intentional, run it yourself in a terminal.\n" % label
        )
        raise SystemExit(2)

raise SystemExit(0)
PY
