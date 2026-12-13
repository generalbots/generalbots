"""Fresh Linux installer UAT. Run only on a disposable local stack."""
import hashlib
import json
import os
from pathlib import Path
import secrets
import subprocess
import sys
import tomllib
from urllib.request import Request, urlopen

stack = Path(os.environ["BOTSERVER_STACK_PATH"])
cache = Path(os.environ["BOTSERVER_INSTALLERS_PATH"])
required = {"vault", "tables", "cache", "drive", "vector_db", "directory"}


def stage():
    packages = tomllib.loads(Path("botserver/3rdparty.toml").read_text())["components"]
    for name in sorted((required - {"vault"}) | {"openbao", "mc"}):
        package = packages[name]
        path = cache / package["filename"]
        if not path.exists():
            subprocess.run(["curl", "-fsSL", "--retry", "3", package["url"], "-o", path], check=True)
        with path.open("rb") as file:
            if hashlib.file_digest(file, "sha256").hexdigest() != package["sha256"]:
                raise RuntimeError(f"Checksum mismatch for {name}")


def provision():
    ready = set()
    with (stack / "installer.log").open("w") as log:
        with subprocess.Popen(["target/debug/botserver", "--provision-stack"],
                              stdout=subprocess.PIPE, stderr=log, text=True) as process:
            for line in process.stdout:
                if line.startswith("GBWIZARD:"):
                    event = json.loads(line.removeprefix("GBWIZARD:"))
                    print(event["id"], event["state"], flush=True)
                    if event["state"] == "ready":
                        ready.add(event["id"])
            if process.wait() or required - ready:
                raise RuntimeError(f"Missing services: {sorted(required - ready)}")
    ca = stack / "conf/drive/certs/CAs/ca.crt"
    scheme = "https" if ca.exists() else "http"
    tls = ["--cacert", ca] if ca.exists() else []
    subprocess.run(["curl", "-fsS", "-m", "5", *tls,
                    f"{scheme}://127.0.0.1:9100/otterio/health/live"], check=True)


def verify_logins():
    token = (stack / "conf/directory/admin-pat.txt").read_text().strip()

    def post(path, body):
        request = Request("http://localhost:8300/v2/" + path, json.dumps(body).encode(),
                          {"Content-Type": "application/json", "Authorization": "Bearer " + token})
        with urlopen(request, timeout=15) as response:
            print(path, response.status, flush=True)
            return json.load(response)

    users, sessions = set(), set()
    for name in ("user1", "user2"):
        password = secrets.token_urlsafe(24) + "Aa1!"
        user = post("users/human", {
            "username": name, "profile": {"givenName": "UAT", "familyName": name},
            "email": {"email": name + "@example.test", "isVerified": True},
            "password": {"password": password, "changeRequired": False},
        })
        users.add(user["userId"])
        session = post("sessions", {"checks": {
            "user": {"userId": user["userId"]}, "password": {"password": password},
        }})
        sessions.add(session["sessionId"])
    if len(users) != 2 or len(sessions) != 2 or not all(users | sessions):
        raise RuntimeError("Expected two users and distinct sessions")
    print("PASS: two authenticated Directory users")


if __name__ == "__main__":
    if sys.argv[1:] == ["--verify-logins"]:
        verify_logins()
        sys.exit(0)
    if (stack / "bin").exists() or (stack / "data").exists():
        raise SystemExit("Requires an unused stack directory")
    stage()
    provision()
    verify_logins()
