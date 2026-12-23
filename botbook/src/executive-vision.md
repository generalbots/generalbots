# EXECUTIVE VISION: GENERAL BOTS PLATFORM 🟡 BETA

## **OPEN SOURCE ENTERPRISE AI PLATFORM**

General Bots 7.2.2 delivers enterprise-grade AI capabilities with full data sovereignty. Own your infrastructure, control your data, deploy anywhere.

---

## INVESTOR HIGHLIGHTS

| **Differentiator** | **What Sets Us Apart** |
|-------------------|------------------------|
| **LLM Orchestrator** | Single PROMPT.md per project defines bot personality across all channels and features |
| **Hybrid AI+Human** | Bot-to-human handoff with AI-assisted attendants |
| **True Omnichannel** | WhatsApp, Teams, Instagram, Telegram, Web - ONE codebase, ONE personality |
| **No Vendor Lock-in** | Self-hosted, export anytime, migrate freely |
| **Built-in CRM** | Collections, scheduling, follow-ups and sales automation |

---

## FEATURE OVERVIEW

| **CAPABILITY** | **WHAT IT DOES** |
|---|---|
| **AI-POWERED CONVERSATIONS** | Multi-channel bot orchestration with any LLM (OpenAI, Anthropic, Groq, local models) |
| **LLM-ASSISTED ATTENDANTS** | Real-time tips, smart replies, message polish, sentiment analysis for human agents |
| **TRANSFER TO HUMAN** | Seamless bot-to-human handoff with full context |
| **WHATSAPP ATTENDANT** | Human agents respond via WhatsApp with /commands |
| **KNOWLEDGE BASES** | Vector-indexed document collections with semantic search (Qdrant/FAISS) |
| **EMAIL AUTOMATION** | Full IMAP/SMTP integration with intelligent routing |
| **LLM-ASSISTED BASIC** | Plain English programming with LLM code generation |
| **DRIVE INTEGRATION** | S3-compatible storage with automatic document processing |
| **SECURITY** | JWT sessions, TLS; passwords are delegated to the directory service |
| **INSTANT THEMING** | CSS-based UI customization |
| **COMPLIANCE READY** | Built-in attendance, audit logs, GDPR/LGPD/HIPAA support |
| **NVIDIA GPU SUPPORT** | CUDA acceleration for LLM operations |
| **OMNICHANNEL** | WhatsApp, Teams, Instagram, Telegram, Slack, Web - ONE codebase |
| **CALENDAR MANAGEMENT** | Full scheduling, meeting coordination, availability tracking |
| **TASK AUTOMATION** | Cron-based scheduling, workflow orchestration |
| **WHITEBOARD COLLABORATION** | Real-time collaborative drawing and diagramming |
| **VIDEO CONFERENCING** | LiveKit WebRTC integration for meetings |
| **ANALYTICS DASHBOARD** | Real-time metrics, usage patterns, performance monitoring |
| **AUTOMATED REPORTS** | Scheduled reports, custom metrics, export to PDF/Excel |
| **BACKUP & RESTORE** | Automated backups, point-in-time recovery, export as ZIP |
| **MONITORING & ALERTS** | System health, performance metrics, custom alerts |
| **DOCUMENT PROCESSING** | OCR, PDF extraction, Excel parsing, image analysis |
| **API GATEWAY** | REST, GraphQL, Webhooks, WebSocket support |
| **USER DIRECTORY** | LDAP/AD replacement, SSO, group management |
| **VOICE PROCESSING** | Speech-to-text, text-to-speech, voice commands |
| **CRM AUTOMATIONS** | Follow-ups, collections, scheduling, sales pipelines |

---

## LLM-ASSISTED ATTENDANT FEATURES

When conversations transfer from bot to human, the LLM continues working as a copilot:

| **Feature** | **Description** | **Note** |
|---|---|---|
| **Real-time Tips** | AI analyzes customer message and provides actionable tips | Tips in the attendant console |
| **Message Polish** | One-click grammar and tone improvement | Rewrites the draft message |
| **Smart Replies** | 3 contextual reply suggestions | 50% faster responses |
| **Auto Summary** | Instant conversation summary on handoff | Summary on handoff |
| **Sentiment Analysis** | Real-time emotional state + escalation warnings | Sentiment and escalation warnings |

**WhatsApp Commands for Attendants:**
```
/queue    - View waiting customers
/take     - Take next conversation
/tips     - Get AI tips
/polish   - Improve message
/replies  - Get suggestions
/summary  - Conversation summary
/resolve  - Mark complete
```

## DEPLOYMENT OPTIONS

### **Option 1: General Bots Managed Hosting**
- Fully managed infrastructure
- Access via: YourCompany.generalbots.org
- Professional support included
- Complete data ownership

### **Option 2: Self-Hosted**
- Deploy on your own infrastructure
- Full control over hardware and configuration
- Access via your own domain
- No external dependencies

### **Option 3: Hybrid Deployment**
- Run locally with cloud backup
- Export everything as ZIP anytime
- Move between hosting options freely
- No vendor lock-in

---

## COMPETITIVE ADVANTAGE

| **vs Competitors** | **General Bots Advantage** |
|--------------------|---------------------------|
| **Zendesk/Intercom** | Self-hosted, AI-first, no per-seat pricing |
| **Dialogflow** | Native WhatsApp, human handoff, CRM built-in |
| **Botpress** | LLM orchestration and multi-channel support |
| **n8n/Zapier** | Conversational AI, not just workflows |
| **Custom Development** | A working platform instead of a from-scratch build |

## TECHNICAL ARCHITECTURE

| **COMPONENT** | **TECHNOLOGY** |
|---|---|
| **Core Runtime** | Rust + Tokio |
| **Database** | PostgreSQL + Diesel |
| **Vector Search** | Qdrant/FAISS |
| **Caching** | Valkey + semantic cache |
| **Message Queue** | Built-in async channels |
| **File Processing** | Parallel PDF/DOC/Excel extraction + OCR |
| **Security Layer** | TLS + JWT; password verification in the directory service |
| **Video Infrastructure** | LiveKit WebRTC |
| **Time-Series Metrics** | InfluxDB 3 |
| **Backup System** | Incremental snapshots |
| **API Gateway** | Axum + Tower middleware |
| **Task Scheduler** | Cron + async workers |

## Build profiles

There is no separate "core/standard/enterprise edition": an edition is a named
bundle of Cargo features in `botserver/Cargo.toml`, and a name that is not in
`[features]` cannot be built. The bundles that exist today are `default`,
`minimal`, `minimal-chat`, `lightweight`, `full`, `chat-drive`, `desktop-local`
and `all-apps` — see [Feature Editions](./03-knowledge-ai/editions.md) for what
each expands to. Which apps a build exposes is then decided by its `.product`
file.

---

## QUICK START

```csv
# config.csv - Enable all features
name,value
crm-enabled,true
attendant-llm-tips,true
attendant-polish-message,true
attendant-smart-replies,true
attendant-auto-summary,true
attendant-sentiment-analysis,true
```

```csv
# attendant.csv - Configure your team
id,name,channel,preferences,department,aliases
att-001,John Smith,all,sales,commercial,john;johnny
att-002,Maria Santos,whatsapp,support,customer-service,maria
```

**Result:** Full hybrid AI+Human support system in minutes.

### Full Edition
- All features enabled
- Complete platform capabilities

## COMPLIANCE & PRIVACY

General Bots includes built-in compliance templates:

### Privacy Rights Center (privacy.gbai)
- **Data Access Requests** - LGPD Art. 18 / GDPR Art. 15
- **Data Rectification** - LGPD Art. 18 III / GDPR Art. 16
- **Data Erasure** - LGPD Art. 18 VI / GDPR Art. 17 (Right to be Forgotten)
- **Data Portability** - LGPD Art. 18 V / GDPR Art. 20
- **Consent Management** - LGPD Art. 8 / GDPR Art. 7
- **Processing Objection** - LGPD Art. 18 IV / GDPR Art. 21

### Supported Frameworks
- **LGPD** (Lei Geral de Proteção de Dados - Brazil)
- **GDPR** (General Data Protection Regulation - EU)
- **HIPAA** (Health Insurance Portability and Accountability Act)
- **CCPA** (California Consumer Privacy Act)
- **SOC 2** (Service Organization Control)
- **ISO 27001** (Information Security Management)

## QUICK START

Build or download the binary, run it from the `botserver/` directory, and open
the suite on port 3000. The binary has no `--init` or `--start` flag; bootstrap
runs on first start. [Installation](./01-getting-started/installation.md) has the
exact commands.

## PLATFORM COMPARISON

| **Aspect** | **Traditional SaaS** | **General Bots** |
|------------|---------------------|------------------|
| Licensing | Per-user monthly fees | Open source (MIT) |
| Data Location | Vendor cloud | Your choice |
| Customization | Limited | Unlimited |
| AI Models | Fixed provider | Any provider |
| Source Code | Closed | Open |
| Vendor Lock-in | High | None |
| Data Portability | Often difficult | Full export anytime |

## INTEGRATION CAPABILITIES

### LLM Providers
- OpenAI (GPT-5, o3)
- Anthropic (Claude Sonnet 4.5, Opus 4.5)
- Meta (Llama)
- DeepSeek
- Local models via Ollama
- Any OpenAI-compatible API

### Communication Channels
- WhatsApp Business
- Microsoft Teams
- Telegram
- Slack
- Instagram
- Web chat
- SMS

### Storage Backends
- AWS S3
- OtterIO
- Any S3-compatible storage
- Local filesystem

### Directory Services
- Built-in user management
- LDAP integration
- Active Directory
- OAuth/OIDC SSO

## ABOUT GENERAL BOTS

General Bots is an open-source platform for enterprise AI and automation, maintained by its contributors and published at GeneralBots.org. The focus is practical, production-ready solutions that organizations can deploy and customize to meet their specific needs.

**Repository:** [github.com/generalbots/generalbots](https://github.com/generalbots/generalbots)

**License:** MIT

---

## QUICK START

Ready to see it in action? Skip to the hands-on guide:

**[⚡ Quick Start: Run Your First Bot in 5 Minutes →](./01-getting-started/quick-start.md)**

Or continue reading for the full journey:

| Path | Time | Best For |
|------|------|----------|
| [Quick Start](./01-getting-started/quick-start.md) | 5 min | Developers who want to dive in immediately |
| [Introduction](./introduction.md) | 10 min | Understanding the "No Forms" philosophy |
| [Installation and sessions](./01-getting-started/) | 15 min | Complete installation and first conversation |

---

## NEXT STEPS

<div class="wa-chat">
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>I want to try General Bots now</p>
      <div class="wa-time">09:00</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>Great! Just run:</p>
      <p><code>./botserver</code></p>
      <p>Then open http://localhost:3000</p>
      <p>That's it! 🚀</p>
      <div class="wa-time">09:00</div>
    </div>
  </div>
</div>

[Run and Talk →](./01-getting-started/)
