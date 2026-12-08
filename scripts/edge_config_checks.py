#!/usr/bin/env python3
"""Structural checks for the edge (HA) configuration fixtures (#3164).

Imported by `scripts/check_edge_configs.py`; not a standalone CLI. The checks
mirror the Rust guards in `botserver/crates/botcorepkg/src/edge_ha/`
(`caddy_validate.rs`, `zone.rs`, `meet.rs`) so a fixture that one side accepts
and the other rejects fails the gate instead of reaching a container.

`caddy validate` and `named-checkzone` are the authoritative parsers; they run
only when those binaries are installed.
"""

from __future__ import annotations

import ipaddress
import shutil
import subprocess
from pathlib import Path

ORIGIN = "example.org"
ADMIN_MATCHER = "@edge_ha_admin_blocked"
AUTH_MATCHER = "@edge_ha_auth_paths"
MEET_HTTP_PORT = 7880
# The chat host's two upstreams, and the paths that must reach botserver. The
# probe paths are named separately so a report can say why losing one hurts.
CHAT_MATCHER = "@gb_chat_botserver"
CHAT_VHOST_PATHS = ("/api/*", "/ws", "/ws/*", "/ready", "/health")
CHAT_VHOST_PROBE_PATHS = ("/ready", "/health")


def site_blocks(text: str) -> list[tuple[str, list[str]]]:
    """Top-level ``host {`` blocks of a Caddyfile, in file order."""
    lines = text.splitlines()
    sites: list[tuple[str, list[str]]] = []
    index = 0
    while index < len(lines):
        line = lines[index].rstrip()
        starts = (
            line.endswith("{")
            and not line.startswith(("\t", " ", "("))
            and line != "{"
        )
        if not starts:
            index += 1
            continue
        host = line.rstrip("{").strip()
        body: list[str] = []
        index += 1
        while index < len(lines) and lines[index] != "}":
            body.append(lines[index])
            index += 1
        sites.append((host, body))
        index += 1
    return sites


def upstream_tokens(line: str) -> list[str]:
    rest = line.strip()
    if not rest.startswith("reverse_proxy "):
        return []
    rest = rest[len("reverse_proxy ") :]
    rest = rest.split("{", 1)[0]
    return rest.split()


def chat_split_errors(host: str, body: list[str], proxies: list[str]) -> list[str]:
    """The chat host's split: a botserver matcher, a UI catch-all, two pools.

    Mirrors ``check_chat_split`` in
    ``botserver/crates/botcorepkg/src/edge_ha/caddy_validate.rs``. Only the chat
    host is allowed two ``reverse_proxy`` lines; ``/ready`` and ``/health`` must
    be on the botserver side or the public paths answer ``404`` from the UI.
    """
    errors: list[str] = []
    matcher = next(
        (line for line in body if line.strip().startswith(f"{CHAT_MATCHER} path ")),
        None,
    )
    if matcher is None:
        errors.append(f"{host} serves two upstreams but names no botserver matcher")
    else:
        declared = matcher.split("path ", 1)[1].split()
        for required in CHAT_VHOST_PATHS:
            if required not in declared:
                errors.append(f"{host} does not route {required} to botserver")
        if matcher.strip() != f"{CHAT_MATCHER} path {' '.join(CHAT_VHOST_PATHS)}":
            errors.append(f"{host} must publish the botserver matcher verbatim")
    if not any(line.strip() == f"handle {CHAT_MATCHER} {{" for line in body):
        errors.append(f"{host} has no `handle {CHAT_MATCHER} {{` for botserver")
    if not any(line.strip() == "handle {" for line in body):
        errors.append(f"{host} has no catch-all `handle {{` for the UI")
    if len(proxies) != 2:
        errors.append(
            f"{host} must carry two reverse_proxy lines (botserver + UI), "
            f"found {len(proxies)}"
        )
    else:
        sides = {
            tuple(sorted({token.rsplit(":", 1)[-1] for token in upstream_tokens(line)}))
            for line in proxies
        }
        if len(sides) == 1:
            errors.append(f"{host} sends both the API and the UI to the same upstream")
    return errors


def check_caddyfile(text: str) -> list[str]:
    errors: list[str] = []
    braces = text.replace("{uri}", "")
    if braces.count("{") != braces.count("}"):
        errors.append("unbalanced braces")
    if "\tadmin off\n" not in text:
        errors.append("global block must keep `admin off`")
    if "grace_period" not in text:
        errors.append("global block must set `grace_period`")

    sites = site_blocks(text)
    if not sites:
        errors.append("no site block rendered")
    login_host = next((host for host, _ in sites if host.startswith("login.")), None)

    for host, body in sites:
        joined = "\n".join(body)
        proxy_lines = [line for line in body if line.strip().startswith("reverse_proxy ")]
        if host.startswith("chat."):
            # The one host that serves two upstreams (#3162); every other site
            # keeps exactly one pool. Mirrors `check_chat_split` in
            # `caddy_validate.rs`.
            errors.extend(chat_split_errors(host, body, proxy_lines))
        elif len(proxy_lines) != 1:
            errors.append(f"{host} must have exactly one reverse_proxy")
        pool = upstream_tokens(proxy_lines[0]) if proxy_lines else []
        if not pool:
            errors.append(f"{host} has no upstream")
        for token in pool:
            if "://" in token:
                errors.append(f"{host} upstream {token} carries a scheme")
            if ":" not in token:
                errors.append(f"{host} upstream {token} has no port")
        if len(pool) > 1:
            for required in ("lb_try_duration", "fail_duration", "max_fails"):
                if required not in joined:
                    errors.append(f"{host} has {len(pool)} replicas but no `{required}`")
        if "flush_interval -1" not in joined:
            errors.append(f"{host} does not flush streams")
        if ADMIN_MATCHER in joined and f"respond {ADMIN_MATCHER} 403" not in joined:
            errors.append(f"{host} has the admin matcher but no 403")
        if login_host is not None:
            if host == login_host:
                if f"redir {AUTH_MATCHER}" in joined:
                    errors.append("the login host must not redirect /login")
            elif not host.startswith("mail-admin."):
                expected = f"redir {AUTH_MATCHER} https://{login_host}{{uri}} 308"
                if expected not in joined:
                    errors.append(f"{host} does not redirect /login to {login_host}")
    return errors


def check_chat_vhost(text: str) -> list[str]:
    """A chat host splits one name between botserver and the suite UI.

    `/api/*` and the WebSocket paths belong to botserver; every other path is a
    page or an asset of the UI. The two probe paths belong to botserver too, and
    that is where a vhost goes wrong quietly: leaving `/ready` (or `/health`) on
    the UI side makes the public path answer `404` from the static UI server
    while the process itself answers instantly — the incident of #3162. The gate
    therefore requires both paths on the botserver side, so a vhost template
    cannot drift away from the process it fronts.
    """
    errors: list[str] = []
    sites = site_blocks(text)
    if len(sites) != 1:
        errors.append(
            f"the chat vhost template must publish exactly one host (found {len(sites)})"
        )
    for host, body in sites:
        joined = "\n".join(body)
        matcher = next(
            (
                line
                for line in body
                if line.strip().startswith("@") and " path " in f"{line.strip()} "
            ),
            None,
        )
        if matcher is None:
            errors.append(f"{host} has no path matcher: the host is not split")
            continue
        declared = matcher.split("path ", 1)[1].split()
        for required in CHAT_VHOST_PATHS:
            if required not in declared:
                hint = (
                    " — the public path would answer 404 from the UI server"
                    if required in CHAT_VHOST_PROBE_PATHS
                    else ""
                )
                errors.append(f"{host} does not route {required} to botserver{hint}")
        proxies = [line for line in body if line.strip().startswith("reverse_proxy ")]
        if len(proxies) < 2:
            errors.append(
                f"{host} has {len(proxies)} reverse_proxy line(s): the split needs "
                "one for botserver and one for the UI"
            )
        else:
            ports = {
                tuple(sorted({token.rsplit(":", 1)[-1] for token in upstream_tokens(line)}))
                for line in proxies
            }
            if len(ports) == 1:
                errors.append(
                    f"{host} sends both the API and the UI to the same upstream: "
                    "the split has no effect"
                )
        if not any(line.strip() == "handle {" for line in body):
            errors.append(f"{host} has no catch-all `handle {{` for the UI")
        if "flush_interval -1" not in joined:
            errors.append(f"{host} does not flush streams")
    return errors


def logical_records(text: str) -> list[tuple[str, str, str]]:
    """``(owner, type, rdata)`` for every record, joining parenthesised ones."""
    joined: list[str] = []
    pending: list[str] = []
    for raw in text.splitlines():
        line = raw.strip()
        if not line or line.startswith(";"):
            continue
        pending.append(line.lstrip("(").strip())
        merged = " ".join(pending)
        if merged.count("(") > merged.count(")"):
            continue
        joined.append(merged.replace("(", " ").replace(")", " "))
        pending = []
    if pending:
        joined.append(" ".join(pending))

    records: list[tuple[str, str, str]] = []
    for text_record in joined:
        tokens = text_record.split()
        if not tokens:
            continue
        if tokens[0].startswith("$"):
            records.append((tokens[0].upper(), "", tokens[1] if len(tokens) > 1 else ""))
            continue
        index = 1
        if index < len(tokens) and tokens[index].isdigit():
            index += 1
        if index < len(tokens) and tokens[index].upper() == "IN":
            index += 1
        if index >= len(tokens):
            records.append((tokens[0], "", ""))
            continue
        records.append((tokens[0], tokens[index].upper(), " ".join(tokens[index + 1 :])))
    return records


def check_zone(text: str) -> list[str]:
    errors: list[str] = []
    records = logical_records(text)
    origin = None
    has_ttl = False
    serial = None
    name_servers = 0
    addresses = 0
    seen: set[str] = set()
    per_name: dict[str, int] = {}

    for owner, rtype, rdata in records:
        if owner == "$ORIGIN":
            origin = rdata.rstrip(".").lower()
            continue
        if owner == "$TTL":
            has_ttl = True
            continue
        if rtype == "SOA":
            parts = rdata.split()
            if len(parts) < 3:
                errors.append("SOA record is incomplete")
            elif not parts[2].isdigit() or int(parts[2]) <= 0:
                errors.append(f"SOA serial {parts[2]!r} is not a positive number")
            else:
                serial = int(parts[2])
        elif rtype == "NS":
            name_servers += 1
            if not rdata.endswith("."):
                errors.append(f"NS target {rdata!r} is not absolute")
        elif rtype == "A":
            addresses += 1
            per_name[owner.lower()] = per_name.get(owner.lower(), 0) + 1
            try:
                ipaddress.IPv4Address(rdata)
            except ValueError:
                errors.append(f"A record of {owner!r} is not an address: {rdata!r}")
            if origin is not None:
                name = owner.rstrip(".").lower()
                relative = "." not in name
                if name != "@" and not relative and not name.endswith(origin):
                    errors.append(f"{owner!r} is outside the zone {origin}")
        elif rtype == "":
            errors.append(f"record without a type: {owner} {rdata}")

        key = f"{owner.lower()}|{rtype}|{rdata}"
        if key in seen:
            errors.append(f"duplicate record {owner} {rtype} {rdata}")
        seen.add(key)

    if origin is None:
        errors.append("zone has no $ORIGIN")
    if not has_ttl:
        errors.append("zone has no $TTL")
    if serial is None:
        errors.append("zone has no SOA serial")
    if name_servers == 0:
        errors.append("zone has no NS record")
    if addresses == 0:
        errors.append("zone has no A record")
    # HA is the point of the fixture: at least one name must resolve to more
    # than one address, or the renderer silently degraded to single-replica.
    if per_name and max(per_name.values()) < 2:
        errors.append("no name in the zone resolves to more than one address")
    return errors


def top_level_count(text: str, key: str) -> int:
    header = f"{key}:"
    return sum(1 for line in text.splitlines() if line.startswith(header))


def nested_value(text: str, section: str, key: str) -> str | None:
    header = f"{section}:"
    prefix = f"{key}:"
    inside = False
    for line in text.splitlines():
        if not inside:
            if line == header:
                inside = True
            continue
        if not line or line.startswith((" ", "\t")):
            if line.strip().startswith(prefix):
                return line.strip()[len(prefix) :].strip()
            continue
        inside = False
    return None


def check_meet(text: str) -> list[str]:
    errors: list[str] = []
    if not text.startswith("# Generated by General Bots"):
        errors.append("config does not start with the generated marker")
    if top_level_count(text, "port") != 1 or f"port: {MEET_HTTP_PORT}" not in text:
        errors.append(f"config must declare exactly `port: {MEET_HTTP_PORT}`")
    if top_level_count(text, "keys") != 1:
        errors.append("config must carry exactly one `keys:` block")
    redis_blocks = top_level_count(text, "redis")
    if redis_blocks > 1:
        errors.append("config carries more than one `redis:` block")
    if redis_blocks == 1:
        address = nested_value(text, "redis", "address")
        if not address or not address.strip('"').strip():
            errors.append("`redis:` has no address")
        else:
            host, _, port = address.strip('"').partition(":")
            if not host or not port.isdigit():
                errors.append(f"`redis:` address {address!r} is not host:port")
            elif not 0 < int(port) < 65536:
                errors.append(f"`redis:` port {port!r} is out of range")
        redis_at = text.find("redis:\n")
        logging_at = text.find("logging:\n")
        if logging_at == -1 or redis_at > logging_at:
            errors.append("`redis:` must precede `logging:`")
    for placeholder in ("CHANGEME", "TODO", "REPLACE_ME"):
        if placeholder in text:
            errors.append(f"config carries the placeholder {placeholder!r}")
    return errors


def external_caddy(path: Path) -> list[str]:
    binary = shutil.which("caddy")
    if binary is None:
        return []
    result = subprocess.run(
        [binary, "validate", "--adapter", "caddyfile", "--config", str(path)],
        capture_output=True,
        text=True,
        timeout=120,
        check=False,
    )
    if result.returncode == 0:
        return []
    detail = (result.stderr or result.stdout).strip()
    return [f"caddy validate rejected {path.name}: {detail}"]


def external_zone(path: Path) -> list[str]:
    binary = shutil.which("named-checkzone")
    if binary is None:
        return []
    result = subprocess.run(
        [binary, ORIGIN, str(path)],
        capture_output=True,
        text=True,
        timeout=60,
        check=False,
    )
    if result.returncode == 0:
        return []
    detail = (result.stderr or result.stdout).strip()
    return [f"named-checkzone rejected {path.name}: {detail}"]


def external_available() -> bool:
    return (
        shutil.which("caddy") is not None or shutil.which("named-checkzone") is not None
    )
