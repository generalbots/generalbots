# Snapchat

General Bots supports **Snapchat Ads** through the [Marketing API](https://developers.snap.com/api/marketing-api/).
It creates `SNAP_AD` creatives at `https://adsapi.snapchat.com/v1` using
`snapchat-marketing-api`. Campaign Studio has no organic Snapchat destination.

## Public Profiles

On 2026-12-28, Snap's [access guide](https://developers.snap.com/marketing-api/Public-Profile-API/GetStarted)
required an OAuth app on Snap's allowlist. Send the client ID to your Snap
contact for review. Keep the client secret private. Profile authorization
requires `snapchat-profile-api` and a separate connection from Ads.

[Profile asset management](https://developers.snap.com/marketing-api/Public-Profile-API/ProfileAssetManagement)
documents encrypted multipart uploads up to 1 GB and 5–300 second videos
for Stories and Spotlight. Long Stories split into Snaps. Spotlight descriptions
allow up to 160 characters. These are Snap API limits. General Bots has no
Public Profile uploader yet.

On 2026-12-31 we checked both guides again. Snap documents `POST` to
`/v1/public_profiles/{profile_id}/stories` and
`/v1/public_profiles/{profile_id}/spotlights` on `businessapi.snapchat.com`.
These endpoints require approved Public Profile access. The Ads connection
cannot grant it. Keep organic posting disabled in General Bots until a
separate connection can verify profile authorization and return a receipt.

See also [Snap for Business](https://forbusiness.snapchat.com/),
[Business Help](https://businesshelp.snapchat.com/) and
[Snap Kit](https://developers.snap.com/snap-kit) for client-side sharing.
