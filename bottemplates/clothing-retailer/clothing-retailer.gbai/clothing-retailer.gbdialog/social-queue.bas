' social-queue.bas — list the drafts waiting for a human (#3229)
'
' Read-only. The weekly AutoTask writes drafts; this tool is how a person sees
' them in chat and picks the id to approve with `approve-post`. Nothing here can
' publish anything.

DESCRIPTION "List this season's social drafts that are still waiting for a human approval."

season_name = "Summer 2027"
line_break = "\n"

drafts = FIND "retail_post", "season_name=" + season_name + " LIMIT 100"
IF COUNT(drafts) = 0 THEN
    TALK "No draft exists for " + season_name + " yet. Run **Draft this week's social queue** first."
    RETURN "empty"
END IF

pending = 0
listing = "Social queue — " + season_name + line_break
FOR EACH draft IN drafts
    IF STR(draft.status) = "pending_approval" THEN
        pending = pending + 1
        listing = listing + "- " + STR(draft.id) + " · " + STR(draft.channel) + " · for " + STR(draft.scheduled_for) + line_break
        listing = listing + "  " + STR(draft.body) + line_break
    END IF
NEXT

IF pending = 0 THEN
    TALK "Every draft for " + season_name + " has been reviewed. Nothing is waiting."
    RETURN "none pending"
END IF

listing = listing + line_break + STR(pending) + " draft(s) waiting. Approve one with the approve-post tool and its id; publishing stays manual in the Social app."
TALK listing

RETURN listing
