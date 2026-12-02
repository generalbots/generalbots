# =============================================================================
# General Bots — de — KYC & compliance review (#3080)
#
# One catalogue for the CRM contact KYC panel and the KYC app decision gate:
# risk score and its reasons, the reviewable documents, the explicit
# confirmation a decision needs, and the score column of Compliance Checks.
# =============================================================================

# -----------------------------------------------------------------------------
# Risk score and reasons
# -----------------------------------------------------------------------------

crm-kyc-heading = KYC und Compliance
crm-kyc-risk-score = Risikobewertung
crm-kyc-risk-low = Niedrig
crm-kyc-risk-medium = Mittel
crm-kyc-risk-high = Hoch
crm-kyc-reasons = Gründe
crm-kyc-no-reasons = Keine Risikosignale
crm-kyc-reason-missing-legal-name = Rechtlicher Name fehlt
crm-kyc-reason-missing-tax-id = Steuer-ID fehlt
crm-kyc-reason-no-documents = Kein Ausweisdokument hinterlegt
crm-kyc-reason-pending-documents = Dokumente warten auf Prüfung
crm-kyc-reason-under-review = Fall in Prüfung
crm-kyc-reason-previous-rejection = Ein früherer Fall wurde abgelehnt
crm-kyc-reason-stored-score = Gespeicherte Bewertung hat die Punktzahl erhöht
crm-kyc-reason-unknown = Risikosignal

# -----------------------------------------------------------------------------
# Customer facts and documents
# -----------------------------------------------------------------------------
crm-kyc-legal-name = Rechtlicher Name
crm-kyc-tax-id = Steuer-ID
crm-kyc-documents = Dokumente
crm-kyc-no-documents = Kein Ausweisdokument hinterlegt
crm-kyc-cases = Prüfungen
crm-kyc-empty = Noch kein KYC-Fall für diesen Kontakt
crm-kyc-request = Identitätsprüfung anfordern
crm-kyc-request-document = Dokumentreferenz (optional)
crm-kyc-attach-image = Ausweisbild anhängen
crm-kyc-upload-hint = Das Bild wird im Drive des Bots gespeichert und mit diesem Kontakt verknüpft.
crm-kyc-open-document = Datei öffnen
crm-kyc-open-failed = Die Datei konnte nicht geöffnet werden.
crm-kyc-upload-failed = Das Bild konnte nicht hochgeladen werden.
crm-kyc-reviewer-unknown = Prüfer

# -----------------------------------------------------------------------------
# Decision and confirmation gate
# -----------------------------------------------------------------------------
crm-kyc-approve = Genehmigen
crm-kyc-reject = Ablehnen
crm-kyc-decided-by = Entschieden von
crm-kyc-decision-history = Entscheidungsverlauf
crm-kyc-confirmation-note = Eine Entscheidung erfordert eine ausdrückliche Bestätigung und wird im Audit-Trail erfasst.
crm-kyc-confirm-approve = Diesen KYC-Fall genehmigen? Die Entscheidung wird in der Kundenchronik erfasst.
crm-kyc-reason-prompt = Grund für die Ablehnung dieses KYC-Falls:
crm-kyc-reason-required = Eine Ablehnung benötigt einen Grund.
crm-kyc-approved = Benutzer genehmigt
crm-kyc-rejected = Benutzer abgelehnt
crm-kyc-request-failed = Prüfung konnte nicht angefordert werden.
crm-kyc-decision-failed = Entscheidung konnte nicht erfasst werden.
crm-kyc-loading = KYC-Daten werden geladen…
crm-kyc-unavailable = KYC-Daten nicht verfügbar

# -----------------------------------------------------------------------------
# Compliance Checks score column
# -----------------------------------------------------------------------------
compliance-col-score = Bewertung
