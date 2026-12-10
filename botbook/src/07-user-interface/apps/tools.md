# Tools 🟡 PREVIEW - Security

> **Security dashboard & compliance**

> **Not a launcher app.** security dashboard without a catalogue entry. This page is kept here because it documents part of the suite, but it does not appear in the app menu and has no [stability](./) classification.
<!-- botbook:not-an-app reason="security dashboard without a catalogue entry" -->

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/tools-screen.svg" alt="Security controls in Settings → Protection" width="960" height="600"></div></figure>

> **No launcher surface.** There is no Tools app window today: the security
> controls this page describes render inside **Settings → Protection**
> (`suite/settings/partials/16_protection.html`), and that panel is what the
> artwork is generated from.

---

## Overview

Tools is a comprehensive security dashboard and compliance management system within General Bots Suite. Monitor security posture, manage firewall rules, track audit logs, handle encryption keys, and maintain compliance with industry standards. Tools provides centralized security operations for the entire platform.

---

## Features

### Security Score

| Metric | Description |
|--------|-------------|
| **Overall Score** | Security posture rating (0-100) |
| **Risk Level** | Current risk classification |
| **Trend** | Score changes over time |
| **Recommendations** | Improvement suggestions |
| **Benchmarks** | Comparison with industry standards |

### Rules

| Action | Description |
|--------|-------------|
| **Create** | Define new security rules |
| **Enable** | Activate/deactivate rules |
| **Edit** | Modify rule conditions |
| **Delete** | Remove obsolete rules |
| **Test** | Validate rules against test data |

### Audit Log

| Feature | Description |
|---------|-------------|
| **Search** | Full-text search across all events |
| **Filter** | By date, user, action, or severity |
| **Export** | Download as CSV or JSON |
| **Retention** | Configurable log retention policies |
| **Real-time** | Live event streaming |

### Firewall

| Feature | Description |
|---------|-------------|
| **Rules** | Create/edit firewall rules |
| **Ports** | Manage open/closed ports |
| **Whitelist** | Allow specific IPs |
| **Blacklist** | Block suspicious IPs |
| **Logging** | Track blocked connections |

### Encryption

| Feature | Description |
|---------|-------------|
| **Keys** | Generate and manage encryption keys |
| **Certificates** | SSL/TLS certificate management |
| **Rotation** | Automatic key rotation schedules |
| **Audit** | Track key usage and access |
| **Compliance** | FIPS 140-2 compliance checking |

