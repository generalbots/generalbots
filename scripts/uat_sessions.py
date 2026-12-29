"""Inspect or stop only this checkout's local UAT launchers on Linux."""
import os
from pathlib import Path
import select
import signal
import sys

ROOT = Path(__file__).resolve().parents[1]
LAUNCHER = ROOT / "scripts/local-uat.sh"
CACHE = (Path.home() / ".cache/vibe/tmp").resolve()


def arguments(proc):
    return (proc / "cmdline").read_bytes().decode(errors="replace").split("\0")[:-1]


def profiles(proc):
    """Only read debugger ports from the launcher's own children."""
    for child in Path("/proc").glob("[0-9]*"):
        try:
            if child.stat().st_uid != os.getuid():
                continue
            status = (child / "status").read_text().splitlines()
            if not any(line.split() == ["PPid:", proc.name] for line in status):
                continue
            args = arguments(child)
            for arg in args:
                if not arg.startswith(("--storage-dir=", "--user-data-dir=")):
                    continue
                profile = Path(arg.split("=", 1)[1]).resolve()
                if (profile.parent.parent != CACHE or not profile.parent.name.startswith("gb-browsers.")
                        or profile.name not in ("alice", "bob")):
                    continue
                lines = (profile / "DevToolsActivePort").read_text().splitlines()
                if lines and lines[0].isdecimal():
                    print(f"{profile.name} CDP http://localhost:{int(lines[0])}")
        except OSError:
            continue


def control(stop):
    count = 0
    for proc in Path("/proc").glob("[0-9]*"):
        if not proc.name.isdecimal() or int(proc.name) == os.getppid():
            continue
        try:
            if proc.stat().st_uid != os.getuid() or (proc / "comm").read_text().strip() != "bash":
                continue
            fd = os.pidfd_open(int(proc.name))
        except OSError:
            continue
        try:
            args = arguments(proc)
            if (len(args) != 3 or args[2] != "--cdp"
                    or (proc / "cwd").resolve() != ROOT
                    or (ROOT / args[1]).resolve() != LAUNCHER):
                continue
            count += 1
            if not stop:
                profiles(proc)
                continue
            # Signal the supervisor via a stable kernel handle. Its EXIT trap
            # cleans up only its own profiles and child browsers.
            signal.pidfd_send_signal(fd, signal.SIGTERM)
            poll = select.poll()
            poll.register(fd, select.POLLIN)
            if not poll.poll(30000):
                raise SystemExit("UAT cleanup still pending. Run --status before retrying.")
        except PermissionError:
            raise SystemExit("Cannot verify the UAT launcher. Run from the same user and process namespace.")
        except (FileNotFoundError, ProcessLookupError):
            continue
        finally:
            os.close(fd)
    if stop:
        print(f"Stopped {count} local UAT launcher(s)")
    elif count:
        print(f"Active local UAT launchers: {count}")
    else:
        print("No local CDP session is running")


if __name__ == "__main__":
    if sys.argv[1:] not in (["--status"], ["--stop"]):
        raise SystemExit("Expected --status or --stop")
    control(sys.argv[1] == "--stop")
