# =============================================================================
# General Bots — de — KYC & compliance review (#3080)
#
# One catalogue for the XRM contact KYC panel and the KYC app decision gate:
# risk score and its reasons, the reviewable documents, the explicit
# confirmation a decision needs, and the score column of Compliance Checks.
# =============================================================================

# -----------------------------------------------------------------------------
# Risk score and reasons
# -----------------------------------------------------------------------------

xrm-kyc-heading = KYC und Compliance
xrm-kyc-risk-score = Risikobewertung
xrm-kyc-risk-low = Niedrig
xrm-kyc-risk-medium = Mittel
xrm-kyc-risk-high = Hoch
xrm-kyc-reasons = Gründe
xrm-kyc-no-reasons = Keine Risikosignale
xrm-kyc-reason-missing-legal-name = Rechtlicher Name fehlt
xrm-kyc-reason-missing-tax-id = Steuer-ID fehlt
xrm-kyc-reason-no-documents = Kein Ausweisdokument hinterlegt
xrm-kyc-reason-pending-documents = Dokumente warten auf Prüfung
xrm-kyc-reason-under-review = Fall in Prüfung
xrm-kyc-reason-previous-rejection = Ein früherer Fall wurde abgelehnt
xrm-kyc-reason-stored-score = Gespeicherte Bewertung hat die Punktzahl erhöht
xrm-kyc-reason-stored-risk-score = Gespeicherte Bewertung hat die Punktzahl erhöht
xrm-kyc-reason-unknown = Risikosignal

# -----------------------------------------------------------------------------
# Customer facts and documents
# -----------------------------------------------------------------------------
xrm-kyc-legal-name = Rechtlicher Name
xrm-kyc-tax-id = Steuer-ID
xrm-kyc-documents = Dokumente
xrm-kyc-no-documents = Kein Ausweisdokument hinterlegt
xrm-kyc-cases = Prüfungen
xrm-kyc-empty = Noch kein KYC-Fall für diesen Kontakt
xrm-kyc-request = Identitätsprüfung anfordern
xrm-kyc-request-document = Dokumentreferenz (optional)
xrm-kyc-attach-image = Ausweisbild anhängen
xrm-kyc-upload-hint = Das Bild wird im Drive des Bots gespeichert und mit diesem Kontakt verknüpft.
xrm-kyc-open-document = Datei öffnen
xrm-kyc-open-failed = Die Datei konnte nicht geöffnet werden.
xrm-kyc-upload-failed = Das Bild konnte nicht hochgeladen werden.
xrm-kyc-reviewer-unknown = Prüfer

# -----------------------------------------------------------------------------
# Decision and confirmation gate
# -----------------------------------------------------------------------------
xrm-kyc-approve = Genehmigen
xrm-kyc-reject = Ablehnen
xrm-kyc-decided-by = Entschieden von
xrm-kyc-decision-history = Entscheidungsverlauf
xrm-kyc-confirmation-note = Eine Entscheidung erfordert eine ausdrückliche Bestätigung und wird im Audit-Trail erfasst.
xrm-kyc-confirm-approve = Diesen KYC-Fall genehmigen? Die Entscheidung wird in der Kundenchronik erfasst.
xrm-kyc-reason-prompt = Grund für die Ablehnung dieses KYC-Falls:
xrm-kyc-reason-required = Eine Ablehnung benötigt einen Grund.
xrm-kyc-approved = Benutzer genehmigt
xrm-kyc-rejected = Benutzer abgelehnt
xrm-kyc-request-failed = Prüfung konnte nicht angefordert werden.
xrm-kyc-decision-failed = Entscheidung konnte nicht erfasst werden.
xrm-kyc-loading = KYC-Daten werden geladen…
xrm-kyc-unavailable = KYC-Daten nicht verfügbar

# -----------------------------------------------------------------------------
# Compliance Checks score column
# -----------------------------------------------------------------------------
compliance-col-score = Bewertung
xrm-kyc-history = Entscheidungsverlauf
xrm-kyc-history-empty = Für diesen Fall sind keine Entscheidungen erfasst.

# -----------------------------------------------------------------------------
# KYC MVP flows: create case, review documents, signatures and certificates (#4749)
# -----------------------------------------------------------------------------
kyc-mvp-total = Gesamt
kyc-mvp-new-verification = Neue Verifizierung
kyc-mvp-create-verification-title = Neue Verifizierungsanfrage
kyc-mvp-legal-name = Rechtlicher Name
kyc-mvp-tax-id = Steuer-ID
kyc-mvp-email = E-Mail
kyc-mvp-workflow-name = Workflow-Name
kyc-mvp-document-type = Dokumenttyp
kyc-mvp-document-number = Dokumentnummer
kyc-mvp-document-name = Dokumentname
kyc-mvp-document-expiry = Ablaufdatum
kyc-mvp-document-image = Nachweispfad
kyc-mvp-document-status = Dokumentstatus
kyc-mvp-doc-none = Noch kein Dokument
kyc-mvp-doc-passport = Reisepass
kyc-mvp-doc-national-id = Personalausweis
kyc-mvp-doc-drivers-license = Führerschein
kyc-mvp-doc-proof-of-address = Adressnachweis
kyc-mvp-doc-selfie = Selfie
kyc-mvp-doc-business-registration = Handelsregister
kyc-mvp-doc-tax-id = Steuerdokument
kyc-mvp-doc-other = Sonstiges
kyc-mvp-doc-contract = Vertrag
kyc-mvp-doc-status-pending = Ausstehend
kyc-mvp-doc-status-verified = Verifiziert
kyc-mvp-doc-status-missing = Fehlend
kyc-mvp-doc-status-expired = Abgelaufen
kyc-mvp-create = Erstellen
kyc-mvp-legal-name-required = Der rechtliche Name ist erforderlich.
kyc-mvp-required-fields = Rechtlicher Name und Dokumentnummer sind beim Anhängen eines Dokuments erforderlich.
kyc-mvp-created = Verifizierungsanfrage erstellt.
kyc-mvp-create-failed = Verifizierungsanfrage konnte nicht erstellt werden.
kyc-mvp-add-document = Dokument hinzufügen
kyc-mvp-add-document-title = Verifizierungsdokument hinzufügen
kyc-mvp-document-number-required = Die Dokumentnummer ist erforderlich.
kyc-mvp-document-added = Dokument hinzugefügt.
kyc-mvp-document-failed = Dokument konnte nicht hinzugefügt werden.
kyc-mvp-flag = Markieren
kyc-mvp-flag-prompt = Grund für die Markierung dieses Falls:
kyc-mvp-flag-reason-required = Eine Markierung erfordert einen Grund.
kyc-mvp-flagged = Fall zur Prüfung markiert.
kyc-mvp-flag-failed = Fall konnte nicht markiert werden.
kyc-mvp-flagged-badge = Markiert
kyc-mvp-flag-reason = Markierungsgrund
kyc-mvp-liveness-score = Liveness-Wert
kyc-mvp-no-documents = Keine Dokumente vorhanden
kyc-mvp-expires = Läuft ab
kyc-mvp-open-evidence = Nachweis öffnen
kyc-mvp-new-signature = Neue Signaturanfrage
kyc-mvp-create-signature-title = Neue Signaturanfrage
kyc-mvp-signer-name = Name des Unterzeichners
kyc-mvp-signer-email = E-Mail des Unterzeichners
kyc-mvp-signer-required = Der Name des Unterzeichners ist erforderlich.
kyc-mvp-signature-created = Signaturanfrage erstellt.
kyc-mvp-signature-create-failed = Signaturanfrage konnte nicht erstellt werden.
kyc-mvp-sign = Unterschreiben
kyc-mvp-status-pending = Ausstehend
kyc-mvp-status-signed = Unterschrieben
kyc-mvp-status-declined = Abgelehnt
kyc-mvp-status-valid = Gültig
kyc-mvp-status-revoked = Widerrufen
kyc-mvp-status-expired = Abgelaufen
kyc-mvp-status-rejected = Abgelehnt
kyc-mvp-status-failed = Fehlgeschlagen
kyc-mvp-status-active = Aktiv
kyc-mvp-issue-certificate = Zertifikat ausstellen
kyc-mvp-issue-certificate-title = Zertifikat ausstellen
kyc-mvp-subject = Inhaber
kyc-mvp-issuer = Aussteller
kyc-mvp-serial = Seriennummer
kyc-mvp-issued = Ausgestellt
kyc-mvp-valid-until = Gültig bis
kyc-mvp-validity-days = Gültigkeit (Tage)
kyc-mvp-days-30 = 30 Tage
kyc-mvp-days-90 = 90 Tage
kyc-mvp-days-180 = 180 Tage
kyc-mvp-days-365 = 365 Tage
kyc-mvp-subject-required = Der Inhaber ist erforderlich.
kyc-mvp-certificate-issued = Zertifikat ausgestellt.
kyc-mvp-certificate-failed = Zertifikat konnte nicht ausgestellt werden.
kyc-mvp-verify = Prüfen
kyc-mvp-verify-valid = Das Zertifikat ist gültig.
kyc-mvp-verify-invalid = Das Zertifikat ist ungültig: {reason}
kyc-mvp-verify-failed = Zertifikat konnte nicht geprüft werden.
kyc-mvp-revoke = Widerrufen
kyc-mvp-revoke-confirm = Dieses Zertifikat widerrufen? Es kann nicht mehr als gültig geprüft werden.
kyc-mvp-revoked = Zertifikat widerrufen.
kyc-mvp-revoke-failed = Zertifikat konnte nicht widerrufen werden.
kyc-mvp-certificate-renewed = Zertifikat erneuert.
kyc-mvp-certificate-renew-failed = Zertifikat konnte nicht erneuert werden.
kyc-mvp-reason-expired = abgelaufen
kyc-mvp-reason-revoked = widerrufen
kyc-mvp-reason-invalid = ungültig
