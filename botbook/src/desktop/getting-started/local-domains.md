# Configuring Local Development Access 🟡 BETA

This page reaches a local stack by IP address or, optionally, by `botserver.local` hostnames from the Admin guide.

![The four BotBook guides: local access belongs to Admin; daily chat belongs to Lite.](../../assets/guides/guide-map.svg)

## Zero Configuration: IP Access (Default)

The API listens on the local host and the browser UIs are served on their own ports. No hostname setup is needed for a first run.

### Service Ports

| Service | Address |
|---|---|
| API | `127.0.0.1:8080` |
| Suite | `http://localhost:3000` |
| Cloud | `http://localhost:4000` |
| Login | `http://localhost:5000` |
| Database | `127.0.0.1:5432` |
| Object storage | `127.0.0.1:9000` |
| Cache | `127.0.0.1:6379` |
| Vector store | `127.0.0.1:6333` |
| Secrets | `127.0.0.1:8200` |

Other component ports are published in `botserver/3rdparty.toml` and in `botserver list`.

### Quick Test

```bash
curl -s http://127.0.0.1:8080/health
curl -s http://127.0.0.1:8080/api/apps/catalog \
     -H "Authorization: Bearer <token>"
```

Obtain the token from `/api/auth`; never write its value into a page or a log.

### Code Examples

Use the same call from a client. The examples read the published app catalog, a real route in `src/apps/installs.rs`.

#### Python

```python
import requests

response = requests.get(
    "http://127.0.0.1:8080/api/apps/catalog",
    headers={"Authorization": f"Bearer {token}"}
)
print(response.json())
```

#### Node.js

```javascript
const response = await fetch('http://127.0.0.1:8080/api/apps/catalog', {
  headers: { Authorization: `Bearer ${token}` }
});
console.log(await response.json());
```

#### Rust

```rust
let client = reqwest::Client::new();
let response = client
    .get("http://127.0.0.1:8080/api/apps/catalog")
    .bearer_auth(token)
    .send()
    .await?;
println!("{}", response.text().await?);
```

### Remote Server Access

1. Give the remote host a name that clients can resolve.
2. Use that name in the client URL instead of `127.0.0.1`.
3. Trust the stack's CA on the client, as described below.

Service certificates are issued for `<service>.botserver.local` by `botsecurity-crypto`. Do not edit a generated certificate by hand.

## Optional: Hostname Access

The DNS component uses the zone `botserver.local` and writes its zone file under `botserver-stack/conf/dns/`. Use hostnames only when a browser needs them.

### Hostname Mapping

| Service | Hostname |
|---|---|
| API | `api.botserver.local` |
| Database | `tables.botserver.local` |
| Object storage | `drive.botserver.local` |
| Cache | `cache.botserver.local` |
| Vector store | `vectordb.botserver.local` |
| Secrets | `vault.botserver.local` |
| Local model | `llm.botserver.local` |

### Option 1: Edit hosts file (Simplest)

#### Windows

1. Open Notepad **as Administrator**.
2. Open `C:\Windows\System32\drivers\etc\hosts`.
3. Add one line per hostname, then save.

```text
127.0.0.1 botserver.local
127.0.0.1 api.botserver.local
127.0.0.1 tables.botserver.local
127.0.0.1 drive.botserver.local
127.0.0.1 cache.botserver.local
```

#### Linux

```bash
sudo tee -a /etc/hosts << 'EOF'
127.0.0.1 botserver.local
127.0.0.1 api.botserver.local
127.0.0.1 tables.botserver.local
127.0.0.1 drive.botserver.local
127.0.0.1 cache.botserver.local
EOF
```

#### macOS

```bash
sudo tee -a /etc/hosts << 'EOF'
127.0.0.1 botserver.local
127.0.0.1 api.botserver.local
127.0.0.1 tables.botserver.local
127.0.0.1 drive.botserver.local
127.0.0.1 cache.botserver.local
EOF
sudo dscacheutil -flushcache
sudo killall -HUP mDNSResponder
```

### Option 2: Use botserver's CoreDNS

The dynamic DNS service registers names under `botserver.local`. Point only that zone at the local resolver.

#### Windows

1. Find the active interface.
2. Set its DNS server to `127.0.0.1`.

```powershell
$interface = (Get-NetAdapter | Where-Object {$_.Status -eq "Up"}).Name
Set-DnsClientServerAddress -InterfaceAlias $interface -ServerAddresses ("127.0.0.1")
```

#### Linux (systemd-resolved)

```bash
sudo mkdir -p /etc/systemd/resolved.conf.d/
sudo tee /etc/systemd/resolved.conf.d/botserver.conf << 'EOF'
[Resolve]
DNS=127.0.0.1
Domains=~botserver.local
EOF
sudo systemctl restart systemd-resolved
```

#### macOS

```bash
sudo mkdir -p /etc/resolver
sudo tee /etc/resolver/botserver.local << 'EOF'
nameserver 127.0.0.1
EOF
```

## Trusting Self-Signed Certificates

The CA certificate is at `botserver-stack/conf/system/certificates/ca/ca.crt`. Import it only on hosts you control.

### Windows

```powershell
Import-Certificate -FilePath ".\botserver-stack\conf\system\certificates\ca\ca.crt" -CertStoreLocation Cert:\LocalMachine\Root
```

### Linux

```bash
sudo cp ./botserver-stack/conf/system/certificates/ca/ca.crt /usr/local/share/ca-certificates/botserver-ca.crt
sudo update-ca-certificates
```

### macOS

```bash
sudo security add-trusted-cert -d -r trustRoot -k /Library/Keychains/System.keychain ./botserver-stack/conf/system/certificates/ca/ca.crt
```

### Firefox

1. Open **Settings → Privacy & Security → View Certificates**.
2. Open **Authorities** and choose **Import**.
3. Select the CA file above and trust it for websites.

## Troubleshooting

### DNS Not Resolving

```bash
botserver status dns
dig @127.0.0.1 api.botserver.local
```

If the zone does not answer, use the hosts file instead.

### macOS `.local` Conflicts

macOS reserves `.local` for Bonjour. Prefer `/etc/resolver/botserver.local` over a broad DNS change.

### Reverting Changes

1. Remove the lines you added to the hosts file.
2. Remove the resolver file on macOS, or the `resolved.conf.d` file on Linux.
3. Reset the interface DNS on Windows.

```bash
sudo sed -i '/botserver\.local/d' /etc/hosts
sudo rm -f /etc/resolver/botserver.local
sudo rm -f /etc/systemd/resolved.conf.d/botserver.conf
```

## Summary

| Access method | Steps | Use |
|---|---|---|
| IP address | None | First run, scripts and API calls |
| Hosts file | Add the names | A browser on one machine |
| Local resolver | Point the zone at the stack | Development teams using wildcards |

Use IP access unless a task needs a hostname.

## Related

- [Install — Admin guide](../../admin/01-install.md)
- [Configure — Admin guide](../../admin/02-configure.md)
- [Installation](./installation.md)
