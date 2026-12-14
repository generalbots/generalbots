# About 🟡 PREVIEW - General Bots

> **Product information**

> **Not a launcher app.** product information page — About is not a launcher app. This page is kept here because it documents part of the suite, but it does not appear in the app menu and has no [stability](./) classification.
<!-- botbook:not-an-app reason="product information page — About is not a launcher app" -->

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/about-screen.svg" alt="About Interface Screen" width="960" height="600"></div></figure>

---

## Overview

The About page provides comprehensive product information for General Bots Suite. View version details, enabled features, system configuration, and copyright information. This page serves as the central reference for platform identification and support.

---

## Features

### Version Information

| Field | Description |
|-------|-------------|
| **Platform Version** | Current General Bots Suite version |
| **Build Number** | Compilation identifier |
| **Release Date** | When this version was released |
| **Release Channel** | Stable, Beta, or Nightly |
| **Last Updated** | When the system was last updated |

### Enabled Features

| Feature | Status |
|---------|--------|
| **Bot Engine** | Core bot runtime |
| **LLM Integration** | AI language model support |
| **Knowledge Base** | Document processing and retrieval |
| **Video Monitoring** | AI camera surveillance |
| **Email Service** | SMTP/IMAP email handling |
| **WhatsApp** | WhatsApp Business API |
| **Video Conferencing** | LiveKit integration |
| **Object Storage** | OtterIO file storage |
| **Vector Database** | Qdrant embeddings |

### System Details

| Component | Information |
|-----------|-------------|
| **Operating System** | Server environment details |
| **Database** | PostgreSQL version and status |
| **Cache** | Valkey/Redis version and status |
| **Storage** | OtterIO bucket configuration |
| **Runtime** | Rust version and build info |

### Product summary, updates and help

The header carries a **Check for updates** action, a **Release notes** link, a
**Help & documentation** link and **Copy diagnostics**. Update checks come from
the desktop app's `GBUpdate` module; when the page cannot read them it shows an
inline explanation and keeps the help links reachable. **Copy diagnostics**
first shows the exact text that will be copied: product, version, build date and
commit only. It never copies device identifiers or logs.

The **Components** section lists the compiled features and enabled apps from
`/api/product` as expandable entries. A build lookup failure stays in the
summary card with a **Retry** button and does not replace the help links.

### Third-party licenses

The **Third-party licenses** control opens a panel with the installed license
directory, a searchable component list, the NOTICE text and a raw component
record. `?tab=licenses` opens it directly. The build-time license check is in
`scripts/check_third_party_licenses.py`.

### Copyright

| Field | Description |
|-------|-------------|
| **Copyright** | © 2024 GeneralBots.org |
| **License** | Open source / Commercial |
| **Website** | General Bots official site |
| **Documentation** | Technical documentation |
| **Support** | Contact information |

---

## Related Pages

- [Suite](suite.md) — Suite overview and navigation
- [Admin](admin.md) — System administration
