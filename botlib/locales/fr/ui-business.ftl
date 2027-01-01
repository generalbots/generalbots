# =============================================================================
# General Bots — fr — Billing, products and tickets
#
# Split from ui.ftl (#2087). English is the source of truth: author keys in
# botlib/locales/en/ and never define the same key in two files.
# =============================================================================

# -----------------------------------------------------------------------------
# Analytics (additional UI keys)
# -----------------------------------------------------------------------------
analytics-dashboard-title = Tableau de bord d'analyse
analytics-last-hour = Dernière heure
analytics-last-6h = 6 dernières heures
analytics-last-24h = Dernières 24 heures
analytics-last-7d = 7 derniers jours
analytics-last-30d = 30 derniers jours

# =============================================================================
# Billing
# =============================================================================
# -----------------------------------------------------------------------------
# Billing Navigation & General
# -----------------------------------------------------------------------------
billing-title = Facturation
billing-invoices = Factures
billing-payments = Paiements
billing-quotes = Citations
billing-dashboard = Tableau de bord

# -----------------------------------------------------------------------------
# Billing Entities
# -----------------------------------------------------------------------------
billing-invoice = Facture
billing-invoice-desc = Facture au client
billing-payment = Paiement
billing-payment-desc = Paiement reçu
billing-quote = Citation
billing-quote-desc = Devis

# -----------------------------------------------------------------------------
# Billing Status
# -----------------------------------------------------------------------------
billing-due-date = Date d'échéance
billing-overdue = En retard
billing-paid = Payé
billing-pending = En attente
billing-draft = Brouillon
billing-sent = Envoyé
billing-partial = Partielle
billing-cancelled = Annulé

# -----------------------------------------------------------------------------
# Billing Actions
# -----------------------------------------------------------------------------
billing-new-invoice = Nouvelle facture
billing-new-quote = Nouveau devis
billing-new-payment = Nouveau paiement
billing-send-invoice = Envoyer la facture
billing-record-payment = Enregistrer le paiement
billing-mark-paid = Marquer comme payé
billing-void = Vide

# -----------------------------------------------------------------------------
# Billing Fields
# -----------------------------------------------------------------------------
billing-amount = Montant
billing-tax = Taxe
billing-subtotal = Sous-total
billing-total = Total
billing-discount = Remise
billing-line-items = Éléments de campagne
billing-add-item = Ajouter un article
billing-remove-item = Supprimer l'élément
billing-customer = Client
billing-issue-date = Date d'émission
billing-payment-terms = Conditions de paiement
billing-notes = Remarques
billing-invoice-number = Numéro de facture
billing-quote-number = Numéro de devis

# -----------------------------------------------------------------------------
# Billing Reports
# -----------------------------------------------------------------------------
billing-revenue = Revenus
billing-outstanding = Exceptionnel
billing-this-month = Ce mois-ci
billing-last-month = Le mois dernier
billing-total-paid = Total payé
billing-total-overdue = Total en retard
billing-subtitle = Factures, paiements et devis
billing-revenue-month = Revenus ce mois-ci
billing-total-revenue = Revenu total
billing-paid-month = Payé ce mois-ci

# -----------------------------------------------------------------------------
# Billing Empty States
# -----------------------------------------------------------------------------
billing-no-invoices = Aucune facture trouvée
billing-no-payments = Aucun paiement trouvé
billing-no-quotes = Aucune citation trouvée

# =============================================================================
# Products
# =============================================================================
# -----------------------------------------------------------------------------
# Products Navigation & General
# -----------------------------------------------------------------------------
products-title = Produits
products-catalog = Catalogue
products-services = Prestations
products-price-lists = Listes de prix
products-inventory = Inventaire

# -----------------------------------------------------------------------------
# Products Entities
# -----------------------------------------------------------------------------
products-product = Produit
products-product-desc = Produit physique ou numérique
products-service = Service
products-service-desc = Offre de services
products-price-list = Liste de prix
products-price-list-desc = Niveaux de tarification

# -----------------------------------------------------------------------------
# Products Actions
# -----------------------------------------------------------------------------
products-new-product = Nouveau produit
products-new-service = Nouveau service
products-new-price-list = Nouvelle liste de prix
products-new-pricelist = Nouvelle liste de prix
products-edit-product = Modifier le produit
products-duplicate = Dupliquer

# -----------------------------------------------------------------------------
# Products Fields
# -----------------------------------------------------------------------------
products-sku = UGS
products-category = Catégorie
products-price = Prix
products-unit = Unité
products-stock = Actions
products-cost = Coût
products-margin = Marge
products-barcode = Code à barres

# -----------------------------------------------------------------------------
# Products Status
# -----------------------------------------------------------------------------
products-in-stock = En stock
products-out-of-stock = En rupture de stock
products-low-stock = Stock faible
products-active = Actif
products-inactive = Inactif
products-featured = En vedette
products-archived = Archivé

# -----------------------------------------------------------------------------
# Products Stats & Metrics
# -----------------------------------------------------------------------------
products-subtitle = Gérer les produits, les services et les prix
products-items = Produits
products-pricelists = Listes de prix
products-total-products = Produits totaux
products-total-services = Services totaux

# -----------------------------------------------------------------------------
# Products Empty States
# -----------------------------------------------------------------------------
products-no-products = Aucun produit trouvé
products-no-services = Aucun service trouvé
products-no-price-lists = Aucune liste de prix trouvée

# =============================================================================
# Tickets (Support Cases)
# =============================================================================
# -----------------------------------------------------------------------------
# Tickets Navigation & General
# -----------------------------------------------------------------------------
tickets-title = Billets
tickets-cases = Cas
tickets-open = Ouvert
tickets-closed = Fermé
tickets-all = Tous les billets
tickets-my-tickets = Mes billets

# -----------------------------------------------------------------------------
# Tickets Entities
# -----------------------------------------------------------------------------
tickets-case = Cas
tickets-case-desc = Billet d'assistance
tickets-resolution = Résolution
tickets-resolution-desc = Solution suggérée par l'IA

# -----------------------------------------------------------------------------
# Tickets Priority
# -----------------------------------------------------------------------------
tickets-priority = Priorité
tickets-priority-low = Faible
tickets-priority-medium = Moyen
tickets-priority-high = Élevé
tickets-priority-urgent = Urgent

# -----------------------------------------------------------------------------
# Tickets Status
# -----------------------------------------------------------------------------
tickets-status = Statut
tickets-status-new = Nouveau
tickets-status-open = Ouvert
tickets-status-pending = En attente
tickets-status-resolved = Résolu
tickets-status-closed = Fermé
tickets-status-on-hold = En attente

# -----------------------------------------------------------------------------
# Tickets Actions
# -----------------------------------------------------------------------------
tickets-new-ticket = Nouveau billet
tickets-assign = Attribuer
tickets-reassign = Réaffecter
tickets-escalate = Escalader
tickets-resolve = Résoudre
tickets-reopen = Réouvrir
tickets-close = Fermer
tickets-merge = Fusionner

# -----------------------------------------------------------------------------
# Tickets Fields
# -----------------------------------------------------------------------------
tickets-subject = Sujet
tickets-description = Descriptif
tickets-category = Catégorie
tickets-assigned = Attribué à
tickets-unassigned = Non attribué
tickets-created = Créé
tickets-updated = Mis à jour
tickets-response-time = Temps de réponse
tickets-resolution-time = Temps de résolution
tickets-customer = Client
tickets-internal-notes = Notes internes
tickets-attachments = Pièces jointes

# -----------------------------------------------------------------------------
# Tickets AI Features
# -----------------------------------------------------------------------------
tickets-ai-suggestion = Suggestions d'IA
tickets-apply-suggestion = Appliquer la suggestion
tickets-ai-summary = Résumé de l'IA
tickets-similar-tickets = Billets similaires
tickets-suggested-articles = Articles suggérés

# -----------------------------------------------------------------------------
# Tickets Empty States
# -----------------------------------------------------------------------------
tickets-no-tickets = Aucun billet trouvé
tickets-no-open = Pas de billets ouverts
tickets-no-closed = Pas de billets fermés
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
products-create-admin-required = Seuls les administrateurs peuvent ajouter des produits, des services, des listes de prix et des catégories.
products-new = New Product
products-pricelist-create = Create Price List
products-pricelist-currency = Currency
products-pricelist-description = Description
products-pricelist-markup = Default Markup %
products-pricelist-discount = Remise %
products-pricelist-saved = Liste de prix enregistrée
products-pricelist-save-failed = Impossible d'enregistrer la liste de prix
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
products-update = Mettre à jour le produit
products-updated-success = Produit mis à jour
products-update-failed = Impossible de mettre à jour le produit
products-created-success = Produit créé
products-create-failed = Impossible d'enregistrer le produit
products-stock-quantity = Quantité en stock
products-low-stock-threshold = Seuil de stock faible
products-tax-rate = Taux de taxe (%)

# semantic i18n key (#2542)
billing-placeholder-invoice-amount = 0,00 €
billing-placeholder-amount = 0,00
billing-placeholder-reference = ID de transaction, n° de chèque, etc.
billing-placeholder-payment-notes = Notes de paiement supplémentaires...
products-placeholder-service-name = p. ex., Conseil technique
products-placeholder-service-description = Décrivez l'offre de service...
products-placeholder-price = 0,00
products-placeholder-trial-days = 0
products-placeholder-min-hours = 1
products-placeholder-max-hours = 40
products-placeholder-pricelist-name = p. ex., Tarification standard 2026
products-placeholder-pricelist-description = Description de la liste de prix...
products-placeholder-markup = 0,00
products-placeholder-product-name = Saisissez le nom du produit
products-placeholder-sku = PRD-001
products-placeholder-product-description = Description du produit...
products-placeholder-cost = 0,00
# semantic i18n key (#2542)
billing-notes-placeholder = Notes supplémentaires pour le client...
billing-invoice-notes-placeholder = Instructions de paiement ou notes supplémentaires...
billing-remove-line-item = Supprimer la ligne
billing-line-description = Description
billing-line-quantity = Quantité
billing-line-unit-price = Prix unitaire
billing-line-total = Total de la ligne
billing-line-total-amount = Total de la ligne : {amount}

# -----------------------------------------------------------------------------
# #2328 — loading / empty / error state copy
# -----------------------------------------------------------------------------
products-state-empty-title = Aucun produit pour le moment
products-state-empty-desc = Les produits ajoutés au catalogue apparaissent ici, prêts à être vendus.
products-state-empty-action = Ajouter votre premier produit
products-state-empty-services-title = Aucun service pour le moment
products-state-empty-services-desc = Les services proposés apparaissent ici avec leur prix et leur unité.
products-state-empty-services-action = Ajouter votre premier service
products-state-empty-pricelists-title = Aucune liste de prix pour le moment
products-state-empty-pricelists-desc = Une liste de prix regroupe des produits sous une devise et une période de validité.
products-state-empty-pricelists-action = Créer une liste de prix
billing-payments-empty-title = Aucun paiement enregistré
billing-payments-empty-desc = Les paiements enregistrés sur une facture apparaissent ici avec leur moyen et leur date.
billing-quotes-empty-title = Aucun devis pour le moment
billing-quotes-empty-desc = Envoyez un devis à un client : il est suivi ici jusqu'à son acceptation.
billing-inventory-empty-title = Aucun article en stock
billing-inventory-empty-desc = Les articles en stock et leur quantité disponible apparaissent ici dès que vous les ajoutez.
billing-gl-empty-title = Aucun compte comptable
billing-gl-empty-desc = Chaque écriture a besoin d'un compte. Ajoutez-les pour produire la balance et les états.
billing-procurement-empty-title = Aucun bon de commande
billing-procurement-empty-desc = Les bons de commande passés auprès des fournisseurs sont suivis ici jusqu'à réception.

billing-invoice-required = Sélectionnez un compte et ajoutez au moins une ligne.
billing-invoice-saving = Enregistrement de la facture...
billing-invoice-save-failed = Impossible d'enregistrer la facture
billing-invoice-operation-conflict = Cette facture a déjà été enregistrée avec des valeurs différentes. Rouvrez le formulaire pour la modifier.
billing-invoice-saved-sending = Facture enregistrée. Envoi...
billing-invoice-saved-send-failed = La facture a été enregistrée sous {number}, mais elle n'a pas pu être envoyée. Utilisez Create & Send pour réessayer sans enregistrer une autre facture.
billing-quote-required = Sélectionnez un compte et ajoutez au moins une ligne.
billing-quote-saving = Enregistrement du devis...
billing-quote-save-failed = Impossible d’enregistrer le devis

# #3363 — suite audit: explicit empty/denied/unavailable states and mobile recovery.
analytics-tab-product = Produit
analytics-tab-operations = Opérations
analytics-views-aria = Vues d’analyse

# #3511-#3514 contextual handoff and app review panes
billing-balance-title = Revue du solde de facture
billing-review-balance = Revoir le solde
billing-balance = Solde
billing-applied = Appliqué
billing-payment-history = Historique des paiements
billing-payment-filter = Filtrer les paiements
billing-payment-history-empty = Aucun paiement ne correspond encore à cette facture.
billing-reversed = Annulé
billing-reversed-amount = Annulé {amount}
billing-failed = Échec
billing-allocate-title = Affecter un paiement
billing-allocate-amount = Montant à affecter
billing-allocate-confirm = Confirmer l'affectation
billing-allocate-preview-empty = Saisissez un montant pour prévisualiser le solde résultant.
billing-allocate-invalid = Saisissez un montant supérieur à zéro.
billing-allocate-over = Cela dépasse le solde ouvert de {balance}. Réduisez-le avant de confirmer.
billing-allocate-preview = Solde après affectation : {balance} (auparavant {before}).
billing-allocate-checking = Vérification de la dernière facture…
billing-allocate-stale = La facture a changé. Solde actualisé : {balance}. Vérifiez le solde actualisé avant d'affecter.
billing-reverse-payment = Annuler le paiement
billing-reverse-confirm = Annuler ce paiement et rétablir le solde de la facture ?
billing-reverse-working = Annulation du paiement…
billing-reverse-reason = Annulé lors de la revue du solde de la facture
billing-reverse-done = Paiement annulé. Le solde actualisé est affiché ci-dessus.
billing-reverse-stale = Le paiement ou la facture a changé. Solde actualisé : {balance}. Vérifiez-le avant de réessayer.
billing-reverse-failed = L'annulation n'a pas été enregistrée. Actualisez et réessayez.
billing-allocate-done = Affectation enregistrée. Le solde actualisé est affiché ci-dessus.
billing-allocate-failed = L'affectation n'a pas été enregistrée. Actualisez et réessayez.
billing-balance-load-failed = Le solde n'a pas pu être chargé. Réessayez.
billing-chat-context = Invoice {number}; status {status}; original {total}; applied {applied}; balance {balance}; {currency}. Use only approved invoice status and field definitions; do not include payment details or customer information.
billing-chat-question = Explique comment ce solde est calculé.

# #4389 — imported bank credits reviewed against invoices
billing-credits-title = Crédits importés
billing-credit-context = Facture {number} · {customer}
billing-credits-intro = Crédits entrants comptabilisés depuis votre flux bancaire. Rien n'est appliqué tant que vous n'avez pas confirmé.
billing-credits-empty = Aucun crédit entrant comptabilisé ne correspond encore à cette facture.
billing-credits-unavailable = Impossible de charger les crédits importés. La revue du solde reste disponible.
billing-credits-account = Compte
billing-credits-booking-date = Date de comptabilisation
billing-credits-payer-reference = Référence du payeur
billing-credits-remaining = Crédit restant
billing-credits-reasons = Motif de la suggestion
billing-credits-review = Examiner
billing-credits-selected = Sélectionné
billing-credit-reason-label = Motif de la décision
billing-credit-reason-placeholder = Pourquoi confirmez-vous ou rejetez-vous cette correspondance ?
billing-credit-confirm = Confirmer l'affectation
billing-credit-dismiss = Rejeter la correspondance
billing-credit-cancel = Annuler
billing-credit-preview-title = Aperçu de l'affectation
billing-credit-preview-empty = Sélectionnez un crédit pour prévisualiser l'affectation.
billing-credit-preview-loading = Chargement de l'aperçu…
billing-credit-preview-new = Nouveau paiement de {amount} {currency} : solde {before} → {after} ({beforeStatus} → {afterStatus}).
billing-credit-preview-link = Lié au paiement existant {payment}. Aucune nouvelle écriture : le solde reste {balance} ({status}).
billing-credit-preview-blocked = Ce crédit ne peut pas être appliqué pour le moment. Vérifiez le montant, la devise, le statut de comptabilisation ou le solde ouvert.
billing-credit-before = Avant
billing-credit-after-title = Après confirmation
billing-credit-amount = Montant
billing-credit-after = Après
billing-credit-confirming = Confirmation de l'affectation…
billing-credit-dismissing = Rejet de la correspondance…
billing-credit-confirmed = Affectation confirmée. Le solde actualisé est affiché ci-dessus.
billing-credit-dismissed = Correspondance rejetée. Le solde de la facture est inchangé.
billing-credit-stale = La facture ou le crédit a changé. Vérifiez le solde actualisé et décidez à nouveau.
billing-credit-failed = La décision n'a pas été enregistrée. Actualisez et réessayez.
billing-credit-masked-account = Compte masqué
billing-credit-receipts-title = Reçus liés
billing-credit-receipts-empty = Aucun crédit importé n'est encore lié à cette facture.
billing-credit-receipt-link = Lié au paiement existant {payment}
billing-credit-receipt-new = Paiement enregistré {payment}
billing-credit-receipt-reviewer = Confirmé par {reviewer} à {time}
billing-credit-receipt-dismissed-by = Rejeté par {reviewer} à {time}
billing-credit-discrepancy-title = Une correction bancaire nécessite une revue
billing-credit-discrepancy-detail = La source a changé ({reason}). L'affectation d'origine est conservée.
billing-credit-discrepancy-accept = Accepter la correction
billing-credit-discrepancy-reject = Conserver l'affectation
billing-credit-discrepancy-resolved = Décision de correction enregistrée.
billing-credit-reason-amount-reference = Le montant correspond et la référence pointe vers cette facture.
billing-credit-reason-existing-payment = Un paiement existant référence déjà ce crédit.
billing-credit-reason-exact-amount = C'est le seul crédit comptabilisé de ce montant.
billing-credit-reason-ambiguous = Même montant qu'un autre crédit ; choisissez avec soin.
billing-credit-reason-payer-reference = La référence du payeur correspond aussi.
billing-credit-reason-other = Correspondance par montant et preuve de comptabilisation.
billing-receipt-trace-title = Traçage des reçus
billing-receipt-received = Reçu
billing-receipt-applied = Appliqué
billing-receipt-outstanding = En attente
billing-receipt-unresolved = Non résolu
billing-receipt-reversed = Annulé
billing-receipt-erp-unposted = ERP non comptabilisé (aucun mappage pris en charge)
billing-receipt-erp-posted = ERP comptabilisé
billing-receipt-erp-projection = Projection ERP
billing-receipt-trace-empty = Aucun événement de traçage de reçu pour le moment
billing-receipt-event-time = Date de l’événement
billing-receipt-event = Événement
billing-receipt-source = Source
billing-receipt-actor = Acteur
billing-receipt-amount = Montant
billing-receipt-before-after = Avant → après
billing-receipt-reason = Motif
billing-receipt-summary = Résumé des reçus
billing-receipt-trace-failed = Le traçage des reçus n’a pas pu être chargé.
billing-receipt-source-bank = Revue des crédits bancaires
billing-receipt-source-manual = Paiement manuel
billing-receipt-audit-badge = Audit
billing-receipt-summary-empty = Aucun reçu confirmé pour le moment
products-compare-title = Comparer les listes de prix
products-compare-action = Comparer les prix
products-compare-date = Date du prix
products-compare-list-a = Liste A
products-compare-list-b = Liste B
products-compare-lists-failed = Impossible de charger les listes de prix. Le prix de base reste disponible — réessayez pour charger les listes.
products-compare-lists-retry = Réessayer
products-compare-override = Remplacer le prix de base
products-compare-apply = Appliquer le remplacement
products-compare-confirm = Confirmer le remplacement
products-compare-preview = Base {base} → remplacement {next} ({difference}).
products-compare-preview-empty = Saisissez un remplacement pour prévisualiser l'écart avant d'enregistrer.
products-compare-difference = Écart : {amount}
products-compare-overlap = Ces listes se chevauchent du {start} au {end}.
products-compare-inactive = Inactive
products-compare-inactive-note = Une liste n'est pas active à la date choisie. Changez la date ou la liste.
products-compare-invalid-period = La liste choisie n'est pas active à cette date. Choisissez une autre date ou liste.
products-compare-invalid-price = Saisissez un prix de remplacement valide.
products-compare-saving = Enregistrement du remplacement…
products-compare-saved = Le nouveau prix de base est enregistré. Le catalogue affiche le prix actualisé.
products-compare-save-failed = Le remplacement n'a pas été enregistré. Vos modifications sont conservées.
products-compare-confirm-preview = Aperçu uniquement : {price}. Cliquez à nouveau pour l'enregistrer comme prix de base.
products-compare-base = Prix de base
products-compare-source-base = Prix de base
products-compare-source-inactive = Inactive à cette date
products-compare-source-list = {name} ({discount} % de remise)
products-compare-source-list-flat = {name} (base)
products-compare-source-currency = Indisponible dans cette devise
products-compare-unavailable = Indisponible
products-compare-currency-note = {name} est en {listCurrency} ; ce produit est tarifé en {productCurrency}. Aucune conversion n'est effectuée.
products-compare-unavailable-note = {name} ne peut pas être appliqué à ce produit. Choisissez une autre liste ou le prix de base.
products-compare-selection-unavailable = La liste sélectionnée n'est plus disponible pour ce produit. Choisissez une autre liste ou le prix de base.
products-compare-no-end = sans fin
products-compare-no-start = le début
products-chat-context = Product {name}; base {base}; currency {currency}; unit {unit}. Compare list {listA} and {listB} on {date}. Use only the displayed base price, list rules and effective range; do not include costs or unrelated records.
products-chat-question = Explique la règle du prix effectif pour cet article et cette liste.

products-service-saved = Service enregistré
products-service-save-failed = Impossible d'enregistrer le service
products-service-recurring-note = Les services récurrents sont enregistrés uniquement dans le catalogue ; aucune facturation d'abonnement n'est planifiée.
products-rate-hourly-suffix = /h
products-toast-generic = Une erreur s'est produite
products-error-request = Échec de la requête
products-error-network = Erreur réseau. Vérifiez votre connexion.
products-error-request-status = Échec de la requête ({status})
products-error-network-retry = Erreur réseau. Réessayez.
products-form-load-failed = Impossible de charger le formulaire produit
