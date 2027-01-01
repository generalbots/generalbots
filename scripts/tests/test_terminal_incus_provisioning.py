#!/usr/bin/env python3
"""Offline tests for Terminal/Agent Mode Incus provisioning in the bot container.

No real Incus, apt-get, network, root or production host is touched. The
provisioning script is exercised against a temporary PATH with fake `incus`
and `apt-get`, and the deploy/installer/source wiring is checked statically.
Run: python3 scripts/tests/test_terminal_incus_provisioning.py
"""
import os
import socket
import stat
import subprocess
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
PROVISION = ROOT / "scripts" / "provision-bot-incus-client.sh"
INSTALL = ROOT / "scripts" / "install-server-bundle.sh"
WORKFLOW = ROOT / ".github" / "workflows" / "srv1-bot-deploy.yml"
RUNBOOK = ROOT / "ops" / "runbooks" / "runbook-terminal-incus-provisioning.md"


def make_tmpdir():
    base = Path.home() / ".cache" / "vibe" / "tmp"
    base.mkdir(parents=True, exist_ok=True)
    return tempfile.TemporaryDirectory(prefix="gb-terminal-incus-", dir=str(base))


def write_exec(path: Path, body: str) -> None:
    path.write_text(body, encoding="utf-8")
    path.chmod(path.stat().st_mode | stat.S_IXUSR | stat.S_IXGRP | stat.S_IXOTH)


FAKE_INCUS = """#!/bin/sh
case "$1" in
  version)
    if [ "${FAKE_INCUS_FAIL:-0}" = "1" ]; then
      echo "Error: You don't have the needed permissions to talk to the incus daemon" >&2
      exit 1
    fi
    echo "Client version: test"
    echo "Server version: test"
    exit 0
    ;;
  list)
    [ "${FAKE_INCUS_FAIL:-0}" = "1" ] && exit 1
    echo "existing-vm"
    exit 0
    ;;
  *) exit 0 ;;
esac
"""


class ProvisioningScriptTests(unittest.TestCase):
    def setUp(self):
        self._tmp = make_tmpdir()
        self.tmp = Path(self._tmp.name)
        self.bindir = self.tmp / "bin"
        self.bindir.mkdir()
        self.apt_log = self.tmp / "apt.log"
        write_exec(
            self.bindir / "apt-get",
            "#!/bin/sh\n"
            f"echo \"$*\" >> {self.apt_log}\n"
            "if [ \"$1\" = \"install\" ]; then\n"
            f"  cp {self.tmp / 'incus.seed'} {self.bindir / 'incus'}\n"
            f"  chmod +x {self.bindir / 'incus'}\n"
            "fi\n"
            "exit 0\n",
        )
        self.incus_seed = self.tmp / "incus.seed"
        write_exec(self.incus_seed, FAKE_INCUS)
        self.sock = self.tmp / "incus.sock"
        self._sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self._sock.bind(str(self.sock))
        self._sock.listen(1)

    def tearDown(self):
        self._sock.close()
        self._tmp.cleanup()

    def run_script(self, extra_env=None):
        env = dict(os.environ)
        env["PATH"] = f"{self.bindir}:/usr/bin:/bin"
        env["INCUS_SOCKET"] = str(self.sock)
        env.pop("FAKE_INCUS_FAIL", None)
        if extra_env:
            env.update(extra_env)
        return subprocess.run(
            ["bash", str(PROVISION)],
            cwd=str(ROOT),
            env=env,
            text=True,
            capture_output=True,
            timeout=30,
        )

    def test_installs_client_when_missing_and_verifies_socket(self):
        result = self.run_script()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertTrue((self.bindir / "incus").is_file())
        self.assertIn("incus-client", self.apt_log.read_text(encoding="utf-8"))
        self.assertIn("Terminal runtime ready", result.stdout)

    def test_existing_client_is_reused_without_apt(self):
        write_exec(self.bindir / "incus", FAKE_INCUS)
        result = self.run_script()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertFalse(self.apt_log.exists())

    def test_missing_socket_fails_with_actionable_message(self):
        write_exec(self.bindir / "incus", FAKE_INCUS)
        missing = self.tmp / "missing.sock"
        result = self.run_script({"INCUS_SOCKET": str(missing)})
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("socket proxy is missing", result.stderr)
        self.assertFalse(self.apt_log.exists())

    def test_unreachable_daemon_fails_with_actionable_message(self):
        write_exec(self.bindir / "incus", FAKE_INCUS)
        result = self.run_script({"FAKE_INCUS_FAIL": "1"})
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("cannot reach the host daemon", result.stderr)
        self.assertIn("permissions", result.stderr)


class DeployWiringTests(unittest.TestCase):
    def setUp(self):
        self.install = INSTALL.read_text(encoding="utf-8")
        self.workflow = WORKFLOW.read_text(encoding="utf-8")
        self.provision = PROVISION.read_text(encoding="utf-8")
        self.runbook = RUNBOOK.read_text(encoding="utf-8")

    def test_installer_sets_incus_socket_on_botserver_dropin(self):
        self.assertIn("Environment=INCUS_SOCKET=/tmp/incus.sock", self.install)
        self.assertIn("botserver.service.d", self.install)
        self.assertIn("ExecStart=$bin/botgateway --noconsole --local-services", self.install)

    def test_workflow_runs_provisioning_before_install_and_verifies(self):
        self.assertIn(
            "scripts/provision-bot-incus-client.sh",
            self.workflow,
            "workflow must classify and push the provisioning script",
        )
        self.assertIn('cat > $remote/provision.sh', self.workflow)
        self.assertLess(
            self.workflow.index('run bash "$path/provision.sh"'),
            self.workflow.index('run bash "$path/install.sh"'),
            "provisioning must run before the bundle swap",
        )
        self.assertIn("profile device show default", self.workflow)
        self.assertIn("incus-sock", self.workflow)
        self.assertIn("INCUS_SOCKET=/tmp/incus.sock", self.workflow)
        self.assertIn("systemctl show -p Environment botserver", self.workflow)

    def test_provisioning_script_is_idempotent_and_socket_scoped(self):
        self.assertIn("command -v incus", self.provision)
        self.assertIn("--no-install-recommends incus-client", self.provision)
        self.assertIn('[ ! -S "$socket" ]', self.provision)
        self.assertIn('INCUS_SOCKET="$socket" incus version', self.provision)
        self.assertIn('INCUS_SOCKET="$socket" incus list', self.provision)
        self.assertNotIn("incus exec bot -- bash", self.provision)

    def test_terminal_and_botagent_propagate_incus_socket(self):
        socket_mod = (
            ROOT / "botlib" / "src" / "security" / "incus_socket.rs"
        ).read_text(encoding="utf-8")
        guard = (
            ROOT / "botlib" / "src" / "security" / "command_guard.rs"
        ).read_text(encoding="utf-8")
        session = (
            ROOT / "botserver" / "src" / "api" / "terminal" / "session.rs"
        ).read_text(encoding="utf-8")
        native_terminal = (
            ROOT / "botserver" / "src" / "core" / "bot" / "pipeline"
            / "native_tools" / "terminal.rs"
        ).read_text(encoding="utf-8")
        create = (
            ROOT / "botserver" / "src" / "api" / "terminal" / "routes"
            / "create.rs"
        ).read_text(encoding="utf-8")
        self.assertIn("INCUS_SOCKET", socket_mod)
        self.assertIn("apply_incus_socket_env", guard)
        self.assertIn("botlib::security::incus_socket_env()", session)
        self.assertIn("builder.env(\"INCUS_SOCKET\", socket)", native_terminal)
        # The web terminal still refuses a container-less host PTY.
        self.assertIn("container-less session spawns a PTY on the botserver host", create)
        self.assertIn("refuse anything else outright", create)

    def test_runbook_is_linked_and_documents_verification(self):
        readme = (ROOT / "ops" / "runbooks" / "README.md").read_text(encoding="utf-8")
        self.assertIn("runbook-terminal-incus-provisioning.md", readme)
        self.assertIn("INCUS_SOCKET=/tmp/incus.sock", self.runbook)
        self.assertIn("agent_runtime_state", self.runbook)
        self.assertIn("incus-sock", self.runbook)
        self.assertIn("incus-client", self.runbook)
        self.assertIn("never the host", self.runbook.lower())


if __name__ == "__main__":
    unittest.main(verbosity=2)
