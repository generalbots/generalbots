# Photos

Photos browses the signed-in user's Drive images, opens a real lightbox
preview, keeps albums as browser-local membership references, and supports the
photo editor's crop/adjust, Save, Save As and wallpaper paths without changing
the source image when a background is applied.

## Sample data

When demo seeding is enabled, the dedicated sample tenant receives three
deterministic 64×64 PNG objects under the sample user's user-scoped Drive
bucket, matching three `drive_files` metadata rows. The Photos client seeds one
browser-local album containing those same object keys for the sample user.
All writes are idempotent, branch/tenant scoped, contain no real PII or
secrets, and make no outbound or paid calls.

## Edit and save

Select **Edit photo** in the lightbox. **Crop** selects a centered square,
so a square photo keeps its original dimensions. Adjust brightness or contrast
and use **Compare** to inspect the uncropped original. **Save As** writes a
separate Drive file. Wait for confirmation before choosing **Set saved image
as background**. If scanning fails, the editor keeps the changes for retry.

Albums are local to your browser profile and account. Choose **Select**, pick
photos, then use **Review selection** and **Save as album**. Removing a photo
from an album leaves its Drive file intact. Switching accounts discards the
open editor and clears the selection.
