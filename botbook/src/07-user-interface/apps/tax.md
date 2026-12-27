# Tax 🟡 PREVIEW - Fiscal Management

> **Brazilian fiscal document management — NFe, NFSe, CT-e, and SPED**

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/tax-screen.svg" alt="Tax Interface Screen" width="960" height="600"></div></figure>

---

## Overview

Tax provides comprehensive Brazilian fiscal document management, handling NFe (electronic invoices), NFSe (service invoices), CT-e (transport documents), and SPED fiscal reports. Automate emission, track status, and ensure compliance with SEFAZ regulations.

Document lists require an array of records from the server. A malformed response is shown as unavailable, rather than being rendered as an empty or broken table.

---

## Features

### NFe - Nota Fiscal Eletrônica

| Capability | Description |
|------------|-------------|
| Emission | Generate and transmit NFe to SEFAZ |
| Validation | Automatic field validation before emission |
| Correction | Issue carta de correção (correction letter) |
| Cancellation | Cancel NFe within legal deadlines |
| Status | Real-time SEFAZ processing status |

### NFSe - Nota Fiscal de Serviço

| Capability | Description |
|------------|-------------|
| Emission | Generate service invoices for municipalities |
| Templates | City-specific NFSe templates |
| RPS | RPS to NFSe conversion |
| Status | Track municipal processing status |

### CT-e - Conhecimento de Transporte

| Capability | Description |
|------------|-------------|
| Emission | Generate transport documents |
| Recipient | Add recipient and carrier details |
| Freight total | Zero or positive values are accepted; negative totals are rejected before storage |
| Items | List transported goods |
| Status | Track CT-e authorization |

### SPED - Sistema Público de Escrituração Digital

| Capability | Description |
|------------|-------------|
| Recorded periods | `GET /api/tax/sped` lists recorded SPED periods per branch |
| SPED Fiscal / Contribuições | Read-only status: the server has no route to generate, validate or download a SPED file, so both actions stay disabled with that reason |
| ECD / ECF | Not implemented in this interface |

### Status Tracking

| Capability | Description |
|------------|-------------|
| Dashboard | Overview of all pending documents |
| Timeline | Processing timeline per document |
| Alerts | Notifications for deadlines and errors |
| History | Complete emission history |

