# =============================================================================
# General Bots — en — Attendant (support queue)
#
# Split from ui.ftl (#2087). English is the source of truth: author keys in
# botlib/locales/en/ and never define the same key in two files.
# =============================================================================

# =============================================================================
# ATTENDANT / XRM SCREENS
# =============================================================================
# -----------------------------------------------------------------------------
# XRM Disabled State
# -----------------------------------------------------------------------------
attendant-xrm-disabled = Funzionalità XRM non abilitate
attendant-xrm-disabled-desc = La Console partecipante richiede l'attivazione delle funzioni XRM per questo bot. Ciò consente agli agenti umani di ricevere e rispondere alle conversazioni trasferite dal bot.
attendant-xrm-enable-instruction = Per abilitare le funzionalità XRM, aggiungi questa linea al tuo bot
attendant-xrm-config-file = config.csv
attendant-xrm-create-attendant = Poi crea un
attendant-xrm-attendant-file = assistant.csv
attendant-xrm-configure-team = file per configurare il team

# -----------------------------------------------------------------------------
# Queue Sidebar
# -----------------------------------------------------------------------------
attendant-title = Console dell'addetto
attendant-status-online = Online
attendant-status-busy = Occupato
attendant-status-away = Assente
attendant-status-offline = Fuori rete
attendant-status-ready = Online - Pronti per le conversazioni
attendant-status-busy-msg = Occupato - Gestione conversazioni
attendant-status-away-msg = Assente - Tornerò presto
attendant-status-offline-msg = Non in linea - Non disponibile

# -----------------------------------------------------------------------------
# Queue Stats
# -----------------------------------------------------------------------------
attendant-waiting = In attesa
attendant-active = Attivo
attendant-resolved = Risolto
attendant-mine = Mio

# -----------------------------------------------------------------------------
# Queue Filters
# -----------------------------------------------------------------------------
attendant-filter-all = Tutto
attendant-filter-waiting = In attesa
attendant-filter-mine = Mio
attendant-filter-priority = Priorità

# -----------------------------------------------------------------------------
# Conversation List
# -----------------------------------------------------------------------------
attendant-no-conversations = Nessuna conversazione in coda
attendant-new-conversations-appear = Nuove conversazioni appariranno qui
attendant-unread = Non letto
attendant-typing = Digitando...
attendant-select-conversation = Seleziona una conversazione
attendant-select-conversation-desc = Scelga una conversazione dalla coda per iniziare a rispondere

# -----------------------------------------------------------------------------
# Channel Tags
# -----------------------------------------------------------------------------
attendant-channel-whatsapp = WhatsApp
attendant-channel-teams = Squadre
attendant-channel-instagram = Instagram
attendant-channel-web = Web
attendant-channel-telegram = Telegramma
attendant-channel-email = Email

# -----------------------------------------------------------------------------
# Priority Tags
# -----------------------------------------------------------------------------
attendant-priority-urgent = Urgente
attendant-priority-high = Alto
attendant-priority-normal = Normale

# -----------------------------------------------------------------------------
# Chat Area
# -----------------------------------------------------------------------------
attendant-message-placeholder = Digita il tuo messaggio...
attendant-send = Invia
attendant-attach-file = Allega file
attendant-insert-emoji = Inserisci emoji
attendant-quick-responses = Risposte rapide
attendant-transfer = Trasferimento
attendant-resolve = Risolvi
attendant-more-actions = Altre azioni

# -----------------------------------------------------------------------------
# Quick Responses
# -----------------------------------------------------------------------------
attendant-quick-greeting = Salve, come posso aiutarla oggi?
attendant-quick-thanks = Grazie per la pazienza.
attendant-quick-checking = Lascia che ti controlli.
attendant-quick-moment = Un momento, prego.

# -----------------------------------------------------------------------------
# Transfer Modal
# -----------------------------------------------------------------------------
attendant-transfer-title = Conversazione di trasferimento
attendant-transfer-to = Trasferimento a
attendant-transfer-reason = Motivo (facoltativo)
attendant-transfer-reason-placeholder = Perche' stai trasferendo questa conversazione?
attendant-transfer-cancel = Annulla
attendant-transfer-confirm = Trasferimento

# -----------------------------------------------------------------------------
# AI Insights Sidebar
# -----------------------------------------------------------------------------
attendant-ai-insights = Analisi IA
attendant-ai-summary = Riepilogo conversazione
attendant-ai-tips = Suggerimenti
attendant-ai-sentiment = Sentimento del cliente
attendant-sentiment-positive = Positivo
attendant-sentiment-neutral = Neutrale
attendant-sentiment-negative = Negativo
attendant-smart-replies = Risposte intelligenti
attendant-confidence = Confidenza
attendant-source = Fonte

# -----------------------------------------------------------------------------
# Customer Details
# -----------------------------------------------------------------------------
attendant-customer-details = Dettagli cliente
attendant-customer-name = Nome
attendant-customer-email = Email
attendant-customer-phone = Telefono
attendant-customer-location = Ubicazione
attendant-customer-tags = Etichette

# -----------------------------------------------------------------------------
# Conversation History
# -----------------------------------------------------------------------------
attendant-history = Cronologia
attendant-history-resolved = Risolto
attendant-history-transferred = Trasferito
attendant-history-abandoned = Abbandonato
attendant-view-history = Visualizza cronologia completa

# -----------------------------------------------------------------------------
# Toast Messages
# -----------------------------------------------------------------------------
attendant-toast-transferred = Conversazione trasferita con successo
attendant-toast-resolved = Conversazione contrassegnata come risolta
attendant-toast-assigned = Conversazione assegnata a lei
attendant-toast-error = Si è verificato un errore
attendant-toast-connection-lost = Connessione persa. Riconnessione in corso...
attendant-toast-connection-restored = Connessione ripristinata

# semantic i18n key (#2542)
handoff-title = Trasferimento chatbot e analisi

# semantic i18n key (#2542)
handoff-tab-queue = Coda di eliminazione

# semantic i18n key (#2542)
handoff-tab-agents = Agenti

# semantic i18n key (#2542)
handoff-tab-channels = Canali

# semantic i18n key (#2542)
handoff-tab-csat = CSATCity name (optional, probably does not need a translation)

# semantic i18n key (#2542)
handoff-tab-transcripts = Trascrizione

# semantic i18n key (#2542)
handoff-tab-sla = Monitor SLA

# semantic i18n key (#2542)
handoff-transfer-title = Trasferire conversazione

# semantic i18n key (#2542)
handoff-transfer-reason-skill = Mancanza di competenza

# semantic i18n key (#2542)
handoff-transfer-reason-workload = Bilanciamento carico di lavoro

# semantic i18n key (#2542)
handoff-transfer-reason-escalation = Escalation del cliente

# semantic i18n key (#2542)
handoff-transfer-reason-vip = Trattamento VIP

# semantic i18n key (#2542)
handoff-placeholder-search-conversations = Cerca conversazioni...
handoff-placeholder-search-transcripts = Cerca trascrizioni per parola chiave o agente...
handoff-placeholder-transfer-note = Contesto facoltativo per l'agente ricevente

# semantic i18n key (#2542)
attendant-placeholder-transfer-reason = Ad esempio, problema tecnico, esigenze specialistiche

# -----------------------------------------------------------------------------
# AI insights placeholder while the model answers
# -----------------------------------------------------------------------------
attendant-insights-analyzing = Analisi in corso...

# #3363 — suite audit: explicit empty/denied/unavailable states and mobile recovery.
attendant-open-queue = Apri la coda delle conversazioni

# #3438 — Handoff console: queue → claim → resolve → transcript.
handoff-auth-required = Accedi per aprire Handoff
handoff-queue-error = Impossibile caricare la coda: {error}
handoff-summary-pending = Trasferimenti in attesa
handoff-summary-total = Totale in coda
handoff-summary-avg-wait = Attesa media
handoff-summary-longest = Attesa più lunga
handoff-queue-empty-title = Nessun handoff aperto
handoff-queue-empty-desc = Quando un cliente chiede una persona in chat (TRANSFER TO HUMAN) o un agente escala una conversazione, compare qui.
handoff-claimed-by = Assegnato a {agent}
handoff-unassigned = Non assegnato
handoff-unknown-customer = Cliente sconosciuto
handoff-no-topic = Nessun argomento registrato
handoff-wait = Attesa
handoff-priority = Priorità
handoff-claim = Prendi
handoff-open = Apri
handoff-resolve = Risolvi
handoff-claimed = Conversazione presa in carico
handoff-claim-failed = Presa in carico fallita: {error}
handoff-no-conversation = Nessuna conversazione selezionata
handoff-select-agent = Seleziona agente…
handoff-transferred = Conversazione assegnata
handoff-transferred-context = {conversation} trasferita a {agent}.
handoff-transfer-failed = Trasferimento fallito: {error}
handoff-conversation = Conversazione
handoff-conversation-error = Impossibile caricare la conversazione: {error}
handoff-no-session = Questo handoff non ha una sessione chat collegata.
handoff-thread-empty = Nessun messaggio memorizzato per questa conversazione.
handoff-customer = Cliente
handoff-agent = Agente
handoff-reply-sent = Risposta salvata nella conversazione
handoff-reply-failed = Invio risposta fallito: {error}
handoff-rating-none = Nessuna valutazione
handoff-resolved-transcript = Risolto — trascrizione {id} salvata
handoff-resolved = Conversazione risolta
handoff-resolve-failed = Risoluzione fallita: {error}
handoff-agents-empty = Nessun agente in questo workspace.
handoff-agents-error = Agenti non disponibili: {error}
handoff-join-agent = Diventa agente
handoff-you = tu
handoff-agent-joined = Ora sei un agente
handoff-agent-join-failed = Impossibile creare la postazione agente: {error}
handoff-agent-name = Nome agente:
handoff-agent-email = E-mail agente:
handoff-agent-skills = Competenze (separate da virgola):
handoff-agent-create-failed = Impossibile creare l'agente: {error}
handoff-sla-error = SLA non disponibile: {error}
handoff-sla-no-data = Nessuna conversazione risolta
handoff-sla-first-response = Prima risposta < 30s
handoff-sla-resolution = Risoluzione < 4h
handoff-sla-csat = CSAT > 4.0
handoff-sla-target = Obiettivo {target}%
handoff-sla-first-response-short = Prima risposta
handoff-sla-breached = Violato
handoff-sla-no-breaches = Nessuna violazione SLA attiva
handoff-transcripts-error = Trascrizioni non disponibili: {error}
handoff-transcripts-empty = Nessuna trascrizione. Risolvi una conversazione per crearne una.
handoff-transcript = Trascrizione
handoff-transcript-empty = Nessuna copia dei messaggi salvata per questa trascrizione.
handoff-transcript-notes = Note di risoluzione
handoff-transcript-error = Trascrizione non disponibile: {error}
handoff-deflection-empty = Nessun dato di deflessione
handoff-deflection-error = Dati di deflessione non disponibili
handoff-analytics-error = Analisi non disponibili: {error}
handoff-analytics-empty = Nessuna conversazione risolta — le analisi compaiono dopo la prima trascrizione.
handoff-analytics-transfers = Trasferimenti (salvati)
handoff-analytics-periods = {count} giorni con attività
handoff-analytics-avg-wait = Attesa media prima di un agente
handoff-analytics-avg-handle = Tempo medio di gestione
handoff-analytics-satisfaction = Soddisfazione
handoff-channels-error = Canali non disponibili: {error}
handoff-channels-empty = Nessun canale. Un canale compare quando arriva un handoff dalla chat.
handoff-channel-active = Attivo
handoff-channel-waiting = In attesa
handoff-channel-agents = Agenti
handoff-channel-kind = Tipo
handoff-channel-source = Origine
handoff-channel-derived = dalla coda
handoff-channel-configured = configurato
handoff-csat-error = CSAT non disponibile: {error}
handoff-csat-overall = Punteggio complessivo
handoff-csat-count = {count} valutazioni
handoff-csat-positive = Valutato 4 o 5
handoff-csat-helpfulness = Utilità
handoff-csat-responses = Risposte
handoff-csat-collected = Raccolte alla risoluzione
handoff-csat-recent = Valutazioni recenti
handoff-csat-empty = Ancora nessuna valutazione
handoff-csat-no-comment = Nessun commento
handoff-analytics-day-detail = attesa {wait} · gestione {handle}
handoff-all-channels = Tutti i canali
handoff-channel-webchat = Webchat
handoff-channel-whatsapp = WhatsApp
handoff-channel-telegram = Telegram
handoff-channel-email = Email
handoff-refresh = Aggiorna
handoff-stat-active = Conversazioni attive
handoff-stat-queue = In coda
handoff-stat-agents = Agenti disponibili
handoff-stat-wait = Attesa media (s)
handoff-stat-csat = Punteggio CSAT
handoff-agents-invite = + Invita agente
handoff-agents-export = Esporta CSV
handoff-col-agent = Agente
handoff-col-status = Stato
handoff-col-active-chats = Chat attive
handoff-col-handled-today = Gestite oggi
handoff-col-avg-handling = Tempo medio di gestione
handoff-col-csat = CSAT
handoff-col-skills = Competenze
handoff-col-actions = Azioni
handoff-deflection-title = Principali motivi di deflessione
handoff-col-reason = Motivo
handoff-col-count = Conteggio
handoff-col-trend = Tendenza
handoff-recent-csat = Risposte CSAT recenti
handoff-col-date = Data
handoff-col-customer = Cliente
handoff-col-channel = Canale
handoff-col-rating = Valutazione
handoff-col-comment = Commento
handoff-col-duration = Durata
handoff-col-messages = Messaggi
handoff-col-outcome = Esito
handoff-sla-breaches-title = Violazioni SLA attive
handoff-col-conversation = Conversazione
handoff-col-stage = Fase
handoff-col-elapsed = Trascorso
handoff-col-sla = SLA
handoff-target-agent = Agente di destinazione
handoff-transfer-reason = Motivo del trasferimento
handoff-internal-note = Nota interna
handoff-reply-placeholder = Scrivi una risposta al cliente…
handoff-reply-send = Invia risposta
handoff-resolve-title = Risolvi conversazione
handoff-outcome = Esito
handoff-outcome-resolved = Risolta
handoff-outcome-transferred = Trasferita
handoff-outcome-abandoned = Abbandonata
handoff-csat-rating = Valutazione del cliente
handoff-notes = Note di risoluzione
handoff-notes-placeholder = Cosa è stato fatto per questo cliente?

# --- #3427 attendant join, queue and connection states ---
attendant-queue-loading = Caricamento conversazioni…
attendant-queue-empty = Nessuna conversazione in attesa
attendant-filter-empty = Nessuna conversazione corrisponde a questo filtro.
attendant-filter-queue = Filtra conversazioni
attendant-join-title = Partecipa come operatore
attendant-join-desc = Registra questo account connesso per ricevere le conversazioni trasferite dal bot.
attendant-join = Partecipa come operatore
attendant-joining = Accesso in corso…
attendant-join-failed = Impossibile partecipare come operatore.
attendant-join-first = Partecipa come operatore prima di prendere una conversazione.
attendant-join-rejoin = La sessione precedente è terminata. Partecipa di nuovo per ricevere conversazioni.
attendant-not-joined = Non registrato
attendant-status-not-joined = Partecipa per ricevere conversazioni
attendant-status-waiting = In attesa
attendant-status-queued = In coda
attendant-status-assigned = Assegnata
attendant-status-active = Attiva
attendant-status-resolved = Risolta
attendant-anonymous = Anonimo
attendant-you = Tu
attendant-claim = Prendi
attendant-claim-next = Prendi il prossimo
attendant-claim-next-title = Prendi la prossima conversazione in coda (N)
attendant-claim-next-hint = Prossimo in coda · premi N
attendant-claim-next-empty = Nessuna conversazione in attesa. La coda è vuota.
attendant-claim-next-taken = Un altro operatore ha preso quella conversazione. La coda è stata aggiornata.
attendant-claim-next-denied = Unisciti come operatore prima di prendere la prossima conversazione.
attendant-claim-next-unavailable = La coda non è disponibile in questo momento. Riprova.
attendant-claim-next-success = {name} preso · posizione {position} in coda
attendant-claim-next-in-progress = Presa della prossima conversazione…
attendant-retry = Riprova
attendant-connection-offline = Offline
attendant-connection-live = In diretta
attendant-connection-polling = Aggiornamento periodico
attendant-sign-in-required = Accedi per usare la console operatore.
attendant-forbidden = Non hai il permesso di usare la console operatore.
attendant-server-error = Il servizio operatore non è disponibile. Riprova.
attendant-http-error = Richiesta non riuscita ({status})
attendant-history-empty = Nessuna conversazione precedente.
attendant-no-messages = Ancora nessun messaggio.
attendant-intent-empty = In attesa di messaggi…
attendant-intent-general = Richiesta generica
attendant-summary-empty = Nessuna conversazione selezionata
attendant-ai-intent = Intento rilevato
attendant-transfer-no-agents = Nessun altro operatore è online.
attendant-select-attendant = Seleziona prima un operatore.
attendant-select-first = Seleziona prima una conversazione.
attendant-toast-joined = Sei online come operatore.
attendant-toast-message-sent = Messaggio inviato
attendant-toast-message-accepted = Messaggio accettato per la consegna
attendant-toast-new-conversation = Nuova conversazione in coda
attendant-toast-new-message = Nuovo messaggio da {name}
attendant-toast-transfer-in = Una conversazione è stata trasferita a te
attendant-just-now = Adesso
attendant-reply-greeting = Ciao! Come posso aiutarti oggi?
attendant-reply-help = Sarò lieto di aiutarti. Verifico subito.
attendant-reply-anything = Posso aiutarti in altro?
attendant-polish = Migliora il messaggio con l'IA
attendant-polish-disabled = Il miglioramento del messaggio è disattivato.
attendant-polish-done = Messaggio migliorato.
attendant-polish-empty = Inserisci prima un messaggio.
attendant-quick-anything = Posso aiutarti in altro?
attendant-status-abandoned = Abbandonata

# --- #4727 attendant MVP: fixture, canned responses, tags and wrap-up ---
attendant-fixture-load = Carica dati di esempio
attendant-fixture-ready = I dati di esempio dell'addetto sono pronti.
attendant-fixture-forbidden = Per caricare i dati di esempio serve l'accesso amministratore.
attendant-fixture-failed = Impossibile caricare i dati di esempio: {error}
attendant-canned-load-failed = Impossibile caricare le risposte predefinite.
attendant-tags-edit = Modifica etichette conversazione
attendant-tags-title = Etichette conversazione
attendant-tags-empty = Nessuna etichetta applicata
attendant-tags-none-available = Nessuna etichetta disponibile
attendant-tags-save = Salva etichette
attendant-tags-saved = Etichette salvate
attendant-tags-load-failed = Impossibile caricare le etichette.
attendant-wrap-up-title = Chiusura conversazione
attendant-wrap-up-code = Codice di chiusura
attendant-wrap-up-code-none = Nessun codice di chiusura
attendant-wrap-up-no-codes = Nessun codice di chiusura disponibile
attendant-wrap-up-notes = Note di chiusura
attendant-wrap-up-notes-placeholder = Aggiungi note di risoluzione per il registro
attendant-wrap-up-follow-up = Richiede follow-up
attendant-wrap-up-follow-up-date = Data follow-up
attendant-wrap-up-confirm = Termina e chiudi
attendant-wrap-up-codes-load-failed = Impossibile caricare i codici di chiusura.
attendant-wrap-up-failed = Impossibile chiudere la conversazione: {error}
attendant-toast-wrap-up-done = Conversazione chiusa
