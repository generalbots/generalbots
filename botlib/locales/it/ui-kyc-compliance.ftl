# =============================================================================
# General Bots — it — KYC & compliance review (#3080)
#
# One catalogue for the CRM contact KYC panel and the KYC app decision gate:
# risk score and its reasons, the reviewable documents, the explicit
# confirmation a decision needs, and the score column of Compliance Checks.
# =============================================================================

# -----------------------------------------------------------------------------
# Risk score and reasons
# -----------------------------------------------------------------------------

crm-kyc-heading = KYC e conformità
crm-kyc-risk-score = Punteggio di rischio
crm-kyc-risk-low = Basso
crm-kyc-risk-medium = Medio
crm-kyc-risk-high = Alto
crm-kyc-reasons = Motivi
crm-kyc-no-reasons = Nessun segnale di rischio
crm-kyc-reason-missing-legal-name = Nome legale mancante
crm-kyc-reason-missing-tax-id = Codice fiscale mancante
crm-kyc-reason-no-documents = Nessun documento d'identità registrato
crm-kyc-reason-pending-documents = Documenti in attesa di verifica
crm-kyc-reason-under-review = Caso in esame
crm-kyc-reason-previous-rejection = Un caso precedente è stato rifiutato
crm-kyc-reason-stored-score = La valutazione memorizzata ha aumentato il punteggio
crm-kyc-reason-unknown = Segnale di rischio

# -----------------------------------------------------------------------------
# Customer facts and documents
# -----------------------------------------------------------------------------
crm-kyc-legal-name = Nome legale
crm-kyc-tax-id = Codice fiscale
crm-kyc-documents = Documenti
crm-kyc-no-documents = Nessun documento d'identità registrato
crm-kyc-cases = Verifiche
crm-kyc-empty = Nessun caso KYC per questo contatto
crm-kyc-request = Richiedi verifica dell'identità
crm-kyc-request-document = Riferimento del documento (opzionale)
crm-kyc-attach-image = Allega immagine del documento
crm-kyc-upload-hint = L'immagine è salvata nel Drive del bot e collegata a questo contatto.
crm-kyc-open-document = Apri file
crm-kyc-open-failed = Impossibile aprire il file.
crm-kyc-upload-failed = Impossibile caricare l'immagine.
crm-kyc-reviewer-unknown = Revisore

# -----------------------------------------------------------------------------
# Decision and confirmation gate
# -----------------------------------------------------------------------------
crm-kyc-approve = Approva
crm-kyc-reject = Rifiuta
crm-kyc-decided-by = Deciso da
crm-kyc-decision-history = Cronologia delle decisioni
crm-kyc-confirmation-note = Una decisione richiede conferma esplicita ed è registrata nella traccia di audit.
crm-kyc-confirm-approve = Approvare questo caso KYC? La decisione è registrata nella cronologia del cliente.
crm-kyc-reason-prompt = Motivo del rifiuto di questo caso KYC:
crm-kyc-reason-required = Un rifiuto richiede un motivo.
crm-kyc-approved = Utente approvato
crm-kyc-rejected = Utente rifiutato
crm-kyc-request-failed = Impossibile richiedere la verifica.
crm-kyc-decision-failed = Impossibile registrare la decisione.
crm-kyc-loading = Caricamento dati KYC…
crm-kyc-unavailable = Dati KYC non disponibili

# -----------------------------------------------------------------------------
# Compliance Checks score column
# -----------------------------------------------------------------------------
compliance-col-score = Punteggio
