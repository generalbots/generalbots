ALTER TABLE marketing_recipients
    ADD CONSTRAINT marketing_recipients_contact_id_fkey
    FOREIGN KEY (contact_id) REFERENCES xrm_contacts(id) ON DELETE CASCADE NOT VALID;
