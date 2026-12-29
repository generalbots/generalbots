# People

Open **People** from the suite or visit `/suite/people/people.html` while
signed in. Use **Contacts** to find a profile, **Groups** to manage the
organization, and **Activity** to review recent work across contacts.

## Find a person

1. In **Contacts**, type a name in the search box. Typing filters the loaded
   contacts. The initial request asks for up to 200 records.
2. To search beyond those records, enter a name, email, company, job title,
   comma-separated tags or source in the filter form and select **Search**.
   If the result is empty, clear the filters and select **All** in the alphabet
   bar before concluding that a contact is missing.
3. Select a contact to open their profile. **Relationship history** can include
   CRM activities, support cases, calendar events and marketing touches.
   Check the source coverage before interpreting an empty timeline.
4. To create a record, select **Add Contact**, enter first and last names,
   add contact details and choose **Save**. Search again after reloading to
   verify that the record was saved.

**Directory** provides another way to browse profiles. **Recent** lists up
to ten people. If a list fails to load, check your sign-in and access, then
select **Retry** where available.

## Manage the organization

Open **Groups**. Members can review the organization. An administrator must save changes to teams, departments, skills or the org chart. The person pickers use the organization's people list.
A new contact may be absent from those pickers.

| Task | Steps |
| --- | --- |
| Create a department | Select **Add department**, enter a name and code, then optionally select a parent department and head. Save. |
| Set up a team | Select **Add team**, enter a name, choose a leader if needed and save. On the team card, select **Add member**, choose a person and save. |
| Assign a skill | Use **Add skill** to create a named skill. Choose **Assign skill**, select the person and skill, set proficiency and save. |
| Set a reporting line | Choose **Add org chart entry**, select a person and choose their manager under **Reports to**. Use **Top level** for a person without a manager. Save. |

Reload **Groups** to confirm the changes. If a team shows a load error,
select **Retry** before making membership decisions. Its member count is
unavailable until the team details load.

## Import and export contacts

In **Contacts**, choose **Download sample CSV** for a two-row example.
The importer reads these columns.

```csv
first_name,last_name,email,phone,company,job_title
Ada,Example,ada.example@example.invalid,+1 555 0101,Example Co,Analyst
```

Select **Import CSV** and choose the file. Import starts immediately.
Fields containing commas or line breaks should be enclosed in double quotes.
Double a quote inside a quoted field. An unclosed quote stops the import
before any rows are submitted.

Check the totals for imported, duplicate and review rows. **Imports to review**
uses source line numbers. Supply an email or phone for rows missing both.
For a save error, check access and search for the record before retrying.
Rows are saved individually, so a failure can leave earlier rows saved.
Keep the original file and correct the affected rows before importing again.

Apply the desired filters and alphabet selection before downloading.
**Export CSV** downloads contact rows. **Export pack (ZIP)** contains
`contacts.csv` and `people.json`. The latter contains one JSON object per
line. Exports request matching records from the server and may include more
rows than the visible list.

## Review activity

Open **Activity** and select a person in the **Contact** filter. The filter
applies to the loaded events, up to 100 per request. Select a linked contact
to open their profile and inspect relationship history. Choose **All contacts**
to return to the full set of loaded events. If loading fails, use **Retry**.
