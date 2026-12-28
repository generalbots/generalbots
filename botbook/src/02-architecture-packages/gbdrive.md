# GBDrive

Drive content normally lives in the branch workspace under the organization
bucket. Archived content lives in the sibling `{branch}.gbarchive` bucket,
with mirrored relative keys. The `BotDriveLocation::archive_bucket` resolver
keeps branch archives isolated from active `.gbdrive` content.
