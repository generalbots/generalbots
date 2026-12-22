-- Crystalize the complete RFC 5322/MIME EML snapshot of each campaign email.
-- The snapshot is self-contained: remote images are embedded as CID parts.
ALTER TABLE marketing_campaigns
    ADD COLUMN IF NOT EXISTS email_eml TEXT;

COMMENT ON COLUMN marketing_campaigns.email_eml IS
    'Complete RFC 5322/MIME EML snapshot of the campaign email, self-contained with remote images embedded as cid parts (open IETF format, not MSG).';
