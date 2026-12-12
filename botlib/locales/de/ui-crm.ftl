# =============================================================================
# General Bots — de — CRM
#
# Split from ui.ftl (#2087). English is the source of truth: author keys in
# botlib/locales/en/ and never define the same key in two files.
# =============================================================================

# =============================================================================
# CRM
# =============================================================================
# -----------------------------------------------------------------------------
# CRM Navigation & General
# -----------------------------------------------------------------------------
crm-title = CRM
crm-pipeline = Pipeline
crm-leads = Führt
crm-opportunities = Chancen
crm-accounts = Konten
crm-contacts = Kontakte
crm-activities = Aktivitäten

# -----------------------------------------------------------------------------
# CRM Entities
# -----------------------------------------------------------------------------
crm-lead = Führen
crm-lead-desc = Unqualifizierter Interessent
crm-opportunity = Gelegenheit
crm-opportunity-desc = Qualifizierte Verkaufsmöglichkeit
crm-account = Konto
crm-account-desc = Unternehmen oder Organisation
crm-contact = Kontakt
crm-contact-desc = Person auf einem Konto
crm-activity = Aktivität
crm-activity-desc = Aufgabe, Anruf oder E-Mail

# -----------------------------------------------------------------------------
# CRM Actions
# -----------------------------------------------------------------------------
crm-qualify = Qualifizieren
crm-convert = Konvertieren
crm-won = Gewonnen
crm-lost = Verloren
crm-new-lead = Neuer Lead
crm-new-opportunity = Neue Chance
crm-new-account = Neues Konto
crm-new-contact = Neuer Kontakt

# -----------------------------------------------------------------------------
# CRM Fields
# -----------------------------------------------------------------------------
crm-stage = Bühne
crm-value = Wert
crm-probability = Wahrscheinlichkeit
crm-close-date = Schlusstermin
crm-company = Unternehmen
crm-phone = Telefon
crm-email = E-Mail
crm-source = Quelle
crm-owner = Besitzer

# -----------------------------------------------------------------------------
# CRM Pipeline Stages
# -----------------------------------------------------------------------------
crm-pipeline-new = Neu
crm-pipeline-contacted = Kontaktiert
crm-pipeline-qualified = Qualifiziert
crm-pipeline-proposal = Vorschlag
crm-pipeline-negotiation = Verhandlung
crm-pipeline-closed-won = Geschlossen und gewonnen
crm-pipeline-closed-lost = Geschlossen, verloren

# -----------------------------------------------------------------------------
# CRM Stats & Metrics
# -----------------------------------------------------------------------------
crm-subtitle = Verwalten Sie Leads, Chancen und Kunden
crm-stage-lead = Führen
crm-stage-qualified = Qualifiziert
crm-stage-proposal = Vorschlag
crm-stage-negotiation = Verhandlung
crm-stage-won = Gewonnen
crm-stage-lost = Verloren
crm-conversion-rate = Conversion-Rate
crm-pipeline-value = Pipeline-Wert
crm-avg-deal = Durchschnittliche Dealgröße
crm-won-month = Diesen Monat gewonnen

# -----------------------------------------------------------------------------
# CRM Empty States
# -----------------------------------------------------------------------------
crm-no-leads = Keine Leads gefunden
crm-no-opportunities = Keine Möglichkeiten gefunden
crm-no-accounts = Keine Konten gefunden
crm-no-contacts = Keine Kontakte gefunden
crm-drag-hint = Ziehen Sie Karten, um die Stufe zu ändern

# CRM / Mail / Campaigns integration keys
crm-compose-email = E-Mail verfassen
crm-send-email = E-Mail senden
mail-snooze = Schlummern
mail-snooze-later-today = Später heute (18:00 Uhr)
mail-snooze-tomorrow = Morgen (8:00 Uhr)
mail-snooze-next-week = Nächste Woche (Mo 8:00 Uhr)
mail-crm-log = Melden Sie sich bei CRM an
mail-crm-create-lead = Lead erstellen
mail-add-to-list = Zur Liste hinzufügen
campaign-send-email = E-Mail senden
crm-add-lead = Add Lead
crm-audit-title = Audit trail
crm-campaigns = Campaigns
crm-col-account = Account
crm-col-actions = Actions
crm-col-city = City
crm-col-close = Expected Close
crm-col-close-date = Expected Close
crm-col-contact = Contact
crm-col-contacts = Deals
crm-col-customer = Customer
crm-col-delivery = Delivery
crm-col-email = Email
crm-col-industry = Industry
crm-col-items = Items
crm-col-name = Name
crm-col-number = Number
crm-col-owner = Owner
crm-col-phone = Phone
crm-col-probability = Probability
crm-col-revenue = Annual Revenue
crm-col-source = Source
crm-col-stage = Stage
crm-col-status = Status
crm-col-title = Title
crm-col-total = Total
crm-col-valid-until = Valid until
crm-col-value = Value
crm-create-lead = Create Contact
crm-currency = Currency
crm-deals = Deals
crm-estimated-value = Estimated Value
crm-filter-all = All
crm-filter-lost = Lost
crm-filter-negotiation = Negotiation
crm-filter-new = New
crm-filter-proposal = Proposal
crm-filter-qualified = Qualified
crm-filter-won = Won
crm-first-name = First Name
crm-job-title = Job Title
crm-last-name = Last Name
crm-loading = Loading…
crm-new = New
crm-new-deal = New Deal
crm-notes = Notes
crm-orders = Orders
crm-quotes = Quotes & Orders
crm-search-placeholder-deals = Search deals, accounts...
crm-source-cold-call = Cold Call
crm-source-email = Email Campaign
crm-source-event = Event/Conference
crm-source-linkedin = LinkedIn
crm-source-other = Other
crm-source-partner = Partner
crm-source-referral = Referral
crm-source-website = Website
crm-this-month = Won This Month
crm-total-value = Total Pipeline Value

# semantic i18n key (#2542)
crm-filter-opportunities-placeholder = Chancen filtern…
crm-filter-deals-placeholder = Deals filtern…
crm-filter-accounts-placeholder = Konten filtern…
crm-filter-contacts-placeholder = Kontakte filtern…
crm-filter-campaigns-placeholder = Kampagnen filtern…

# semantic i18n key (#2542)
crm-placeholder-email = max@unternehmen.de
crm-placeholder-deal-lost-reason = Wann der Deal verloren wurde
crm-placeholder-first-name = Max
crm-placeholder-last-name = Mustermann
crm-placeholder-phone = +49 151 12345678
crm-placeholder-company-name = Firmenname
crm-placeholder-job-title = CEO, Manager usw.
crm-placeholder-amount = 0,00
crm-placeholder-lead-lost-reason = Warum dieser Lead kalt wurde
crm-placeholder-lead-notes = Zusätzliche Informationen zu diesem Lead...
crm-placeholder-website = https://

# semantic i18n key (#2542)
crm-placeholder-search-contacts = Kontakte suchen...

# Chat header / app chrome (#2542)
crm-lost-reason-title = Warum wurde der Deal verloren?

# -----------------------------------------------------------------------------
# #2328 — loading / empty / error state copy
# -----------------------------------------------------------------------------
crm-opps-empty-title = Noch keine Verkaufschancen
crm-opps-empty-desc = Eine Verkaufschance verfolgt einen möglichen Verkauf vom Erstkontakt bis zum Abschluss.
crm-opps-empty-action = Verkaufschance erstellen
crm-deals-empty-title = Noch keine Abschlüsse
crm-deals-empty-desc = Abschlüsse aller Phasen erscheinen hier mit Betrag und Verantwortlichem.
crm-deals-empty-action = Abschluss hinzufügen
crm-accounts-empty-title = Noch keine Unternehmen
crm-accounts-empty-desc = Ein Unternehmen ist eine Firma, an die Sie verkaufen. Kontakte und Abschlüsse sind dort gruppiert.
crm-accounts-empty-action = Unternehmen hinzufügen
crm-contacts-empty-title = Noch keine Kontakte
crm-contacts-empty-desc = Personen, mit denen Sie sprechen, stehen hier: Name, E-Mail, Telefon und zugehöriges Unternehmen.
crm-contacts-empty-action = Kontakt hinzufügen
crm-campaigns-empty-title = Noch keine Kampagnen
crm-campaigns-empty-desc = Eine Kampagne bündelt die Ansprache, die Interessenten in die Pipeline bringt.
crm-campaigns-empty-action = Kampagne erstellen

# -----------------------------------------------------------------------------
# #2328 — audit drawer + campaign metrics state copy
# -----------------------------------------------------------------------------
crm-audit-empty = Noch keine Audit-Einträge
crm-audit-unavailable = Audit nicht verfügbar ({ $status })
crm-campaign-metrics-sent = Gesendet { $sent } · zugestellt { $delivered } · geöffnet { $opened } · angeklickt { $clicked }
crm-revenue-detail = Replies: { $reply } · Unsubscribes: { $unsubscribe } · Bounces: { $bounce } · Complaints: { $complaint } · Skips: { $skip }
crm-revenue-influenced = Influenced deals: { $deals } · won: { $won }
crm-revenue-unattributed = Unattributed touches: { $count }
crm-revenue-unavailable = Revenue attribution is unavailable.
crm-revenue-note-unattributed = Some touches could not be attributed to a campaign.
crm-revenue-note-unknown = Some events use an unrecognised type.
crm-revenue-note-incomplete-money = Revenue is omitted because deal values are incomplete or mixed.
crm-revenue-note-no-cohort = Conversion rate is unavailable without a deal cohort.
crm-revenue-note-roi = ROI is not reported because campaign budget is not reconciled.

# #3071 — deal attachments.
crm-attachments = Anhänge
crm-attachment-add = Datei hinzufügen
crm-attachment-empty = Noch keine Anhänge
crm-attachment-delete = Anhang löschen

# #3077 — quote raised from a deal.
crm-quote-new = Neues Angebot
crm-quote-from-deal = Deal
crm-quote-no-deal = Kein Deal
crm-order-new = Neue Bestellung
crm-order-create-failed = Das Dokument konnte nicht erstellt werden.

# -----------------------------------------------------------------------------
# #3317 — typed CRM custom fields
# -----------------------------------------------------------------------------
crm-custom-fields = Benutzerdefinierte Felder
crm-custom-fields-hint = Typisierte Zusatzfelder zu diesem Datensatz; unbekannte Altlast-Schlüssel bleiben erhalten.
crm-cf-kind = Art
crm-cf-stage-focus = Phasenfokus
crm-cf-sector-focus = Branchenfokus
crm-cf-cheque-min = Scheck-Minimum
crm-cf-cheque-max = Scheck-Maximum
crm-cf-email-role = E-Mail-Rolle
crm-cf-deadline = Frist
crm-cf-do-not-contact = Nicht kontaktieren
crm-cf-legacy-source = Alte Quelle
crm-cf-opt-client = Kunde
crm-cf-opt-prospect = Interessent
crm-cf-opt-partner = Partner
crm-cf-opt-vendor = Lieferant
crm-cf-opt-other = Sonstiges
crm-cf-opt-work = Arbeit
crm-cf-opt-personal = Privat
crm-cf-opt-billing = Abrechnung
crm-cf-choose = Auswählen…
crm-cf-error-number = Geben Sie eine gültige Zahl ein.
crm-cf-error-date = Geben Sie ein gültiges Datum ein (JJJJ-MM-TT).
crm-cf-error-select = Wählen Sie eine der aufgeführten Optionen.
crm-cf-error-text = Geben Sie einen gültigen Wert ein.
crm-cf-error-boolean = Geben Sie wahr oder falsch ein.
crm-cf-error-too-long = Der Wert ist zu lang.
crm-cf-error-invalid = Ungültiger Wert.
