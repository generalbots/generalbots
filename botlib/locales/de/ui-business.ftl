# =============================================================================
# General Bots — de — Billing, products and tickets
#
# Split from ui.ftl (#2087). English is the source of truth: author keys in
# botlib/locales/en/ and never define the same key in two files.
# =============================================================================

# -----------------------------------------------------------------------------
# Analytics (additional UI keys)
# -----------------------------------------------------------------------------
analytics-dashboard-title = Analytics-Dashboard
analytics-last-hour = Letzte Stunde
analytics-last-6h = Letzte 6 Stunden
analytics-last-24h = Letzte 24 Stunden
analytics-last-7d = Letzte 7 Tage
analytics-last-30d = Letzte 30 Tage

# =============================================================================
# Billing
# =============================================================================
# -----------------------------------------------------------------------------
# Billing Navigation & General
# -----------------------------------------------------------------------------
billing-title = Abrechnung
billing-invoices = Rechnungen
billing-payments = Zahlungen
billing-quotes = Zitate
billing-dashboard = Armaturenbrett

# -----------------------------------------------------------------------------
# Billing Entities
# -----------------------------------------------------------------------------
billing-invoice = Rechnung
billing-invoice-desc = Rechnung an den Kunden
billing-payment = Zahlung
billing-payment-desc = Zahlung erhalten
billing-quote = Zitat
billing-quote-desc = Preisangebot

# -----------------------------------------------------------------------------
# Billing Status
# -----------------------------------------------------------------------------
billing-due-date = Fälligkeitsdatum
billing-overdue = Überfällig
billing-paid = Bezahlt
billing-pending = Ausstehend
billing-draft = Entwurf
billing-sent = Gesendet
billing-partial = Teilweise
billing-cancelled = Abgesagt

# -----------------------------------------------------------------------------
# Billing Actions
# -----------------------------------------------------------------------------
billing-new-invoice = Neue Rechnung
billing-new-quote = Neues Zitat
billing-new-payment = Neue Zahlung
billing-send-invoice = Rechnung senden
billing-record-payment = Zahlung aufzeichnen
billing-mark-paid = Als bezahlt markieren
billing-void = Nichtig

# -----------------------------------------------------------------------------
# Billing Fields
# -----------------------------------------------------------------------------
billing-amount = Betrag
billing-tax = Steuer
billing-subtotal = Zwischensumme
billing-total = Insgesamt
billing-discount = Rabatt
billing-line-items = Werbebuchungen
billing-add-item = Artikel hinzufügen
billing-remove-item = Artikel entfernen
billing-customer = Kunde
billing-issue-date = Ausgabedatum
billing-payment-terms = Zahlungsbedingungen
billing-notes = Notizen
billing-invoice-number = Rechnungsnummer
billing-quote-number = Angebotsnummer

# -----------------------------------------------------------------------------
# Billing Reports
# -----------------------------------------------------------------------------
billing-revenue = Einnahmen
billing-outstanding = Hervorragend
billing-this-month = Diesen Monat
billing-last-month = Letzten Monat
billing-total-paid = Gesamtbezahlt
billing-total-overdue = Total überfällig
billing-subtitle = Rechnungen, Zahlungen und Angebote
billing-revenue-month = Umsatz in diesem Monat
billing-total-revenue = Gesamtumsatz
billing-paid-month = Diesen Monat bezahlt

# -----------------------------------------------------------------------------
# Billing Empty States
# -----------------------------------------------------------------------------
billing-no-invoices = Keine Rechnungen gefunden
billing-no-payments = Keine Zahlungen gefunden
billing-no-quotes = Keine Zitate gefunden

# =============================================================================
# Products
# =============================================================================
# -----------------------------------------------------------------------------
# Products Navigation & General
# -----------------------------------------------------------------------------
products-title = Produkte
products-catalog = Katalog
products-services = Dienstleistungen
products-price-lists = Preislisten
products-inventory = Inventar

# -----------------------------------------------------------------------------
# Products Entities
# -----------------------------------------------------------------------------
products-product = Produkt
products-product-desc = Physisches oder digitales Produkt
products-service = Service
products-service-desc = Serviceangebot
products-price-list = Preisliste
products-price-list-desc = Preisstufen

# -----------------------------------------------------------------------------
# Products Actions
# -----------------------------------------------------------------------------
products-new-product = Neues Produkt
products-new-service = Neuer Dienst
products-new-price-list = Neue Preisliste
products-new-pricelist = Neue Preisliste
products-edit-product = Produkt bearbeiten
products-duplicate = Duplizieren

# -----------------------------------------------------------------------------
# Products Fields
# -----------------------------------------------------------------------------
products-sku = Artikelnummer
products-category = Kategorie
products-price = Preis
products-unit = Einheit
products-stock = Lager
products-cost = Kosten
products-margin = Marge
products-barcode = Barcode

# -----------------------------------------------------------------------------
# Products Status
# -----------------------------------------------------------------------------
products-in-stock = Auf Lager
products-out-of-stock = Ausverkauft
products-low-stock = Geringer Lagerbestand
products-active = Aktiv
products-inactive = Inaktiv
products-featured = Hervorgehoben
products-archived = Archiviert

# -----------------------------------------------------------------------------
# Products Stats & Metrics
# -----------------------------------------------------------------------------
products-subtitle = Verwalten Sie Produkte, Dienstleistungen und Preise
products-items = Produkte
products-pricelists = Preislisten
products-total-products = Gesamtprodukte
products-total-services = Gesamtleistungen

# -----------------------------------------------------------------------------
# Products Empty States
# -----------------------------------------------------------------------------
products-no-products = Keine Produkte gefunden
products-no-services = Keine Dienste gefunden
products-no-price-lists = Keine Preislisten gefunden

# =============================================================================
# Tickets (Support Cases)
# =============================================================================
# -----------------------------------------------------------------------------
# Tickets Navigation & General
# -----------------------------------------------------------------------------
tickets-title = Tickets
tickets-cases = Fälle
tickets-open = Offen
tickets-closed = Geschlossen
tickets-all = Alle Tickets
tickets-my-tickets = Meine Tickets

# -----------------------------------------------------------------------------
# Tickets Entities
# -----------------------------------------------------------------------------
tickets-case = Fall
tickets-case-desc = Support-Ticket
tickets-resolution = Auflösung
tickets-resolution-desc = Von der KI vorgeschlagene Lösung

# -----------------------------------------------------------------------------
# Tickets Priority
# -----------------------------------------------------------------------------
tickets-priority = Priorität
tickets-priority-low = Niedrig
tickets-priority-medium = Mittel
tickets-priority-high = Hoch
tickets-priority-urgent = Dringend

# -----------------------------------------------------------------------------
# Tickets Status
# -----------------------------------------------------------------------------
tickets-status = Status
tickets-status-new = Neu
tickets-status-open = Offen
tickets-status-pending = Ausstehend
tickets-status-resolved = Gelöst
tickets-status-closed = Geschlossen
tickets-status-on-hold = In der Warteschleife

# -----------------------------------------------------------------------------
# Tickets Actions
# -----------------------------------------------------------------------------
tickets-new-ticket = Neues Ticket
tickets-assign = Zuweisen
tickets-reassign = Neu zuweisen
tickets-escalate = Eskalieren
tickets-resolve = Lösen
tickets-reopen = Wieder öffnen
tickets-close = Schließen
tickets-merge = Zusammenführen

# -----------------------------------------------------------------------------
# Tickets Fields
# -----------------------------------------------------------------------------
tickets-subject = Betreff
tickets-description = Beschreibung
tickets-category = Kategorie
tickets-assigned = Zugewiesen an
tickets-unassigned = Nicht zugewiesen
tickets-created = Erstellt
tickets-updated = Aktualisiert
tickets-response-time = Reaktionszeit
tickets-resolution-time = Lösungszeit
tickets-customer = Kunde
tickets-internal-notes = Interne Notizen
tickets-attachments = Anhänge

# -----------------------------------------------------------------------------
# Tickets AI Features
# -----------------------------------------------------------------------------
tickets-ai-suggestion = KI-Vorschlag
tickets-apply-suggestion = Vorschlag anwenden
tickets-ai-summary = KI-Zusammenfassung
tickets-similar-tickets = Ähnliche Tickets
tickets-suggested-articles = Empfohlene Artikel

# -----------------------------------------------------------------------------
# Tickets Empty States
# -----------------------------------------------------------------------------
tickets-no-tickets = Keine Tickets gefunden
tickets-no-open = Keine offenen Tickets
tickets-no-closed = Keine geschlossenen Tickets
common-no = No
common-yes = Yes
products-billing-cycle = Billing Cycle
products-billing-type = Billing Type *
products-cat-all = All Categories
products-cat-consulting = Consulting
products-cat-development = Development
products-cat-hardware = Hardware
products-cat-implementation = Implementation
products-cat-maintenance = Maintenance
products-cat-other = Other
products-cat-software = Software
products-cat-subscription = Subscription
products-cat-support = Support
products-cat-training = Training
products-col-actions = Actions
products-col-currency = Currency
products-col-default = Default
products-col-description = Description
products-col-items = Items
products-col-name = Name
products-col-price = Price
products-col-status = Status
products-col-type = Type
products-col-unit = Unit
products-col-valid-from = Valid From
products-col-valid-to = Valid To
products-create = Create Product
products-create-service = Create Service
products-currency-all = All Currencies
products-cycle-annually = Annually
products-cycle-monthly = Monthly
products-cycle-quarterly = Quarterly
products-description = Description
products-image = Product Image
products-max-hours = Max. Hours (estimate)
products-min-hours = Min. Hours
products-name = Product Name *
products-create-admin-required = Nur Administratoren können Produkte, Dienstleistungen, Preislisten und Kategorien hinzufügen.
products-new = New Product
products-pricelist-create = Create Price List
products-pricelist-currency = Currency
products-pricelist-description = Description
products-pricelist-markup = Default Markup %
products-pricelist-discount = Rabatt %
products-pricelist-saved = Preisliste gespeichert
products-pricelist-save-failed = Preisliste konnte nicht gespeichert werden
products-pricelist-name = Price List Name *
products-pricelist-type = Price List Type
products-pricelist-type-contract = Contract
products-pricelist-type-promotional = Promotional
products-pricelist-type-standard = Standard
products-pricelist-valid-from = Valid From
products-pricelist-valid-until = Valid Until
products-search-placeholder = Search products, services...
products-select-category = Select category...
products-select-type = Select type...
products-service-name = Service Name *
products-status = Status
products-status-active = Active
products-status-all = All
products-status-inactive = Inactive
products-taxable = Taxable
products-trial-days = Trial Period (days)
products-type-all = All Types
products-type-fixed = Fixed Price
products-type-hourly = Hourly Rate
products-type-recurring = Recurring (Subscription)
products-unit-day = Per Day
products-unit-hour = Hour
products-unit-license = License
products-unit-month = Month
products-unit-project = Per Project
products-unit-seat = Seat
products-unit-unit = Unit
products-unit-year = Year
products-upload-image = Click to upload image
products-update = Produkt aktualisieren
products-updated-success = Produkt aktualisiert
products-update-failed = Produkt konnte nicht aktualisiert werden
products-created-success = Produkt erstellt
products-create-failed = Produkt konnte nicht gespeichert werden
products-stock-quantity = Lagerbestand
products-low-stock-threshold = Schwellenwert für geringen Bestand
products-tax-rate = Steuersatz (%)

# semantic i18n key (#2542)
billing-placeholder-invoice-amount = 0,00 €
billing-placeholder-amount = 0,00
billing-placeholder-reference = Transaktions-ID, Schecknr. usw.
billing-placeholder-payment-notes = Zusätzliche Zahlungsnotizen...
products-placeholder-service-name = z. B. Technische Beratung
products-placeholder-service-description = Beschreiben Sie das Serviceangebot...
products-placeholder-price = 0,00
products-placeholder-trial-days = 0
products-placeholder-min-hours = 1
products-placeholder-max-hours = 40
products-placeholder-pricelist-name = z. B. Standardpreise 2026
products-placeholder-pricelist-description = Beschreibung der Preisliste...
products-placeholder-markup = 0,00
products-placeholder-product-name = Produktname eingeben
products-placeholder-sku = PRD-001
products-placeholder-product-description = Produktbeschreibung...
products-placeholder-cost = 0,00
# semantic i18n key (#2542)
billing-notes-placeholder = Zusätzliche Hinweise für den Kunden...
billing-invoice-notes-placeholder = Zahlungsanweisungen oder zusätzliche Hinweise...
billing-remove-line-item = Position entfernen
billing-line-description = Beschreibung
billing-line-quantity = Menge
billing-line-unit-price = Stückpreis
billing-line-total = Zeilensumme
billing-line-total-amount = Zeilensumme: {amount}

# -----------------------------------------------------------------------------
# #2328 — loading / empty / error state copy
# -----------------------------------------------------------------------------
products-state-empty-title = Noch keine Produkte
products-state-empty-desc = Produkte, die Sie dem Katalog hinzufügen, erscheinen hier und sind verkaufsbereit.
products-state-empty-action = Erstes Produkt hinzufügen
products-state-empty-services-title = Noch keine Dienstleistungen
products-state-empty-services-desc = Angebotene Dienstleistungen erscheinen hier mit Preis und Einheit.
products-state-empty-services-action = Erste Dienstleistung hinzufügen
products-state-empty-pricelists-title = Noch keine Preislisten
products-state-empty-pricelists-desc = Eine Preisliste gruppiert Produkte unter einer Währung und einem Gültigkeitszeitraum.
products-state-empty-pricelists-action = Preisliste erstellen
billing-payments-empty-title = Noch keine Zahlungen erfasst
billing-payments-empty-desc = Zahlungen, die Sie zu einer Rechnung erfassen, erscheinen hier mit Art und Datum.
billing-quotes-empty-title = Noch keine Angebote
billing-quotes-empty-desc = Senden Sie einem Kunden ein Angebot; es wird hier bis zur Annahme verfolgt.
billing-inventory-empty-title = Noch keine Lagergüter
billing-inventory-empty-desc = Lagerartikel und ihr Bestand erscheinen hier, sobald Sie sie anlegen.
billing-gl-empty-title = Noch keine Sachkonten
billing-gl-empty-desc = Jede Buchung braucht ein Konto. Legen Sie sie an, um Saldenliste und Abschlüsse zu erstellen.
billing-procurement-empty-title = Noch keine Bestellungen
billing-procurement-empty-desc = Bestellungen bei Lieferanten werden hier bis zum Wareneingang verfolgt.

billing-invoice-required = Wählen Sie ein Konto und fügen Sie mindestens eine Position hinzu.
billing-invoice-saving = Rechnung wird gespeichert...
billing-invoice-save-failed = Rechnung konnte nicht gespeichert werden
billing-invoice-operation-conflict = Diese Rechnung wurde bereits mit anderen Werten gespeichert. Öffnen Sie das Formular erneut, um sie zu bearbeiten.
billing-invoice-saved-sending = Rechnung gespeichert. Wird gesendet...
billing-invoice-saved-send-failed = Die Rechnung wurde als {number} gespeichert, konnte aber nicht gesendet werden. Verwenden Sie Create & Send, um erneut zu senden, ohne eine weitere Rechnung zu speichern.
billing-quote-required = Wählen Sie ein Konto aus und fügen Sie mindestens eine Position hinzu.
billing-quote-saving = Angebot wird gespeichert...
billing-quote-save-failed = Angebot konnte nicht gespeichert werden

# #3363 — suite audit: explicit empty/denied/unavailable states and mobile recovery.
analytics-tab-product = Produkt
analytics-tab-operations = Betrieb
analytics-views-aria = Analyseansichten

# #3511-#3514 contextual handoff and app review panes
billing-balance-title = Rechnungsbilanz prüfen
billing-review-balance = Saldo prüfen
billing-balance = Saldo
billing-applied = Angerechnet
billing-payment-history = Zahlungsverlauf
billing-payment-filter = Zahlungen filtern
billing-payment-history-empty = Noch keine Zahlungen zu dieser Rechnung.
billing-reversed = Storniert
billing-reversed-amount = Storniert {amount}
billing-failed = Fehlgeschlagen
billing-allocate-title = Zahlung zuordnen
billing-allocate-amount = Zuzuordnender Betrag
billing-allocate-confirm = Zuordnung bestätigen
billing-allocate-preview-empty = Geben Sie einen Betrag ein, um den neuen Saldo zu sehen.
billing-allocate-invalid = Geben Sie einen Betrag größer als null ein.
billing-allocate-over = Das überschreitet den offenen Saldo von {balance}. Reduzieren Sie ihn vor der Bestätigung.
billing-allocate-preview = Saldo nach Zuordnung: {balance} (vorher {before}).
billing-allocate-checking = Neueste Rechnung wird geprüft…
billing-allocate-stale = Die Rechnung hat sich geändert. Aktualisierter Saldo: {balance}. Prüfen Sie den aktualisierten Saldo vor der Zuordnung.
billing-reverse-payment = Zahlung stornieren
billing-reverse-confirm = Diese Zahlung stornieren und den Rechnungssaldo wiederherstellen?
billing-reverse-working = Zahlung wird storniert…
billing-reverse-reason = In der Rechnungssaldo-Prüfung storniert
billing-reverse-done = Zahlung storniert. Der aktualisierte Saldo steht oben.
billing-reverse-stale = Zahlung oder Rechnung hat sich geändert. Aktualisierter Saldo: {balance}. Prüfen Sie ihn vor einem neuen Versuch.
billing-reverse-failed = Die Stornierung wurde nicht erfasst. Aktualisieren und erneut versuchen.
billing-allocate-done = Zuordnung erfasst. Der aktualisierte Saldo steht oben.
billing-allocate-failed = Die Zuordnung wurde nicht erfasst. Aktualisieren und erneut versuchen.
billing-balance-load-failed = Der Saldo konnte nicht geladen werden. Erneut versuchen.
billing-chat-context = Invoice {number}; status {status}; original {total}; applied {applied}; balance {balance}; {currency}. Use only approved invoice status and field definitions; do not include payment details or customer information.
billing-chat-question = Erkläre, wie dieser Saldo berechnet wird.

# #4389 — imported bank credits reviewed against invoices
billing-credits-title = Importierte Gutschriften
billing-credit-context = Rechnung {number} · {customer}
billing-credits-intro = Gebuchte Eingänge aus Ihrem Bankfeed. Nichts wird angewendet, bis Sie bestätigen.
billing-credits-empty = Noch keine gebuchten Eingänge für diese Rechnung.
billing-credits-unavailable = Importierte Gutschriften konnten nicht geladen werden. Die Saldo-Prüfung bleibt verfügbar.
billing-credits-account = Konto
billing-credits-booking-date = Buchungsdatum
billing-credits-payer-reference = Zahlerreferenz
billing-credits-remaining = Verbleibende Gutschrift
billing-credits-reasons = Grund für den Vorschlag
billing-credits-review = Prüfen
billing-credits-selected = Ausgewählt
billing-credit-reason-label = Entscheidungsgrund
billing-credit-reason-placeholder = Warum bestätigen oder verwerfen Sie diesen Treffer?
billing-credit-confirm = Zuordnung bestätigen
billing-credit-dismiss = Treffer verwerfen
billing-credit-cancel = Abbrechen
billing-credit-preview-title = Zuordnungsvorschau
billing-credit-preview-empty = Wählen Sie eine Gutschrift, um die Zuordnung anzuzeigen.
billing-credit-preview-loading = Vorschau wird geladen…
billing-credit-preview-new = Neue Zahlung von {amount} {currency}: Saldo {before} → {after} ({beforeStatus} → {afterStatus}).
billing-credit-preview-link = Verknüpft mit bestehender Zahlung {payment}. Keine neue Buchung: Saldo bleibt {balance} ({status}).
billing-credit-preview-blocked = Diese Gutschrift kann derzeit nicht angewendet werden. Prüfen Sie Betrag, Währung, Buchungsstatus oder offenen Saldo.
billing-credit-before = Vorher
billing-credit-after-title = Nach Bestätigung
billing-credit-amount = Betrag
billing-credit-after = Nachher
billing-credit-confirming = Zuordnung wird bestätigt…
billing-credit-dismissing = Treffer wird verworfen…
billing-credit-confirmed = Zuordnung bestätigt. Der aktualisierte Saldo steht oben.
billing-credit-dismissed = Treffer verworfen. Der Rechnungssaldo bleibt unverändert.
billing-credit-stale = Rechnung oder Gutschrift hat sich geändert. Prüfen Sie den aktualisierten Saldo und entscheiden Sie erneut.
billing-credit-failed = Die Entscheidung wurde nicht gespeichert. Aktualisieren und erneut versuchen.
billing-credit-masked-account = Maskiertes Konto
billing-credit-receipts-title = Verknüpfte Belege
billing-credit-receipts-empty = Noch keine importierten Gutschriften mit dieser Rechnung verknüpft.
billing-credit-receipt-link = Mit bestehender Zahlung {payment} verknüpft
billing-credit-receipt-new = Zahlung {payment} erfasst
billing-credit-receipt-reviewer = Bestätigt von {reviewer} am {time}
billing-credit-receipt-dismissed-by = Verworfen von {reviewer} am {time}
billing-credit-discrepancy-title = Bankkorrektur erfordert Prüfung
billing-credit-discrepancy-detail = Quelle geändert ({reason}). Die ursprüngliche Zuordnung bleibt erhalten.
billing-credit-discrepancy-accept = Korrektur annehmen
billing-credit-discrepancy-reject = Zuordnung behalten
billing-credit-discrepancy-resolved = Korrekturentscheidung gespeichert.
billing-credit-reason-amount-reference = Betrag stimmt überein und die Referenz verweist auf diese Rechnung.
billing-credit-reason-existing-payment = Eine bestehende Zahlung verweist bereits auf diese Gutschrift.
billing-credit-reason-exact-amount = Dies ist die einzige gebuchte Gutschrift mit diesem Betrag.
billing-credit-reason-ambiguous = Gleicher Betrag wie eine andere Gutschrift; sorgfältig auswählen.
billing-credit-reason-payer-reference = Die Zahlerreferenz stimmt ebenfalls überein.
billing-credit-reason-other = Treffer nach Betrag und Buchungsnachweis.
billing-receipt-trace-title = Belegverfolgung
billing-receipt-received = Erhalten
billing-receipt-applied = Verrechnet
billing-receipt-outstanding = Offen
billing-receipt-unresolved = Ungeklärt
billing-receipt-reversed = Storniert
billing-receipt-erp-unposted = ERP nicht gebucht (keine unterstützte Zuordnung)
billing-receipt-erp-posted = ERP gebucht
billing-receipt-erp-projection = ERP-Projektion
billing-receipt-trace-empty = Noch keine Belegverfolgungsereignisse
billing-receipt-event-time = Ereigniszeit
billing-receipt-event = Ereignis
billing-receipt-source = Quelle
billing-receipt-actor = Akteur
billing-receipt-amount = Betrag
billing-receipt-before-after = Vorher → Nachher
billing-receipt-reason = Grund
billing-receipt-summary = Belegübersicht
billing-receipt-trace-failed = Die Belegverfolgung konnte nicht geladen werden.
billing-receipt-source-bank = Bankgutschrift-Prüfung
billing-receipt-source-manual = Manuelle Zahlung
billing-receipt-audit-badge = Prüfung
billing-receipt-summary-empty = Noch keine bestätigten Belege
products-compare-title = Preislisten vergleichen
products-compare-action = Preise vergleichen
products-compare-date = Preisdatum
products-compare-list-a = Liste A
products-compare-list-b = Liste B
products-compare-lists-failed = Preislisten konnten nicht geladen werden. Der Basispreis bleibt verfügbar – erneut versuchen, um die Listen zu laden.
products-compare-lists-retry = Erneut versuchen
products-compare-override = Grundpreis überschreiben
products-compare-apply = Überschreibung anwenden
products-compare-confirm = Überschreibung bestätigen
products-compare-preview = Basis {base} → Überschreibung {next} ({difference}).
products-compare-preview-empty = Geben Sie eine Überschreibung ein, um die Differenz vor dem Speichern zu sehen.
products-compare-difference = Differenz: {amount}
products-compare-overlap = Diese Listen überschneiden sich von {start} bis {end}.
products-compare-inactive = Nicht aktiv
products-compare-inactive-note = Eine Liste ist am gewählten Datum nicht aktiv. Datum oder Liste ändern.
products-compare-invalid-period = Die gewählte Liste ist an diesem Datum nicht aktiv. Anderes Datum oder andere Liste wählen.
products-compare-invalid-price = Geben Sie einen gültigen Überschreibungspreis ein.
products-compare-saving = Überschreibung wird gespeichert…
products-compare-saved = Der neue Grundpreis ist gespeichert. Der Katalog zeigt den aktualisierten Preis.
products-compare-save-failed = Die Überschreibung wurde nicht gespeichert. Ihre Änderungen bleiben erhalten.
products-compare-confirm-preview = Nur Vorschau: {price}. Erneut klicken, um als Grundpreis zu speichern.
products-compare-base = Grundpreis
products-compare-source-base = Grundpreis
products-compare-source-inactive = An diesem Datum nicht aktiv
products-compare-source-list = {name} ({discount} % Rabatt)
products-compare-source-list-flat = {name} (Basis)
products-compare-source-currency = In dieser Währung nicht verfügbar
products-compare-unavailable = Nicht verfügbar
products-compare-currency-note = {name} ist in {listCurrency}; dieses Produkt ist in {productCurrency} bepreist. Es wird nichts umgerechnet.
products-compare-unavailable-note = {name} kann nicht auf dieses Produkt angewendet werden. Wählen Sie eine andere Liste oder den Grundpreis.
products-compare-selection-unavailable = Die ausgewählte Liste ist für dieses Produkt nicht mehr verfügbar. Wählen Sie eine andere Liste oder den Grundpreis.
products-compare-no-end = offen
products-compare-no-start = Anfang
products-chat-context = Product {name}; base {base}; currency {currency}; unit {unit}. Compare list {listA} and {listB} on {date}. Use only the displayed base price, list rules and effective range; do not include costs or unrelated records.
products-chat-question = Erkläre die Regel des effektiven Preises für diesen Artikel und diese Liste.

products-service-saved = Dienst gespeichert
products-service-save-failed = Dienst konnte nicht gespeichert werden
products-service-recurring-note = Wiederkehrende Dienste werden nur im Katalog gespeichert; es wird keine Abonnementabrechnung geplant.
products-rate-hourly-suffix = /Std.
products-toast-generic = Etwas ist schiefgelaufen
products-error-request = Anfrage fehlgeschlagen
products-error-network = Netzwerkfehler. Bitte prüfen Sie Ihre Verbindung.
products-error-request-status = Anfrage fehlgeschlagen ({status})
products-error-network-retry = Netzwerkfehler. Bitte erneut versuchen.
products-form-load-failed = Produktformular konnte nicht geladen werden
