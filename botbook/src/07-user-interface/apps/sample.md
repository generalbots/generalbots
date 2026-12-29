# Sample data

Use a dedicated test branch. Preview the sample pack before enabling it and
keep the run identifier for cleanup. An existing record can reduce the number
of new rows. For example, the Project pack keeps an existing project snapshot.

## Office collaboration fixtures (#3060)

The following names identify synthetic records. This list does not claim live two-user UAT.
Open the same record in two separate signed-in profiles, make a small edit
as Alice and check Bob’s view after reloading. Check read-only access
separately before recording the result.

| App | Search for |
| --- | --- |
| Docs | GB-COLLAB-DOCS-001 |
| Sheet | GB-COLLAB-SHEET-001 |
| Slides | GB-COLLAB-SLIDES-001 |
| Drive | GB-COLLAB-DRIVE-001 for read access and GB-COLLAB-DRIVE-EDIT-001 for editing |
| Calendar | GB-COLLAB-CALENDAR-001 |
| Tasks | GB-COLLAB-TASKS-001 |
| Notes | GB-COLLAB-NOTES-001 |
| Goals | GB-COLLAB-GOALS-001 |
| Meet | GB-COLLAB-MEET-001 |
| Minutes | GB-COLLAB-MINUTES-001 |
| Peer-to-peer | GB-COLLAB-P2P-001 |

New fixture addresses use `collab-<branch_uuid_without_hyphens>@example.com`.
The full branch identifier distinguishes branches that share the same first
eight characters. These addresses are placeholders. Do not send invitations
to them or use them as login credentials.
