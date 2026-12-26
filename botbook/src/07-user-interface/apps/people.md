# People 🟡 PREVIEW - Contacts

> **Contact management & directory**

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/people-screen.svg" alt="People Interface Screen" width="960" height="600"></div></figure>

---

## Overview

People is the contact management and directory module in General Bots Suite. Maintain a comprehensive directory of contacts with groups, activity tracking, and advanced search. People helps teams stay connected and organized with all their professional relationships.

---

People keeps distinct contacts separate when they share an email address.
The directory groups records for duplicate review only when the normalized
name, email, and phone details agree. Import uses the same identity check.

## Shared window frame

People uses the same frame as the Assistant. The Contacts, Groups, Directory
and Recent destinations sit in the left rail, while the search field and **Add
Contact** stay in the header. The rail collapses to 48px and remembers the
choice; below 900px of frame width the identical navigation becomes one select,
so only one navigation system is on screen at a time.

## Features

### Contacts

Manage individual contact records with rich profile information.

An empty directory offers **Add Contact**. A search or letter filter with no
matching contacts instead reports that nothing matches; it does not suggest
that the directory is empty. If the contacts service cannot be reached, People
displays an error and **Try again**, even outside the desktop shell.

| Action | Description |
|--------|-------------|
| **Add Contact** | Create contact with name, email, phone, company |
| **Edit Contact** | Update profile information and details |
| **Merge Contacts** | Combine duplicate contact records |
| **Import Contacts** | Bulk import from CSV, vCard, or Excel |
| **Export Contacts** | Download contacts in various formats |

### Groups

Organize contacts into logical groups and lists.

| Action | Description |
|--------|-------------|
| **Create Group** | Define group with name and description |
| **Add to Group** | Assign contacts to groups |
| **Remove from Group** | Remove contacts while keeping the contact |
| **Group Permissions** | Set visibility and access controls |
| **Smart Groups** | Auto-populate based on criteria |

### Directory

Searchable organization-wide contact directory.

| Feature | Description |
|---------|-------------|
| **Full-Text Search** | Search across all contact fields |
| **Advanced Filters** | Filter by company, role, location, etc. |
| **Org Chart** | Visual organization hierarchy |
| **Department View** | Browse by department or team |
| **Recent Contacts** | Quick access to frequently contacted |

### Import/Export

Bulk operations for contact data management.

| Format | Import | Export |
|--------|--------|--------|
| **CSV** | ✅ | ✅ |
| **vCard** | ✅ | ✅ |
| **Excel** | ✅ | ✅ |
| **JSON** | ✅ | ✅ |
| **LDIF** | ✅ | ❌ |

### Activity Timeline

Track interactions and history with contacts.

| Activity | Description |
|----------|-------------|
| **Emails** | Record of email communications |
| **Meetings** | Scheduled and completed meetings |
| **Calls** | Phone call logs and notes |
| **Notes** | Internal notes and comments |
| **Files** | Shared documents and attachments |

### Relationship History

Each profile now shows a dated, person-centred relationship history built from
explicit record identities only:

- Events come from CRM activities, support cases, calendar appointments and
  marketing touches. A record joins the timeline only when it carries the
  contact's own id (or an id explicitly bound to that profile) — never because
  a name or email looks similar. Namesakes and mailbox-only rows stay out.
- Role and organization are shown as of the event date, from the event's own
  stamp or a date-effective membership. The contact's current employer never
  relabels an older event. Concurrent roles, no recorded employer and missing
  dates each get an explicit label.
- The latest confirmed interaction and the next open commitment are called out
  at the top of the section.
- Duplicate mirrors collapse to one entry using the source plus its origin id;
  when sources disagree, the authoritative source is shown and the conflict is
  noted.
- Filter by organization, source and outstanding commitments. History pages
  with **Load more**; opening an event shows its source link and **Return to
  timeline** restores the same position and filters.
- If a source fails, the rest of the history still renders with a partial
  coverage message and a retry control. Restricted HR fields are never read
  into the timeline.

---

## Keyboard Shortcuts

| Shortcut | Action |
|----------|--------|
| `N` | Create new contact |
| `E` | Edit selected contact |
| `G` | Create new group |
| `F` | Focus search |
| `I` | Import contacts |
| `/` | Focus search |
| `?` | Show shortcuts |

---

## People via Chat

### Adding a New Contact

<div class="wa-chat">
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>Add a new contact: Maria Silva, maria@acme.com, VP of Sales</p>
      <div class="wa-time">09:00</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>✅ Contact created:</p>
      <p>👤 Maria Silva</p>
      <p>📧 maria@acme.com</p>
      <p>💼 VP of Sales</p>
      <p>🏢 Acme Corp</p>
      <p>Would you like to add more details?</p>
      <div class="wa-time">09:00</div>
    </div>
  </div>
</div>

### Finding Contacts at a Company

<div class="wa-chat">
  <div class="wa-message user">
    <div class="wa-bubble">
      <p>Find contacts at Acme</p>
      <div class="wa-time">14:30</div>
    </div>
  </div>
  <div class="wa-message bot">
    <div class="wa-bubble">
      <p>👥 Contacts at Acme Corp (5 found):</p>
      <p>👤 Maria Silva - VP of Sales</p>
      <p>👤 John Smith - Engineering Manager</p>
      <p>👤 Lisa Chen - Product Designer</p>
      <p>👤 David Johnson - Sales Representative</p>
      <p>👤 Emma Wilson - Marketing Director</p>
      <div class="wa-time">14:30</div>
    </div>
  </div>
</div>

---

## API Reference

People operations are available via REST API:

| Endpoint | Method | Description |
|----------|--------|-------------|
| `/api/people` | GET, POST | list / create people (HR records) |
| `/api/people/:id` | GET, PUT, DELETE | one person |
| `/api/people/stats`, `/api/people/directory` | GET | counts and directory view |
| `/api/people/export`, `/export.csv`, `/export.zip` | GET | export |
| `/api/people/:id/reports`, `/:id/skills` | GET, POST | direct reports and skills |
| `/api/people/teams`, `/teams/:id`, `/teams/:id/members` | GET, POST, DELETE | teams and membership |
| `/api/people/departments`, `/skills` | GET, POST | departments and skill catalogue |
| `/api/people/time-off`, `/time-off/:id/approve` | GET, POST, PUT | time off |
| `/api/xrm/contacts` | — | CRM contact records (see the generated REST reference) |
| `/api/directory/groups/list`, `/create` | GET, POST | directory groups |
| `/api/directory/groups/:id/members`, `/members/add`, `/members/remove` | GET, POST | group membership |
| `/api/directory/groups/:id/invites/send` | POST | record an invitation (no mail is sent) |

There is no generic `/api/contacts` CRUD router under that prefix; contact
search is `GET /api/contacts/search`, and contact task routes live under
`/api/contacts/:contact_id/tasks`.

---

## Related Pages

- [Chat App](./chat.md) — Communicate with contacts
- [Mail App](./mail.md) — Send emails to contacts
- [Calendar App](./calendar.md) — Schedule meetings with contacts
- [CRM App](./crm.md) — Customer relationship management
- [Suite Manual](../suite-manual.md) — Full Suite overview