# =============================================================================
# General Bots — it — KYC & compliance review (#3080)
#
# One catalogue for the XRM contact KYC panel and the KYC app decision gate:
# risk score and its reasons, the reviewable documents, the explicit
# confirmation a decision needs, and the score column of Compliance Checks.
# =============================================================================

# -----------------------------------------------------------------------------
# Risk score and reasons
# -----------------------------------------------------------------------------

xrm-kyc-heading = KYC e conformità
xrm-kyc-risk-score = Punteggio di rischio
xrm-kyc-risk-low = Basso
xrm-kyc-risk-medium = Medio
xrm-kyc-risk-high = Alto
xrm-kyc-reasons = Motivi
xrm-kyc-no-reasons = Nessun segnale di rischio
xrm-kyc-reason-missing-legal-name = Nome legale mancante
xrm-kyc-reason-missing-tax-id = Codice fiscale mancante
xrm-kyc-reason-no-documents = Nessun documento d'identità registrato
xrm-kyc-reason-pending-documents = Documenti in attesa di verifica
xrm-kyc-reason-under-review = Caso in esame
xrm-kyc-reason-previous-rejection = Un caso precedente è stato rifiutato
xrm-kyc-reason-stored-score = La valutazione memorizzata ha aumentato il punteggio
xrm-kyc-reason-stored-risk-score = La valutazione memorizzata ha aumentato il punteggio
xrm-kyc-reason-unknown = Segnale di rischio

# -----------------------------------------------------------------------------
# Customer facts and documents
# -----------------------------------------------------------------------------
xrm-kyc-legal-name = Nome legale
xrm-kyc-tax-id = Codice fiscale
xrm-kyc-documents = Documenti
xrm-kyc-no-documents = Nessun documento d'identità registrato
xrm-kyc-cases = Verifiche
xrm-kyc-empty = Nessun caso KYC per questo contatto
xrm-kyc-request = Richiedi verifica dell'identità
xrm-kyc-request-document = Riferimento del documento (opzionale)
xrm-kyc-attach-image = Allega immagine del documento
xrm-kyc-upload-hint = L'immagine è salvata nel Drive del bot e collegata a questo contatto.
xrm-kyc-open-document = Apri file
xrm-kyc-open-failed = Impossibile aprire il file.
xrm-kyc-upload-failed = Impossibile caricare l'immagine.
xrm-kyc-reviewer-unknown = Revisore

# -----------------------------------------------------------------------------
# Decision and confirmation gate
# -----------------------------------------------------------------------------
xrm-kyc-approve = Approva
xrm-kyc-reject = Rifiuta
xrm-kyc-decided-by = Deciso da
xrm-kyc-decision-history = Cronologia delle decisioni
xrm-kyc-confirmation-note = Una decisione richiede conferma esplicita ed è registrata nella traccia di audit.
xrm-kyc-confirm-approve = Approvare questo caso KYC? La decisione è registrata nella cronologia del cliente.
xrm-kyc-reason-prompt = Motivo del rifiuto di questo caso KYC:
xrm-kyc-reason-required = Un rifiuto richiede un motivo.
xrm-kyc-approved = Utente approvato
xrm-kyc-rejected = Utente rifiutato
xrm-kyc-request-failed = Impossibile richiedere la verifica.
xrm-kyc-decision-failed = Impossibile registrare la decisione.
xrm-kyc-loading = Caricamento dati KYC…
xrm-kyc-unavailable = Dati KYC non disponibili

# -----------------------------------------------------------------------------
# Compliance Checks score column
# -----------------------------------------------------------------------------
compliance-col-score = Punteggio
xrm-kyc-history = Cronologia delle decisioni
xrm-kyc-history-empty = Nessuna decisione registrata per questo caso.

# -----------------------------------------------------------------------------
# KYC MVP flows: create case, review documents, signatures and certificates (#4749)
# -----------------------------------------------------------------------------
kyc-mvp-total = Totale
kyc-mvp-new-verification = Nuova verifica
kyc-mvp-create-verification-title = Nuova richiesta di verifica
kyc-mvp-legal-name = Nome legale
kyc-mvp-tax-id = Codice fiscale
kyc-mvp-email = Email
kyc-mvp-workflow-name = Nome flusso
kyc-mvp-document-type = Tipo di documento
kyc-mvp-document-number = Numero documento
kyc-mvp-document-name = Nome documento
kyc-mvp-document-expiry = Data di scadenza
kyc-mvp-document-image = Percorso prova
kyc-mvp-document-status = Stato documento
kyc-mvp-doc-none = Nessun documento
kyc-mvp-doc-passport = Passaporto
kyc-mvp-doc-national-id = Carta d'identità
kyc-mvp-doc-drivers-license = Patente
kyc-mvp-doc-proof-of-address = Prova di residenza
kyc-mvp-doc-selfie = Selfie
kyc-mvp-doc-business-registration = Registro imprese
kyc-mvp-doc-tax-id = Documento fiscale
kyc-mvp-doc-other = Altro
kyc-mvp-doc-contract = Contratto
kyc-mvp-doc-status-pending = In attesa
kyc-mvp-doc-status-verified = Verificato
kyc-mvp-doc-status-missing = Mancante
kyc-mvp-doc-status-expired = Scaduto
kyc-mvp-create = Crea
kyc-mvp-legal-name-required = Il nome legale è obbligatorio.
kyc-mvp-required-fields = Nome legale e numero documento sono obbligatori quando si allega un documento.
kyc-mvp-created = Richiesta di verifica creata.
kyc-mvp-create-failed = Impossibile creare la richiesta di verifica.
kyc-mvp-add-document = Aggiungi documento
kyc-mvp-add-document-title = Aggiungi documento di verifica
kyc-mvp-document-number-required = Il numero documento è obbligatorio.
kyc-mvp-document-added = Documento aggiunto.
kyc-mvp-document-failed = Impossibile aggiungere il documento.
kyc-mvp-flag = Segnala
kyc-mvp-flag-prompt = Motivo della segnalazione di questo caso:
kyc-mvp-flag-reason-required = Una segnalazione richiede un motivo.
kyc-mvp-flagged = Caso segnalato per revisione.
kyc-mvp-flag-failed = Impossibile segnalare il caso.
kyc-mvp-flagged-badge = Segnalato
kyc-mvp-flag-reason = Motivo segnalazione
kyc-mvp-liveness-score = Punteggio liveness
kyc-mvp-no-documents = Nessun documento presente
kyc-mvp-expires = Scade
kyc-mvp-open-evidence = Apri prova
kyc-mvp-new-signature = Nuova richiesta di firma
kyc-mvp-create-signature-title = Nuova richiesta di firma
kyc-mvp-signer-name = Nome firmatario
kyc-mvp-signer-email = Email firmatario
kyc-mvp-signer-required = Il nome del firmatario è obbligatorio.
kyc-mvp-signature-created = Richiesta di firma creata.
kyc-mvp-signature-create-failed = Impossibile creare la richiesta di firma.
kyc-mvp-sign = Firma
kyc-mvp-status-pending = In attesa
kyc-mvp-status-signed = Firmato
kyc-mvp-status-declined = Rifiutato
kyc-mvp-status-valid = Valido
kyc-mvp-status-revoked = Revocato
kyc-mvp-status-expired = Scaduto
kyc-mvp-status-rejected = Rifiutato
kyc-mvp-status-failed = Fallito
kyc-mvp-status-active = Attivo
kyc-mvp-issue-certificate = Emetti certificato
kyc-mvp-issue-certificate-title = Emetti certificato
kyc-mvp-subject = Soggetto
kyc-mvp-issuer = Emittente
kyc-mvp-serial = Seriale
kyc-mvp-issued = Emesso
kyc-mvp-valid-until = Valido fino al
kyc-mvp-validity-days = Periodo di validità (giorni)
kyc-mvp-days-30 = 30 giorni
kyc-mvp-days-90 = 90 giorni
kyc-mvp-days-180 = 180 giorni
kyc-mvp-days-365 = 365 giorni
kyc-mvp-subject-required = Il soggetto è obbligatorio.
kyc-mvp-certificate-issued = Certificato emesso.
kyc-mvp-certificate-failed = Impossibile emettere il certificato.
kyc-mvp-verify = Verifica
kyc-mvp-verify-valid = Il certificato è valido.
kyc-mvp-verify-invalid = Il certificato non è valido: {reason}
kyc-mvp-verify-failed = Impossibile verificare il certificato.
kyc-mvp-revoke = Revoca
kyc-mvp-revoke-confirm = Revocare questo certificato? Non potrà più essere verificato come valido.
kyc-mvp-revoked = Certificato revocato.
kyc-mvp-revoke-failed = Impossibile revocare il certificato.
kyc-mvp-certificate-renewed = Certificato rinnovato.
kyc-mvp-certificate-renew-failed = Impossibile rinnovare il certificato.
kyc-mvp-reason-expired = scaduto
kyc-mvp-reason-revoked = revocato
kyc-mvp-reason-invalid = non valido
