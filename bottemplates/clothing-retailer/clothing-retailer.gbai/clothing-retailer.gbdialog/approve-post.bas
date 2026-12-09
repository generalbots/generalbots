' approve-post.bas — the human gate for the social queue (#3229)
'
' Approving is the human act the weekly draft AutoTask deliberately cannot do:
' this tool flips ONE draft from pending_approval to approved and counts it in
' the season row, which is the value the "Approved campaign posts" key result
' reads on its next checkpoint. It publishes nothing — publishing stays a manual
' step in the Social app, and `POST TO` is never called from this template.
'
' The UPDATE filter is `column=value` with a BARE value. The engine parses the
' condition, escapes the value and quotes it itself
' (`execute_filter::parse_filter_clause`), so `id='x'` would become
' `id = '''x'''` and match no row.

PARAM id AS STRING LIKE "post-Summer 2027-2026-12-06-1" DESCRIPTION "Id of the draft to approve (see the social-queue tool)"
DESCRIPTION "Approve one social draft and count it toward the season's approved posts. Does not publish."

season_name = "Summer 2027"
line_break = "\n"

drafts = FIND "retail_post", "season_name=" + season_name + " LIMIT 100"
found = 0
FOR EACH draft IN drafts
    IF STR(draft.id) = STR(id) AND STR(draft.status) = "pending_approval" THEN
        found = 1
    END IF
NEXT

IF found = 0 THEN
    TALK "No pending draft with id **" + STR(id) + "**. Run the social-queue tool to list the drafts waiting for approval."
    RETURN "not found"
END IF

UPDATE "retail_post", "id=" + STR(id), #{"status": "approved", "approved_by": STR(role), "approved_at": NOW_STR()}

seasons = FIND "retail_season", "name=" + season_name
IF COUNT(seasons) = 0 THEN
    TALK "Draft approved, but the season row is not readable, so the counter was not updated."
    RETURN "approved without counter"
END IF
season = seasons[0]
approved = CINT(VAL(season.approved_posts)) + 1
UPDATE "retail_season", "id=" + STR(season.id), #{"approved_posts": approved}

message = "Draft **" + STR(id) + "** approved. Season total: " + STR(approved) + " post(s) ready to publish." + line_break + "Publishing is still a manual step in the Social app."
TALK message

RETURN message
