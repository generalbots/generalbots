# =============================================================================
# General Bots — en — Settings
#
# Split from ui.ftl (#2087). English is the source of truth: author keys in
# botlib/locales/en/ and never define the same key in two files.
# =============================================================================

# -----------------------------------------------------------------------------
# Settings
# -----------------------------------------------------------------------------
settings-title = Impostazioni
settings-general = Generale
settings-account = Account
settings-notifications = Notifiche
settings-privacy = Privacy
settings-security = Sicurezza

# -----------------------------------------------------------------------------
# Settings navigation of the assistant shell (#3293)
# -----------------------------------------------------------------------------
settings-persona = Persona
settings-back-to-chat = Torna alla conversazione
settings-sign-out = Esci
settings-language = Lingua
settings-theme = Tema
settings-theme-light = Luce
settings-theme-dark = Scuro
settings-theme-system = Sistema
settings-save = Salva modifiche
settings-saved = Impostazioni salvate con successo
settings-create-api-key = Crea chiave API
settings-api-key-name = Nome chiave
settings-api-key-scopes = Campo di applicazione (separato da un comitato)
settings-api-key-scopes-hint = Lascia vuoto per l'ambito predefinito "utente."
settings-api-key-expiry = Scade tra (giorni)
settings-api-key-expiry-hint = Lasciare vuoto senza scadenza.
settings-add-webhook = Aggiungi webhook
settings-webhook-url = URL di Webhook
settings-webhook-events = Eventi (separati da virgola)
settings-webhook-events-hint = Lascia vuoto per ricevere tutti gli eventi.
settings-timezone = Fuso orario
settings-date-format = Formato data
settings-time-format = Formato orario

# -----------------------------------------------------------------------------
# Settings - Language & Localization
# -----------------------------------------------------------------------------
settings-language-desc = Scegliere la lingua preferita
settings-display-language = Lingua di visualizzazione
settings-language-affects = Riguarda tutto il testo nell'applicazione
settings-date-format-desc = Come vengono visualizzate le date
settings-time-format-desc = 12 ore o 24 ore
settings-language-changed = Lingua cambiata con successo
settings-reload-required = Page reload obbligatorio per applicare le modifiche

# Settings - Profile
settings-profile-desc = Gestisci le tue informazioni personali e le tue preferenze
settings-profile-photo = Foto profilo
settings-profile-photo-desc = La tua foto del profilo è visibile ad altri utenti
settings-upload-photo = Carica foto
settings-remove-photo = Rimuovi
settings-basic-info = Informazioni di base
settings-display-name = Nome visualizzato
settings-username = Nome utente
settings-email-address = Indirizzo email
settings-bio = Biografia
settings-bio-placeholder = Parlaci di te...
settings-contact-info = Informazioni sul contatto
settings-phone-number = Numero di telefono
settings-location = Ubicazione
settings-website = Sito web

# Settings - Security
settings-security-desc = Proteggi il tuo account con una maggiore sicurezza
settings-change-password = Modifica password
settings-change-password-desc = Aggiornare la password regolarmente per una migliore sicurezza
settings-current-password = Password corrente
settings-new-password = Nuova password
settings-confirm-password = Conferma nuova password
settings-update-password = Aggiorna password
settings-2fa = Autenticazione a due fattori
settings-2fa-desc = Aggiungi un livello di sicurezza aggiuntivo al tuo account
settings-authenticator-app = App di autenticazione
settings-authenticator-desc = Utilizzare un'app autenticatrice per codici 2FA
settings-enable-2fa = Abilita 2FA
settings-disable-2fa = Disabilita 2FA
settings-active-sessions = Sessioni attive
settings-active-sessions-desc = Gestisci le sessioni di login attive
settings-this-device = Questo dispositivo
settings-terminate-session = Termina
settings-terminate-all = Terminare tutte le altre sessioni

# Settings - Appearance
settings-appearance = Aspetto
settings-appearance-desc = Personalizzi l'aspetto dell'applicazione
settings-theme-selection = Tema
settings-theme-selection-desc = Scegliere il tema di colore preferito
settings-theme-blue = Blu
settings-theme-purple = Viola
settings-theme-green = Verde
settings-theme-orange = Arancione
settings-layout-preferences = Preferenze di disposizione
settings-compact-mode = Modalità compatta
settings-compact-mode-desc = Ridurre la spaziatura per più contenuti
settings-show-sidebar = Mostra barra laterale
settings-show-sidebar-desc = Mostra sempre la barra laterale di navigazione
settings-animations = Animazioni
settings-animations-desc = Abilita animazioni e transizioni dell'interfaccia utente

# Settings - Notifications
settings-notifications-title = Notifiche
settings-notifications-desc = Controlli come riceve le notifiche.
settings-email-notifications = Notifiche email
settings-direct-messages = Messaggi diretti
settings-direct-messages-desc = Ricevi email per nuovi messaggi diretti
settings-mentions = Menzioni
settings-mentions-desc = Ricevi email quando qualcuno ti menziona
settings-weekly-digest = Scavo settimanale
settings-weekly-digest-desc = Ottieni un riepilogo settimanale dell'attività
settings-marketing = Commercializzazione
settings-marketing-desc = Ricevi aggiornamenti di novità e prodotti
settings-push-notifications = Notifiche push
settings-enable-push = Abilita notifiche push
settings-enable-push-desc = Ricevi notifiche push del browser
settings-notification-sound = Suono
settings-notification-sound-desc = Riproduce il suono per le notifiche
settings-in-app-notifications = Notifiche in-app

# Settings - Storage
settings-storage = Conservazione
settings-storage-desc = Gestisci l'utilizzo dello storage
settings-storage-usage = Uso di archiviazione
settings-storage-used = { $used } di { $total } utilizzato
settings-storage-upgrade = Aggiornamento storage

# Settings - Privacy
settings-privacy-title = Privacy
settings-privacy-desc = Controlli le impostazioni sulla privacy.
settings-data-collection = Raccolta dati
settings-analytics = Analisi
settings-analytics-desc = Aiutaci a migliorare inviando dati di utilizzo anonimi
settings-crash-reports = Rapporti di arresto anomalo
settings-crash-reports-desc = Invia automaticamente i report di arresto anomalo
settings-download-data = Scarica i suoi dati
settings-download-data-desc = Ottieni una copia di tutti i tuoi dati
settings-delete-account = Elimina account
settings-delete-account-desc = Elimina definitivamente il tuo account e tutti i dati
settings-delete-account-warning = Questa azione non può essere annullata

# Settings - Billing
settings-billing = Fatturazione
settings-billing-desc = Gestisci il tuo abbonamento e i metodi di pagamento
settings-current-plan = Piano corrente
settings-free-plan = Piano libero
settings-pro-plan = Piano pro
settings-enterprise-plan = Piano Enterprise
settings-upgrade-plan = Piano di aggiornamento
settings-payment-methods = Metodi di pagamento
settings-add-payment = Aggiungi metodo di pagamento
settings-billing-history = Cronologia fatturazione

# -----------------------------------------------------------------------------
# OAuth Account Linking (Settings)
# -----------------------------------------------------------------------------
oauth-connected-accounts = Account connessi
oauth-connect = Connettere
oauth-unlink = Slegare
oauth-not-connected = Non connesso
oauth-linked = Collegato
oauth-no-accounts = Nessun account collegato.
oauth-loading = Caricamento account collegati...

## Payment cards (Stripe SetupIntent)
cards-title = & Carte di pagamento
cards-saved = Carte salvate
cards-hint = Le carte sono conservate in modo sicuro dal nostro provider di pagamento. I numeri delle carte non raggiungono mai i nostri server.
cards-add = Aggiungi carta
cards-add-first = Aggiungi la tua prima scheda
cards-none = Nessuna carta ancora salvata
cards-empty-hint = Aggiungi una carta per abilitare la fatturazione automatica e pagamenti più rapidi. Sarà reindirizzato al nostro provider di pagamento sicuro per inserire i dettagli della carta.
cards-default = Predefinito
cards-set-default = Imposta impostazione predefinita
cards-default-btn = Carta predefinita
cards-remove = Rimuovi
cards-remove-confirm = Rimuovere questa carta?
cards-expires = Scade
cards-load-error = Non è stato possibile caricare le schede salvate.
cards-add-error = Impossibile aggiungere una carta
cards-default-error = Impossibile aggiornare il predefinito
cards-remove-error = Impossibile rimuovere la carta
cards-default-updated = Carta predefinita aggiornata
cards-removed = Carta rimossa

# Settings → Model (#2568)
mdl-title = Modello
mdl-subtitle = Dove pensa il bot. Scegli un modello che gira su questa macchina, l'endpoint del tuo fornitore, il modello gratuito ospitato o il tuo agente in abbonamento.
mdl-current = Modello corrente
mdl-where = Dove il bot pensa
mdl-local = Su questo computer
mdl-own = Il tuo server o la chiave del provider
mdl-free = Modello ospitato gratuito
mdl-active = In uso
mdl-endpoint = URL endpoint
mdl-model = Modello
mdl-key = chiave API
mdl-key-stored = chiave memorizzata
mdl-test = Prova
mdl-save = Salva
mdl-test-ok = Raggiungibile, latenza %ms ms
mdl-test-fail = Non riuscito: %e
mdl-testing = Prova...
mdl-saving = Salvataggio...
mdl-saved = Salvato. Prende effetto dal prossimo messaggio.
mdl-swapped = Il nuovo modello è ora attivo.
mdl-restart = Salvato. Riavviare l'app per utilizzare il nuovo modello.
mdl-admin-only = Solo l'amministratore può cambiare il modello.
mdl-loading = Caricamento in corso...
mdl-local-active = Modello locale attivo: %m
mdl-local-hint = Scegli un modello nella pagina AI On-Device, quindi può essere utilizzato qui.
mdl-local-open = Apri AI in servizio
mdl-free-note = Tutto ciò che Lei scrive e allega viene inviato a %h.
mdl-inconsistent = La configurazione del modello è incoerente.
mdl-restore-free = Ripristina modello libero
mdl-confirm-external = Quello che scrivi e alleghi verrà inviato a %h, fuori da questo computer. Continua?
mdl-scope-machine = Su questo computer
mdl-scope-network = Server della tua organizzazione (%h)
mdl-scope-external = Un host esterno (%h)
mdl-unavailable = Questo server non espone le API del modello.
mdl-acp = Agente in abbonamento
mdl-acp-hint = L'agente gira separato dal resto del sistema, in una macchina virtuale isolata su questo computer. Il tuo abbonamento risponde tramite lui e lo scegli nel menu del motore della chat.
mdl-acp-none = Nessun account in abbonamento è ancora collegato.
mdl-acp-connect = Collega un account
mdl-acp-use = Usa nella chat
mdl-acp-used = La chat ora usa %a.

mdl-acp-scope = In uso nella chat, nello spazio isolato di questo computer.
mdl-acp-retry = Riprova
mdl-acp-store-fail = Questo browser non consente alla pagina di salvare il motore della chat.
mdl-local-failed = Il modello locale %m non si è avviato. %e
mdl-fail-too-old = Il motore di inferenza è più vecchio di questo modello. Aggiorna il motore locale nella pagina On-device AI e riprova.
mdl-fail-memory = Non c'è memoria libera sufficiente per questo modello. Scegline uno più piccolo nella pagina On-device AI.
mdl-fail-integrity = I file del motore sono cambiati dall'installazione. Reinstalla il motore locale nella pagina On-device AI.
mdl-fail-generic = Non è stato possibile avviare il modello.
mdl-local-retry = Riprova in locale
mdl-local-retrying = Avvio di nuovo il modello locale…
mdl-local-retry-ok = Il modello locale è di nuovo in esecuzione.
mdl-local-use-free = Usa il modello gratuito
# Settings → Model: sampling, response cache and the engine values (#3236)
mdl-cache-title = Cache delle risposte
mdl-cache-subtitle = Riusa una risposta per la stessa domanda invece di pagarla due volte.
mdl-cache-enabled = Metti in cache le risposte
mdl-cache-semantic = Riconosci domande simili, non solo il testo identico
mdl-cache-semantic-note = Richiede il motore di embedding installato su questo computer.
mdl-cache-threshold = Soglia di somiglianza
mdl-cache-threshold-hint = Una domanda almeno così simile a una già in cache riusa la sua risposta. Predefinito: %v.
mdl-cache-ttl = Conserva una risposta per (secondi)
mdl-cache-save = Salva cache
mdl-cache-saved = Cache salvata. Vale dal prossimo messaggio.
mdl-cache-invalid-threshold = La soglia deve essere maggiore di 0 e al massimo 1.
mdl-cache-invalid-ttl = La durata deve essere tra %min e %max secondi.
mdl-temp-title = Generazione
mdl-temp-label = Temperatura
mdl-temp-hint = 0 tiene le risposte vicine alla fonte, 2 le fa variare di più (predefinito %v). La richiesta di chat invia ancora il valore predefinito del provider finché la pipeline non legge questo valore.
mdl-temp-invalid = La temperatura deve essere tra 0 e 2.
mdl-temp-save = Salva generazione
mdl-temp-saved = Generazione salvata.
mdl-derived-title = Avanzate: valori impostati dal motore
mdl-derived-subtitle = Derivano dal motore installato e da questo computer, non da un'impostazione. Aiutano a diagnosticare il modello locale e non sono modificabili qui.
mdl-derived-source-engine = motore installato
mdl-derived-source-host = questo computer
mdl-derived-source-model = il file del modello
mdl-derived-source-limits = limiti di esecuzione
mdl-derived-source-stack = layout dell'installazione
mdl-tuning-loading = Caricamento…
mdl-tuning-unavailable = Questo server non espone l'API delle impostazioni del modello.
# Settings → Model — provider picker and per-key models (#2568)
mdl-prov-intro = Scegli il fornitore. L'indirizzo si compila da solo; basta scegliere il modello e incollare la chiave.
mdl-prov-search = Cerca fornitore
mdl-prov-connect = Connetti
mdl-prov-none = Nessun fornitore con quel nome.
mdl-prov-org-title = Server della tua organizzazione
mdl-prov-org-desc = Qualsiasi server compatibile con l'API OpenAI (vLLM, Ollama, LM Studio, Azure…)
mdl-prov-add = Aggiungi
mdl-prov-back = Tutti i fornitori
mdl-prov-address = Indirizzo
mdl-prov-auto = automatico
mdl-prov-url-ph = https://server.example/v1/chat/completions
mdl-prov-model-list = Elenco modelli
mdl-prov-other = Altro modello…
mdl-prov-other-ph = Nome esatto del modello
mdl-prov-get-key = Dove ottenerla
mdl-prov-key-ph = Incolla la chiave qui
mdl-prov-key-opt = Lascia vuoto se il server non richiede una chiave.
mdl-prov-key-again = C'è una chiave salvata. Incolla di nuovo la chiave per salvare.
mdl-prov-sent = Ciò che scrivi e alleghi va a %h, fuori da questo computer.
mdl-prov-said = Il fornitore ha detto:
mdl-prov-test = Testa connessione
mdl-prov-use = Usa questo fornitore
mdl-prov-url-needed = Inserisci l'indirizzo del server.
mdl-prov-model-needed = Scegli il modello.
mdl-prov-key-needed = Incolla la chiave API.
mdl-err-key-refused = la chiave è stata rifiutata
mdl-err-provider-refused = il fornitore ha rifiutato la richiesta: controlla chiave e modello
mdl-err-not-found = modello o indirizzo non trovati
mdl-err-limit = limite di utilizzo raggiunto
mdl-err-no-answer = il server non ha risposto
mdl-err-timeout = il server ha impiegato troppo tempo
mdl-prov-desc-openai = Modelli GPT
mdl-prov-desc-xai = Modelli Grok
mdl-prov-desc-kimi = Modelli Kimi
mdl-prov-desc-zhipu = Modelli GLM
mdl-prov-desc-hunyuan = Modelli Hunyuan
mdl-prov-desc-minimax = Modelli MiniMax
mdl-prov-desc-anthropic = Claude Opus, Sonnet e Haiku
mdl-prov-desc-gemini = Gemini tramite Google AI Studio
mdl-prov-desc-meta = Llama tramite l'API Meta
mdl-prov-desc-mistral = Mistral Large e Small (Europa)
mdl-prov-desc-deepseek = DeepSeek Chat e Reasoner
mdl-prov-desc-qwen = Qwen tramite Model Studio
mdl-prov-desc-openrouter = Centinaia di modelli con una sola chiave
mdl-prov-desc-groq = Modelli aperti con risposte molto rapide
mdl-km-title = Modelli per questa chiave
mdl-km-fetch = Recupera modelli
mdl-km-hint = Recupera i modelli sbloccati da questa chiave e attiva quelli che devono comparire nel menu della chat.
mdl-km-unavailable = La ricerca dei modelli non è disponibile su questo server.
mdl-km-no-match = Nessun modello con questo nome.
mdl-km-filter = Filtra modelli
mdl-km-count = %n di %t attivati
mdl-km-save = Salva modelli
mdl-km-fetch-fail = Impossibile recuperare i modelli (%e).
mdl-km-empty = Il fornitore non ha restituito modelli.
mdl-km-fetching = Recupero modelli…
mdl-km-saving = Salvataggio…
mdl-km-saved = Modelli salvati. Quelli attivati compaiono nel menu della chat.
mdl-km-save-fail = Impossibile salvare (%e).
mdl-km-stored = Con il campo chiave vuoto, la ricerca usa la chiave salvata.

# Settings → Instructions, Shortcuts, Text size (#2568)
instr-title = Istruzioni personalizzate
instr-subtitle = Di' all'assistente come vuoi che risponda.
instr-enabled = Abilita istruzioni personalizzate
instr-enabled-desc = Quando è fuori, l'assistente risponde senza queste istruzioni.
instr-about = Cosa dovrebbe sapere l'assistente di te?
instr-about-placeholder = Ruolo, lingua, contesto, preferenze...
instr-response = Come dovrebbe rispondere l'assistente?
instr-response-placeholder = Tono, livello di dettaglio, formato...
instr-save = Salva
instr-saving = Salvataggio...
instr-saved = Salvato.
instr-save-failed = Impossibile salvare: %e
instr-loading = Caricamento in corso...
instr-load-failed = Non è stato possibile caricare: %e
instr-unavailable = Questo server non espone istruzioni personalizzate.

# Settings → Persona identity + memory master switch (#3261)
# Same payload as the assistant shell: name, icon, photo, about, response, enabled.
persona-title = Identità dell'assistente
persona-subtitle = Il nome e il volto che l'assistente mostra nell'intestazione di ogni nuova conversazione.
persona-name = Nome dell'assistente
persona-name-placeholder = Es.: Assistente della Direzione
persona-icon-label = Icona o foto
persona-icon-robot = Robot
persona-icon-spark = Scintilla
persona-icon-building = Edificio pubblico
persona-icon-book = Libro
persona-icon-shield = Scudo
persona-icon-feather = Piuma
persona-icon-leaf = Foglia
persona-icon-compass = Bussola
persona-photo-hint = Un'immagine PNG, JPEG o WebP fino a 10 MB. La foto viene ritagliata in quadrato e salvata nel tuo profilo.
persona-photo-upload = Carica foto
persona-photo-change = Cambia foto
persona-photo-invalid = Scegli un'immagine PNG, JPEG o WebP fino a 10 MB.
persona-styles = Parti da uno stile
persona-style-professional = Professionale
persona-style-friendly = Cordiale
persona-style-direct = Diretto
persona-style-teaching = Didattico
persona-style-technical = Tecnico
persona-style-professional-text = Rispondi in italiano formale e oggettivo, con elenchi puntati quando aiutano. Cita la fonte quando usi un documento.
persona-style-friendly-text = Sii cordiale e vicino, con un tono conversevole e positivo, senza perdere utilità.
persona-style-direct-text = Vai dritto al punto. Risposte brevi, senza giri di parole e senza ripetere la domanda.
persona-style-teaching-text = Spiega passo dopo passo, con esempi semplici, come a chi sta imparando l'argomento.
persona-style-technical-text = Usa i termini tecnici con precisione e mostra il ragionamento quando la risposta dipende da un calcolo o da una norma.
memory-master-title = Usa la memoria
memory-master-desc = Quando è disattivata, l'assistente non legge né salva memorie.
memory-master-off-note = La memoria è disattivata: le nuove conversazioni partono senza fatti ricordati e non viene salvato nulla di nuovo. Nulla è stato cancellato — i fatti qui sotto restano salvati e tornano quando riattivi la memoria.
memory-master-saving = Salvataggio...
memory-master-saved-on = La memoria è attiva: l'assistente legge e salva di nuovo le memorie.
memory-master-saved-off = La memoria è disattivata: non viene letto né salvato nulla, i fatti salvati restano.
memory-master-failed = Non è stato possibile cambiare l'impostazione della memoria. Riprova.
memory-syncing = Sincronizzazione...
memory-synced = Sincronizzato
memory-sync-signed-out = Accesso non effettuato
memory-empty = Nulla ricordato per ora. L'assistente aggiunge fatti mentre conversi; cerca o filtra sopra.
memory-edit = Modifica
memory-forget = Dimentica
memory-edit-value-aria = Modifica il valore della memoria
memory-scope-aria = Ambito della memoria
memory-clear-confirm = Dimenticare tutti i fatti ricordati, sul server e in questo browser?
sc-subtitle = Premere Shift + ? in qualsiasi punto della suite per aprire questa lista.
sc-group-general = Generale
sc-group-drive = Unità
sc-note = Le scorciatoie vengono ignorate mentre si digita in un campo, quindi non interrompono mai un messaggio o un modulo.
ts-title = Dimensione testo
ts-desc = Scelga come viene visualizzato il testo di grandi dimensioni in tutta la suite
ts-small = Piccolo
ts-default = Predefinito
ts-large = Grande
ts-xlarge = Extra grande
# Settings → Appearance: chat background pattern
chatbg-title = Sfondo della chat
chatbg-desc = Scegliere il modello dietro le conversazioni
chatbg-none = Nessuno
chatbg-image = Carta
chatbg-dots = Punti
chatbg-microdots = Micropuntini
chatbg-grid = Griglia
chatbg-blueprint = Progetto
chatbg-weave = Tessitura
chatbg-mosaic = Mosaico

# semantic i18n key (#2542)
settings-network-participation-desc = Controlli se questa installazione partecipa alla rete peer.

# semantic i18n key (#2542)
settings-p2p-network = Rete P2P

# semantic i18n key (#2542)
settings-network-mode-label = Modalità rete

# semantic i18n key (#2542)
settings-network-mode-p2p = P2P (raccomandato)
settings-network-p2p-description = La modalità offline mantiene ogni connessione su <code>127.0.0.1</code> e i link condivisi funzionano solo sulla rete locale.<br />P2P consente funzionalità future come il relè libero di collegamento condiviso e la scoperta peer. Nessun dato lascia questa macchina fino a quando non condividi esplicitamente qualcosa.
settings-network-p2p-restart-hint = Questa preferenza viene salvata localmente e ha effetto dopo il riavvio dell'app. L'endpoint del relè è fisso (<code id="network-relay-host">peer.generalbots.org</code>); la risoluzione peer e home-site lo utilizza sempre, quindi non è richiesta alcuna configurazione manuale.

# semantic i18n key (#2542)
settings-role-viewer = Visualizzatore

# semantic i18n key (#2542)
settings-register-dns-hostname = Registrare il nome host DNS

# semantic i18n key (#2542)
settings-dns-aaaa-ipv6 = AAAA (IPv6)

# semantic i18n key (#2542)
settings-dns-cname = CNAME

# semantic i18n key (#2542)
settings-create-token = Crei un token

# semantic i18n key (#2542)
settings-system-preview-desc = Modalità di anteprima e informazioni sulla versione per questa distribuzione

# semantic i18n key (#2542)
settings-system-preview-surface-desc = Controlla quanta superficie viene rivelata, non cosa è installato.

# semantic i18n key (#2542)
settings-system-preview-toggle-desc = Rivela le app in anteprima e l'albero delle impostazioni complete. Off mantiene solo le impostazioni essenziali per questa edizione.

# semantic i18n key (#2542)
settings-component-versions = Versioni del componente

# semantic i18n key (#2542)
settings-component-versions-desc = Versioni di BotServer, BotUI e dei servizi per questa installazione

# semantic i18n key (#2542)
settings-open-versions = Apri versioni

# semantic i18n key (#2542)
settings-on-device-ai = IA in servizio

# semantic i18n key (#2542)
settings-operating-system = Sistema operativo

# semantic i18n key (#2542)
settings-ledger = Ledger

# semantic i18n key (#2542)
settings-updates = Aggiornamenti

# semantic i18n key (#2542)
settings-this-workspace = Questo spazio di lavoro

# semantic i18n key (#2542)
settings-loading-identity = Caricamento identità...

# semantic i18n key (#2542)
settings-plan-placeholder = Piano:

# semantic i18n key (#2542)
settings-preview-placeholder = Anteprima:

# semantic i18n key (#2542)
settings-oda-subtitle = Modelli eseguiti su questo computer. Scarica un modello adatto all'hardware e attivalo: il motore locale lo carica subito. Qui non si usano chiavi API.

# semantic i18n key (#2542)
settings-oda-detecting-hardware = Rilevamento hardware in corso…

# semantic i18n key (#2542)
settings-oda-recommended-for-machine = Consigliato per questa macchina

# semantic i18n key (#2542)
settings-oda-activate = Attiva

# semantic i18n key (#2542)
settings-oda-models = Modelli

# semantic i18n key (#2542)
settings-oda-model = Modello

# semantic i18n key (#2542)
settings-oda-params = Parami

# semantic i18n key (#2542)
settings-oda-quant = Quant

# semantic i18n key (#2542)
settings-oda-min-vram = Min VRAM

# semantic i18n key (#2542)
settings-oda-loading-models = Caricamento modelli...

# semantic i18n key (#2542)
settings-date-format-mm-dd-yyyy-us = MM/GG/AAAA (US)

# semantic i18n key (#2542)
settings-date-format-dd-mm-yyyy-eu-br = DD/MM/AAAA (EU/BR)

# semantic i18n key (#2542)
settings-date-format-yyyy-mm-dd-iso = AAAA-MM-GG (ISO)

# semantic i18n key (#2542)
settings-timezone-america-new-york = New York (GMT-5)

# semantic i18n key (#2542)
settings-timezone-america-los-angeles = Los Angeles (GMT-8)

# semantic i18n key (#2542)
settings-timezone-europe-london = Londra (GMT+0)

# semantic i18n key (#2542)
settings-timezone-europe-paris = Parigi (GMT+1)

# semantic i18n key (#2542)
settings-timezone-asia-tokyo = Tokyo (GMT+9)

# semantic i18n key (#2542)
settings-desktop-wallpaper = Sfondo desktop

# semantic i18n key (#2542)
settings-desktop-wallpaper-desc = Scelga lo sfondo visualizzato sul desktop

# semantic i18n key (#2542)
settings-organizations-bots = Organizzazioni e Bots

# semantic i18n key (#2542)
settings-organizations-bots-desc = Gestisci le tue organizzazioni e la gerarchia dei bot

# semantic i18n key (#2542)
settings-current-organization = Organizzazione corrente

# semantic i18n key (#2542)
settings-current-organization-desc = Seleziona l'organizzazione da gestire

# semantic i18n key (#2542)
settings-loading-organizations = Caricamento delle organizzazioni...

# semantic i18n key (#2542)
settings-bot-tree = Albero del bot

# semantic i18n key (#2542)
settings-bot-tree-desc = Bot appartenenti all'organizzazione selezionata

# semantic i18n key (#2542)
settings-loading-bots = Caricamento bot...

# semantic i18n key (#2542)
settings-storage-sync-desc = Gestisci le impostazioni di archiviazione e sincronizzazione

# semantic i18n key (#2542)
settings-knowledge = Conoscenza

# semantic i18n key (#2542)
settings-drive-files-as-context = Utilizzare tutti i file di unità come contesto di conoscenza

# semantic i18n key (#2542)
settings-drive-files-as-context-desc = Quando abilitata (predefinitamente), i nomi dei file recenti di unità viaggiano con ogni turno di chat in modo che l'assistente possa usarli come contesto. Spegnere per tenere Drive fuori dal prompt.

# semantic i18n key (#2542)
settings-loading-storage-information = Caricamento delle informazioni di memorizzazione...

# semantic i18n key (#2542)
settings-connected-cloud-storage = Archiviazione cloud connessa

# semantic i18n key (#2542)
settings-loading-storage-connections = Caricamento connessioni di archiviazione...

# semantic i18n key (#2542)
settings-os-subtitle = Impostazioni e strumenti di host a basso livello per questa installazione shell

# semantic i18n key (#2542)
settings-os-host-identity-desc = Identità host, kernel e fuso orario

# semantic i18n key (#2542)
settings-os-kernel = Kernel

# semantic i18n key (#2542)
settings-os-architecture = Architettura

# semantic i18n key (#2542)
settings-os-host-readonly-hint = Nome host e fuso orario sono in sola lettura in questa fase. Utilizzare l'app Terminal o gli strumenti host nell'immagine del chiosco per modificarli.

# semantic i18n key (#2542)
settings-os-services-desc = Avviare, fermare e riavviare i servizi host

# semantic i18n key (#2542)
settings-os-load-services-hint = Aprire il pannello per caricare i servizi.

# semantic i18n key (#2542)
settings-os-disk-usage-desc = Utilizzo disco per i filesystem montati

# semantic i18n key (#2542)
settings-os-load-storage-hint = Aprire il pannello per caricare lo stoccaggio.

# semantic i18n key (#2542)
settings-os-log-files = File di registro

# semantic i18n key (#2542)
settings-os-log-files-desc = File di questa installazione scrive, con posizione e dimensione

# semantic i18n key (#2542)
settings-os-load-log-files-hint = Aprire il pannello per caricare i file di registro.

# semantic i18n key (#2542)
settings-os-tail-log-desc = Tail le ultime 200 linee di un registro di servizio

# semantic i18n key (#2542)
settings-os-reload = Ricarica

# semantic i18n key (#2542)
settings-os-restart-service-title = Riavvia servizio

# semantic i18n key (#2542)
settings-os-the-service = il servizio

# semantic i18n key (#2542)
settings-os-service-name = Nome del servizio

# semantic i18n key (#2542)
settings-os-restart-action = Riavvia

# semantic i18n key (#2542)
settings-os-restart-confirm-message = Riavviare <strong id="os-restart-service-name" data-i18n="settings-os-the-service">il servizio</strong>? Digitare il nome del servizio da confermare; il riavvio è scritto nel registro di audit.

# semantic i18n key (#2542)
settings-profile-directory-managed = Gestito dalla directory Zitadel

# semantic i18n key (#2542)
settings-profile-open-directory-profile = Apri profilo directory

# semantic i18n key (#2542)
settings-profile-public-title = Profilo pubblico

# semantic i18n key (#2542)
settings-profile-public-desc = Come appari sulla home page del Generale Bots

# semantic i18n key (#2542)
settings-profile-public-display-name = Nome pubblico della visualizzazione

# semantic i18n key (#2542)
settings-profile-public-url-label = Il tuo profilo URL sarà

# semantic i18n key (#2542)
settings-profile-coming-soon = Presto disponibile

# semantic i18n key (#2542)
settings-profile-public-bio = Biografia pubblica

# semantic i18n key (#2542)
settings-profile-public-url-placeholder = il tuo nome.generalbots.org

# semantic i18n key (#2542)
settings-profile-language-region = Lingua e regione

# semantic i18n key (#2542)
settings-profile-public-url-hint-html = La pagina sarà in diretta a <strong><span id="public-profile-url-hint" data-i18n="settings-profile-public-url-placeholder">your-name.generalbots.org</span></strong> once the General Bots home-site relè ships (#1867).

# semantic i18n key (#2542)
settings-security-directory-note = Identità, sessioni e 2FA dal vivo nella directory Zitadel

# semantic i18n key (#2542)
settings-security-open-directory-security = Apri la sicurezza delle directory

# semantic i18n key (#2542)
settings-security-connected-devices = Dispositivi connessi

# semantic i18n key (#2542)
settings-security-connected-devices-desc = Dispositivi che hanno effettuato l'accesso al Suo account.

# semantic i18n key (#2542)
settings-security-local-data = Dati locali

# semantic i18n key (#2542)
settings-security-local-data-desc = Questa installazione mantiene tutto su questo dispositivo.

# semantic i18n key (#2542)
settings-security-export-local-data = Esporta dati locali

# semantic i18n key (#2542)
settings-security-export-local-data-desc = Scarica i dati memorizzati su questo dispositivo

# semantic i18n key (#2542)
settings-security-clear-local-cache = Svuota cache locale

# semantic i18n key (#2542)
settings-security-clear-local-cache-desc = Rimuove le impostazioni e le bozze memorizzate in questo profilo del browser

# semantic i18n key (#2542)
settings-security-clear-cache-action = Cancellare cache

# semantic i18n key (#2542)
settings-shared-links-subtitle = Scelga come un link a un file pubblico raggiunge la persona a cui lo invia

# semantic i18n key (#2542)
settings-shared-links-loopback-warning-title = Solo questa macchina è raggiungibile in questo momento.

# semantic i18n key (#2542)
settings-shared-links-loopback-warning-body-html = Un link loopback copiato (<code>127.0.0.1</code>) si apre sul computer del destinatario, non sul suo. Usi un indirizzo LAN, imposti un dominio o attenda l'indirizzo gratuito di General Bots prima di condividere un link al di fuori di questo computer.

# semantic i18n key (#2542)
settings-shared-links-lan-title = Questa rete

# semantic i18n key (#2542)
settings-shared-links-lan-desc = Chiunque si trovi sulla rete Wi-Fi o cablata

# semantic i18n key (#2542)
settings-shared-links-on-this-computer = Su questo computer

# semantic i18n key (#2542)
settings-shared-links-on-this-network = Su questa rete

# semantic i18n key (#2542)
settings-shared-links-lan-detail = Lavora per chiunque si trovi sulla stessa rete, niente lascia questa macchina.

# semantic i18n key (#2542)
settings-shared-links-lan-config-title = Configurazione

# semantic i18n key (#2542)
settings-shared-links-lan-config-body-html = Questo livello è attivo per impostazione predefinita: il server locale ascolta su tutte le interfacce. Aprire l'indirizzo di rete da un altro dispositivo sulla stessa rete. Se il traffico da dispositivo a dispositivo è bloccato, consentire la porta TCP in entrata <code id="shared-links-port">8080</code> su questo computer.

# semantic i18n key (#2542)
settings-shared-links-lan-config-local-html = Se il nome <code>.local</code> non risolve, utilizzare invece l'indirizzo IPv4 di questo computer (ad esempio <code>http://192.168.1.20:8080</code>).

# semantic i18n key (#2542)
settings-shared-links-domain-title = Il mio dominio

# semantic i18n key (#2542)
settings-shared-links-domain-desc = Un nome che controlla, raggiungibile da Internet

# semantic i18n key (#2542)
settings-shared-links-public-link = Collegamento pubblico

# semantic i18n key (#2542)
settings-shared-links-domain-not-configured = Non configurato I nuovi collegamenti

# semantic i18n key (#2542)
settings-shared-links-domain-config-title = Come configurare

# semantic i18n key (#2542)
settings-shared-links-domain-config-dns-html = Puntare un record DNS (per esempio <code>files.example.com</code>) all'indirizzo pubblico di questo computer.

# semantic i18n key (#2542)
settings-shared-links-domain-config-url-html = Impostare l'URL di base pubblica per questa installazione: <pre><code>PUCLIC_BASE_URL=https://files.example.com</code></pre> oppure, nel file prodotto: <pre><code>public_base_url=https://files.example.com</code></pre>

# semantic i18n key (#2542)
settings-shared-links-domain-config-restart = Riavviare l'app desktop in modo che i nuovi collegamenti di condivisione siano composti contro il dominio; i collegamenti esistenti mantengono i loro token.

# semantic i18n key (#2542)
settings-shared-links-domain-config-hint = Il token registrar rimane nel vault locale e non è mai scritto sui log. I certificati DNS automatici e TLS fanno parte del lavoro di domain-provider tracciato in questo numero; fino a quando non atterra, mantenere il record aggiornato al tuo registrar.

# semantic i18n key (#2542)
settings-shared-links-free-title = Indirizzo generale gratuito dei bot

# semantic i18n key (#2542)
settings-shared-links-free-desc = Un nome fornito da General Bots, nessun dominio necessario

# semantic i18n key (#2542)
settings-shared-links-free-unavailable-html = Non ancora disponibile. Il desktop funziona offline, quindi questo livello ha bisogno di una zona DNS gratuita e di un relè per macchine che non possono essere raggiunte direttamente. Spedisce disabilitato con il lavoro <code>botpublic</code> tracciato nel # 1864.

# semantic i18n key (#2542)
settings-shared-links-free-what-title = Cosa farà

# semantic i18n key (#2542)
settings-shared-links-free-what-body-html = L'account gratuito contiene un nome ® non i tuoi file. Quando una macchina non può essere raggiunta direttamente, il relè gestito (<code id="shared-links-relay-host">peer.generalbots.org</code>) conserva solo una copia cifrata del file condiviso e quella copia scade. Non è richiesta alcuna configurazione manuale del relè.

# semantic i18n key (#2542)
settings-shared-links-peer-title = Interruttore di peer principale

# semantic i18n key (#2542)
settings-shared-links-peer-desc-html = Interrompere tutto il traffico P2P per questa installazione. La modalità offline mantiene ogni connessione su <code>127.0.0.1</code>.

# semantic i18n key (#2542)
settings-shared-links-offline-default = Fuori rete (predefinito)

# semantic i18n key (#2542)
settings-shared-links-p2p-opt-in = P2P (opt-in)

# semantic i18n key (#2542)
settings-shared-links-relay-hint-html = L'endpoint del relè è fisso (<code>peer.generalbots.org</code>). Cambiare questa impostazione può richiedere il riavvio dell'app per avere pieno effetto.

# semantic i18n key (#2542)
settings-shared-links-check-again = Verifica di nuovo

# semantic i18n key (#2542)
settings-admin-bots-loading = Caricamento bot...

# semantic i18n key (#2542)
settings-admin-domain-configuration = Configurazione dominio

# semantic i18n key (#2542)
settings-admin-audit-loading = Caricamento registro audit...

# semantic i18n key (#2542)
settings-updates-subtitle = Verifica l'ultima release di GitHub e vai al download ufficiale

# semantic i18n key (#2542)
settings-updates-desktop-title = Aggiornamenti desktop

# semantic i18n key (#2542)
settings-updates-desktop-checks-html = L'app controlla <code>github.com/generalbots/generalbots/releases/latest</code>. L'installazione è sempre opt-in.

# semantic i18n key (#2542)
settings-updates-check-startup = Verifica aggiornamenti all'avvio

# semantic i18n key (#2542)
settings-updates-check-startup-desc = Esegui al massimo una volta al giorno e mostra solo una notifica. È ancora possibile utilizzare

# semantic i18n key (#2542)
settings-updates-current-version = Versione corrente

# semantic i18n key (#2542)
settings-updates-never = Mai

# semantic i18n key (#2542)
settings-updates-check-now = Verifica ora

# semantic i18n key (#2542)
settings-updates-view-release-notes = Visualizza note di rilascio

# semantic i18n key (#2542)
settings-updates-not-checked-yet = Non ancora controllato.

# semantic i18n key (#2542)
settings-versions-subtitle = Versioni del componente e disponibilità aggiornamenti

# semantic i18n key (#2542)
settings-versions-loading = Caricamento delle informazioni sulla versione...

# semantic i18n key (#2542)
settings-ledger-description = Ogni azione del terminale e del browser, con la decisione di consenso, l'esito e il percorso dello screenshot.

# semantic i18n key (#2542)
settings-ledger-actions-title = Registro azioni

# semantic i18n key (#2542)
settings-ledger-tab-terminal = Terminale

# semantic i18n key (#2542)
settings-ledger-tab-browser = Navigatore

# semantic i18n key (#2542)
settings-ledger-tab-budgets = Budget

# semantic i18n key (#2542)
settings-ledger-tab-ttft = TTFT

# semantic i18n key (#2542)
settings-integrations-subtitle = Connettere servizi esterni e gestire l'accesso API

# semantic i18n key (#2542)
settings-open-integrations = Apri integrazioni

# semantic i18n key (#2542)
settings-personal-access-tokens = Token di accesso personale

# semantic i18n key (#2542)
settings-personal-tokens-desc = Ti permette di chiamare l'API come te stesso (<code>gb_...</code>).Le chiavi del fornitore di modelli sono presenti nell'app Integrations.

# semantic i18n key (#2542)
settings-no-api-keys = Nessuna chiave API ancora creata

# semantic i18n key (#2542)
settings-webhooks-title = Agganci web

# semantic i18n key (#2542)
settings-no-webhooks = Nessun webhook configurato

# semantic i18n key (#2542)
settings-full-catalog = Catalogo completo

# semantic i18n key (#2542)
settings-loading-mcp-servers = Caricamento server MCP

# semantic i18n key (#2542)
settings-agent-skills = Competenze agente

# semantic i18n key (#2542)
settings-import-skill = Importa abilità

# semantic i18n key (#2542)
settings-loading-skills = Capacità di carico

# semantic i18n key (#2542)
settings-ai-accounts-subtitle = Le sottoscrizioni ai piani Claude Code e ChatGPT sono per utente. Le credenziali rimangono nella VM dell'agente o nel caveau locale; solo lo stato e i metadati di visualizzazione vengono memorizzati qui.

# semantic i18n key (#2542)
settings-subscription-accounts = Conti di abbonamento

# semantic i18n key (#2542)
settings-ai-accounts-desc = Connettere un account, quindi assegnarlo a un tipo di agente Vibe

# semantic i18n key (#2542)
settings-loading-ai-accounts = Caricamento account AI...

# Per-agent model toggles and "use in chat" (#3260)
settings-ai-accounts-models-hint = Gli agenti connessi elencano i modelli che appaiono nel menu della chat.
settings-ai-models-title = Modelli nel menu della chat
settings-ai-models-tip = Attiva i modelli di questo agente che devono apparire nel menu della chat.
settings-ai-models-count = { $on } di { $total } attivi
settings-ai-models-agent-default = Predefinito dell'agente
settings-ai-models-default-chip = Predefinito
settings-ai-models-loading = Lettura dei modelli dell'agente…
settings-ai-models-empty = L'agente non ha indicato modelli.
settings-ai-models-read-failed = Impossibile leggere i modelli dell'agente:
settings-ai-models-saving = Salvataggio…
settings-ai-models-saved = Salvato.
settings-ai-models-save-failed = Impossibile salvare:
settings-ai-models-not-linked = Nessun account è ancora collegato a questo agente. Collegalo sopra e i suoi modelli compariranno qui.
settings-ai-models-off-hint = Un modello disattivato esce dal menu della chat; una conversazione che lo ha ancora scelto viene rifiutata come disattivato e rimanda a questo pannello.
settings-ai-models-preview-title = Modelli offerti da questo agente
settings-ai-models-preview-tip = Collega l'account qui sopra per scegliere quali di questi modelli compaiono nel menu della chat.
settings-ai-models-preview-hint = Solo lettura per ora: il menu della chat elenca solo i modelli di un agente collegato. Questi sono i modelli che offrirà quando collegherai l'account qui sopra.
settings-ai-use-chat = Usa nella chat
settings-ai-use-chat-done = In uso nella chat: le nuove conversazioni partono con questo agente e l'interruttore Agente si attiva.
settings-ai-use-chat-failed = Impossibile impostare il modello della chat:
settings-ai-use-for-vibe = Usa per Vibe
settings-ai-status-linked = Connesso
settings-ai-status-connecting = Connessione…
settings-ai-status-expired = Scaduto
settings-ai-status-error = Connessione non riuscita
settings-ai-status-off = Non connesso
settings-ai-no-providers = Nessun provider di account IA disponibile in questa versione.
settings-ai-unavailable = Account IA non disponibili:
settings-ai-none-connected = Nessun account in abbonamento è ancora connesso.
settings-ai-connect-starting = Avvio dell'accesso…
settings-ai-code-message = Codice: { $code } — apri l'URL e inserisci questo codice nel browser.
settings-ai-pair-code = Codice di abbinamento: { $code } — apri l’estensione browser di General Bots → Free AI Router e inseriscilo.
settings-ai-code-placeholder = Incolla il codice di autorizzazione
settings-ai-submit-code = Invia codice
settings-ai-no-active-bot = Nessun bot attivo; apri prima un bot.
settings-ai-vibe-assigned = { $provider } assegnato allo slot Vibe { $agent } ({ $model }).
settings-ai-desc-claude = Esegue la CLI di Claude Code nella VM del tuo agente; la credenziale non ne esce mai.
settings-ai-desc-chatgpt = Usa il tuo piano ChatGPT tramite il loopback OAuth locale; il token risiede in Vault.
settings-ai-desc-codex = Flusso di abbonamento della CLI Codex (configurazione in corso).
settings-ai-desc-antigravity = Flusso account Antigravity (configurazione in corso).
settings-ai-desc-free = Usa fornitori di IA gratuiti tramite l’estensione browser di General Bots; le credenziali restano nel tuo browser.
settings-ai-desc-generic = Abbonamento a un account IA.
settings-ai-vibe-reasoning = Ragionamento
settings-ai-vibe-agentic = Agentico
settings-ai-vibe-fast = Rapido

# semantic i18n key (#2542)
settings-vibe-subtitle = Assegni un provider LLM a ciascun tipo di agente Vibe. I provider sono definiti in Integrazioni → Provider modello (BYOK) o nello store Cloud.

# semantic i18n key (#2542)
settings-agent-llm-providers = Provider LLM agente

# semantic i18n key (#2542)
settings-agent-llm-providers-desc = Ogni tipo di agente instrada le proprie esecuzioni al fornitore selezionato qui per questo ramo.

# semantic i18n key (#2542)
settings-loading-agent-providers = Caricatore di agenti...

# semantic i18n key (#2542)
settings-privacy-subtitle = Gestisci le impostazioni dei tuoi dati e della tua privacy

# semantic i18n key (#2542)
settings-privacy-preferences = Preferenze sulla privacy

# semantic i18n key (#2542)
settings-profile-visibility = Visibilità del profilo

# semantic i18n key (#2542)
settings-profile-visibility-desc = Chi può vedere il tuo profilo

# semantic i18n key (#2542)
settings-contacts-only = Solo contatti

# semantic i18n key (#2542)
settings-online-status = Stato in linea

# semantic i18n key (#2542)
settings-online-status-desc = Mostra quando sei online

# semantic i18n key (#2542)
settings-read-receipts = Leggi ricevute

# semantic i18n key (#2542)
settings-read-receipts-desc = Fai sapere agli altri quando hai letto i messaggi

# semantic i18n key (#2542)
settings-your-data = I tuoi dati

# semantic i18n key (#2542)
settings-export-data = Esporta dati

# semantic i18n key (#2542)
settings-export-data-desc = Scarica tutti i suoi dati in un formato portatile

# semantic i18n key (#2542)
settings-delete-account-title = Elimina definitivamente il tuo account e tutti i dati associati

# semantic i18n key (#2542)
settings-delete-my-account = Elimina il mio account

# semantic i18n key (#2542)
settings-memory-subtitle = Quello che l'assistente ricorda di te attraverso le conversazioni

# semantic i18n key (#2542)
settings-remembered-facts = Fatti ricordati

# semantic i18n key (#2542)
settings-memory-facts-desc = Questi fatti vengono inviati con ogni messaggio in modo da risposte rimanere coerenti tra le conversazioni. Rimuovere tutto ciò che non si desidera più l'assistente da utilizzare.

# semantic i18n key (#2542)
settings-memory-all-scopes = Tutti gli ambiti

# semantic i18n key (#2542)
settings-memory-global-all-bots = Globale (tutti i bot)

# semantic i18n key (#2542)
settings-memory-bot-specific = Specifico del bot

# semantic i18n key (#2542)
settings-default-scope = predefinito

# semantic i18n key (#2542)
settings-manage-memories = Gestisci le memorie

# semantic i18n key (#2542)
settings-manage-memories-desc = I ricordi sono creati dall' assistente. Modificali o rimuovili qui.

# semantic i18n key (#2542)
settings-no-plan-info = Non è possibile gestire informazioni di piano da questo spiegamento.

# semantic i18n key (#2542)
settings-manage-plan-on-cloud = Gestisci il piano su Cloud

# semantic i18n key (#2542)
settings-add-method = Aggiungi metodo

# semantic i18n key (#2542)
settings-no-payment-method = Nessun metodo di pagamento sul file.

# semantic i18n key (#2542)
settings-add-method-on-cloud = Aggiungi metodo sul cloud

# semantic i18n key (#2542)
settings-no-invoices = Nessuna fattura per questo conto.

# semantic i18n key (#2542)
settings-view-invoices-on-cloud = Visualizza le fatture su Cloud

# semantic i18n key (#2542)
settings-skills-placeholder = 
    Paste a SKILL.md package:
    ---
    name: deploy-check
    description: Verify a deploy before announcing it
    ---
    1. …
settings-memory-search-placeholder = Cerca nei ricordi...
settings-notification-recipient-placeholder = you@example.com

# semantic i18n key (#2542)
settings-profile-placeholder-display-name = John Doe
settings-profile-placeholder-username = johndoe
settings-profile-placeholder-email = john@example.com
settings-profile-placeholder-public-display-name = Il tuo nome
settings-profile-placeholder-public-bio = Una breve descrizione visibile sul suo profilo pubblico...
settings-profile-placeholder-phone = +1 (555) 000-0000
settings-profile-placeholder-location = Città, Paese
settings-profile-placeholder-website = https://example.com

# semantic i18n key (#2542)
settings-placeholder-dns-hostname = mybot.example.com
settings-placeholder-dns-target = 192.168.1.1 o target.domain.com
settings-placeholder-api-key-name = Chiave di produzione
settings-placeholder-api-key-scopes = utente, amministratore
settings-placeholder-api-key-expiry = 90
settings-placeholder-webhook-url = https://example.com/hooks/gb
settings-placeholder-webhook-events = user.created, order. completed
os-update-channel = Canale
os-update-size = Dimensioni del download
os-update-usb = Installa dalla chiavetta USB
os-update-slot = Slot attivo: {slot} · canale: {channel} · rollback: {rollback}
weba-title = Costruttore di siti
weba-subtitle = Pubblicare pagine con moduli al XRM
weba-site-name = Nome del sito
weba-slug = Slug
weba-create = Crei un sito
weba-refresh = Aggiorna
weba-domain = Dominio personalizzato
weba-domain-save = Imposta dominio
weba-campaign = Link campagna
weba-campaign-save = Crei un link
weba-publish = Pubblica
weba-unpublish = Non pubblicare
weba-preview = Anteprima
weba-domain-pending = Verifica dominio in attesa:
weba-campaign-created = Link campagna:
weba-created = Sito creato:
weba-published = Sito pubblicato.
weba-unpublished = Sito inedito.
weba-error = Non è stato possibile caricare i siti:
weba-submissions-count = Invii: 
weba-submissions-campaign = Campagna: 
theme-high-contrast = Alto contrasto
theme-load-failed-title = Tema non modificato
theme-load-failed-body = Impossibile caricare il tema "{ $theme }". È stato mantenuto il tema precedente.
theme-updated = Tema aggiornato

# Shell switching (assistant / windowed suite)
settings-shell-assistant = Modalità assistente
settings-shell-assistant-desc = Torna al chat-first assistente shell. Le tue conversazioni rimangono qui.
settings-shell-assistant-open = Assistente aperto

# Settings → Usage & limits (.ftl keys added for the Settings port)
eng-short-local = Locale
eng-short-free = Libero
eng-short-own-key = Chiave propria
eng-short-acp = Abbonamento
eng-group-local = Modelli locali
eng-group-free = Modello libero
eng-group-own-key = Chiavi proprie
eng-group-acp = Abbonamenti
eng-detail-acp = Agente aggiunto
settings-limits = & Limiti di utilizzo
lim-title = & Limiti di utilizzo
lim-subtitle = Quanto ogni motore può utilizzare.
lim-intro = Ogni tipo di motore ha un limite diverso: quota di abbonamento, spesa della tua chiave, limite del servizio gratuito o capacità di questo computer.
lim-engine-types = Tipi di motore
lim-refresh = Aggiorna
lim-refresh-tip = Leggi di nuovo i limiti ora
lim-updated = Aggiornato al
lim-refreshing = Rinfrescante...
lim-refresh-fail = Impossibile aggiornare ora.
lim-loading = Limiti di caricamento...
lim-unavailable = Questo server non espone i limiti di utilizzo.
lim-load-fail = Non è stato possibile caricare i limiti: %e
lim-no-data = Questo motore non ha ancora segnalato limiti.
lim-none-acp = L'agente non ha segnalato la quota di piano.
lim-none-key = Il provider non segnala la spesa della chiave. Controlla il cruscotto del provider.
lim-none-free = Il servizio gratuito fissa la sua indennità e non la riferisce.
lim-none-local = Il modello locale non ha quote di utilizzo. Il limite è la capacità di questo computer.
lim-local-capacity-live = Slot di generazione: { $slots }; attivi: { $active }; in attesa: { $interactive } interattivi e { $agent } in background; attesa media in coda: { $wait } ms.
lim-w-5h = finestra di 5 ore
lim-w-weekly = Limite settimanale
lim-w-daily = Limite giornaliero
lim-w-requests = Richieste
lim-w-tokens = Token
lim-w-input = Token di ingresso
lim-w-output = Token di uscita
lim-w-plan = Quota piano
lim-within = Entro il limite
lim-close = Vicino al limite
lim-full = Quota di esaurimento
lim-left = %n di %t rimanenti
lim-remaining = %n rimanenti
lim-limit = Limite %n
lim-renew = RENEWS %s
lim-renews-midnight = RENEWS A MIDNIGHT
lim-renews-today = RENEWS AT %s

# #3099 — learned skills (agent-authored badge, review, accept)
settings-skills-unavailable = Competenze non disponibili
settings-skills-unavailable-hint = Il servizio sorgenti non ha risposto.
settings-skills-load-failed = Impossibile caricare le competenze: { $error }
settings-skills-empty = Nessuna competenza installata
settings-skills-empty-hint = Incolla sopra un pacchetto SKILL.md per insegnare a questo bot una procedura riutilizzabile.
settings-skills-count = { $installed } competenze installate, { $learned } apprese dai run
settings-skills-paste-first = Incolla prima un documento SKILL.md
settings-skills-importing = Importazione…
settings-skills-imported = Importata { $name }
settings-skills-import-failed = Importazione non riuscita: { $error }
settings-skill-agent-authored = Scritta dall'agente
settings-skill-run = Appresa dal run { $run }
settings-skill-version = Versione { $version }
settings-skill-review = Rivedi
settings-skill-review-title = Rivedi la competenza appresa
settings-skill-draft = Documento della competenza appresa
settings-skill-diff-summary = { $added } aggiunte, { $removed } rimosse
settings-skill-diff-truncated = … altre { $count } righe
settings-skill-accept = Accetta le modifiche
settings-skill-accepted = Accettata { $name } come versione { $version }
settings-skill-accept-failed = Impossibile accettare la revisione: { $error }
settings-skill-enabled = Attiva
settings-skill-disabled = Disattiva
settings-skill-enable = Attiva
settings-skill-disable = Disattiva
settings-skill-remove = Rimuovi
settings-skill-delete = Elimina
settings-skill-remove-confirm = Eliminare la competenza { $name }? L'operazione è irreversibile.
settings-skill-confirm-title = Conferma
settings-skill-removed = Competenza { $name } rimossa
settings-skill-remove-failed = Rimozione della competenza non riuscita: { $error }
settings-skill-update-failed = Aggiornamento della competenza non riuscito: { $error }
settings-skill-close = Chiudi

# Local inference engine card (#3087) — install, verify and reinstall the
# engine that runs on-device models, ported from the gblite shell.
settings-engine-title = Motore locale
settings-engine-checking = Verifica…
settings-engine-loading = Verifica del motore locale…
settings-engine-state-not-installed = Non installato
settings-engine-state-installing = Installazione
settings-engine-state-updating = Aggiornamento
settings-engine-state-running = In esecuzione
settings-engine-state-stopped = Installato, fermo
settings-engine-state-damaged = File modificati
settings-engine-state-update = Aggiornamento disponibile
settings-engine-state-stalled = Nessun progresso
settings-engine-state-failed = Installazione non riuscita
settings-engine-needed = Necessario per usare i modelli su questo computer. Download di circa { $size } da { $host }.
settings-engine-install = Installa il motore locale
settings-engine-reinstall = Reinstalla il motore locale
settings-engine-update = Aggiorna il motore locale
settings-engine-verify = Verifica i file
settings-engine-verifying = Verifica dei file del motore…
settings-engine-verified = I file del motore corrispondono all'installazione.
settings-engine-verified-recorded = I file del motore sono stati registrati come riferimento per le verifiche future.
settings-engine-build = Versione del motore: { $build }
settings-engine-update-hint = È disponibile una versione più recente del motore ({ $build }). I modelli recenti si aprono solo con essa. Download di circa { $size } da { $host }.
settings-engine-damaged-hint = I file del motore sono cambiati dopo l'installazione. Reinstallalo per usare i modelli locali.
settings-engine-progress = { $stage } · { $elapsed }
settings-engine-stalled-hint = L'installazione non è terminata dopo { $elapsed }. Potrebbe essere ancora in corso in background; ricarica la pagina per verificare.
settings-engine-started = L'installazione è iniziata. Continua anche se lasci questa pagina.
settings-engine-blocked-running = Un'installazione è già in corso. Attendi che finisca.
settings-engine-blocked-disk = Spazio su disco insufficiente: servono almeno 500 MB.
settings-engine-blocked = L'installazione non può iniziare: { $reason }
settings-engine-start-failed = L'installazione non è potuta iniziare ({ $code }).
settings-engine-confirm = Scaricare circa { $size } da { $host } e installare il motore locale? I modelli su questo computer non funzionano senza.
settings-engine-confirm-update = Scaricare circa { $size } da { $host } e sostituire il motore locale? Il modello in uso si ferma durante la sostituzione. Se il nuovo motore non funziona, il precedente viene ripristinato.
settings-engine-confirm-title = Motore locale
settings-engine-fail-in-use = Non è stato possibile fermare il motore in uso per la sostituzione. Chiudi gli altri programmi che usano il modello locale e riprova.
settings-engine-fail-download = Il download del nuovo motore non è riuscito. Il motore precedente è ancora installato.
settings-engine-fail-new = Il nuovo motore non è riuscito ad avviare il modello in uso. Il motore precedente è stato ripristinato.
settings-engine-fail-install = Non è stato possibile installare il motore locale. Controlla la connessione a internet e riprova.
settings-engine-fail-integrity = I file del motore sono cambiati dopo l'installazione, quindi non è stato avviato. Reinstalla il motore locale.
settings-engine-fail-generic = L'installazione del motore non è riuscita.
settings-engine-fail-reason = Ultimo tentativo: { $reason }
settings-engine-fail-not-installed = Il motore locale non è ancora installato.
settings-engine-fail-already = Il motore locale è già installato.
settings-engine-load-failed = Impossibile leggere lo stato del motore locale: { $error }
settings-engine-stage-stopping = Arresto del motore in uso…
settings-engine-stage-downloading = Download e installazione del motore…
settings-engine-stage-starting = Avvio del modello con il nuovo motore…
settings-engine-stopped-hint = Installato. Si avvia quando scegli un modello su questo computer.
settings-engine-running-hint = Il motore è in esecuzione.

# Starting the chosen local model from the engine card (#3087) — the
# failure sentence names the code a refused start answers with.
settings-engine-start = Avvia il modello locale
settings-engine-start-again = Avvia di nuovo il modello locale
settings-engine-starting = Avvio del modello locale…
settings-engine-start-ok = Il modello locale è in esecuzione.
settings-engine-model-failed = Il modello locale non è riuscito ad avviarsi.
settings-engine-start-too-old = Il motore è più vecchio di questo modello. Aggiorna il motore locale e avvialo di nuovo.
settings-engine-start-memory = Non c'è memoria libera sufficiente per questo modello. Scegline uno più piccolo in questa pagina.
settings-engine-start-missing = Il file del modello manca su questo computer. Scaricalo di nuovo e avvialo.
settings-engine-start-no-model = Scegli prima un modello di questo computer, poi avvialo di nuovo.
settings-engine-loaded = Modello caricato: { $model }
settings-oda-activated = { $model } è il modello di questo computer ed è in esecuzione.
settings-oda-activated-restart = { $model } è il modello di questo computer. Riavvia l'applicazione per usarlo.
settings-oda-activate-failed = Non è stato possibile attivare il modello. { $reason }
settings-oda-confirm-switch = Cambiare il modello di questo computer? Il motore si riavvia ora con il nuovo modello.
settings-sandbox-backends = Backend di comando disponibili
settings-sandbox-saving = Salvataggio del backend della sessione…

# #3246 — Vibe limits: the branch policy record (cap / run timeout / price)
# and the per-project run limits the Settings → Vibe panel edits.
settings-vibe-limits-title = Limiti di Vibe
settings-vibe-limits-desc = Quanti progetti mantiene un ramo, quanto può durare un'esecuzione e il prezzo di un modello assente dalla tabella dei prezzi. Sono salvati nel record del ramo, non nell'ambiente.
settings-vibe-limits-cap = Progetti per tipo
settings-vibe-limits-cap-desc = Quanti progetti di un solo tipo questo ramo può mantenere.
settings-vibe-limits-timeout = Tempo massimo di esecuzione (secondi)
settings-vibe-limits-timeout-desc = Limite rigido di un'esecuzione dell'agente.
settings-vibe-limits-price = Prezzo per 1M di token
settings-vibe-limits-price-desc = Usato per un modello senza prezzo nella tabella.
settings-vibe-limits-range-cap = tra 1 e 100
settings-vibe-limits-range-timeout = tra 30 e 86400 secondi (24 ore)
settings-vibe-limits-range-price = zero o più
settings-vibe-limits-ceiling = Consentito: { $range }
settings-vibe-limits-number = Inserisci un numero per { $field }.
settings-vibe-limits-out-of-range = { $field } deve essere { $range }.
settings-vibe-limits-save = Salva i limiti del ramo
settings-vibe-limits-saving = Salvataggio…
settings-vibe-limits-saved = Limiti del ramo salvati.
settings-vibe-limits-save-fail = Impossibile salvare i limiti: { $error }
settings-vibe-limits-admin-only = Solo un amministratore dell'organizzazione può modificare i limiti del ramo.
settings-vibe-limits-forbidden = Non hai il permesso di vedere o modificare questi limiti.
settings-vibe-limits-loading = Caricamento dei limiti di Vibe…
settings-vibe-limits-load-fail = Impossibile caricare i limiti di Vibe: { $error }
settings-vibe-limits-no-branch = Nessun progetto Vibe ancora, quindi i limiti del ramo mostrano i valori del codice. Crea un progetto per modificarli.
settings-vibe-limits-project-title = Limiti del progetto
settings-vibe-limits-project-desc = Valori specifici del progetto per tempo massimo e prezzo. Il limite dei progetti appartiene al ramo.
settings-vibe-limits-project = Progetto
settings-vibe-limits-project-none = Nessun progetto
settings-vibe-limits-project-save = Salva i limiti del progetto
settings-vibe-limits-project-saved = Limiti del progetto salvati.

# Assistant › Account and password surface (#3293).
# The assistant settings pages paint Portuguese/English text; the shell maps
# the English value back to one of these keys (A.settingsKeyFor, in
# botui/ui/suite/assistant/modules/01_state.js) so the surface reads in all
# ten locales. Keep the English value identical to the string in
# 09d_settings_profile.js: the index matches by exact text.
settings-account-title = Account
settings-account-subtitle = Chi sta usando l’assistente?
settings-account-appearance = Come appari nella chat
settings-account-name-placeholder = Come vuoi essere chiamato?
settings-account-avatar-colour = Colore dell’avatar
settings-account-preview = Anteprima
settings-account-preview-message = Riassumi questa lettera in tre punti.
settings-account-name = Nome
settings-account-email = E-mail
settings-account-access = Accesso
settings-account-created = Creato al primo avvio di questo computer
settings-account-save-fail = Impossibile salvare il profilo.
settings-account-role-user = Utente
settings-account-swatch-graphite = Grafite
settings-account-swatch-accent = Accento
settings-password-change = Cambia password
settings-password-current = Password attuale
settings-password-new = Nuova password
settings-password-confirm = Conferma la nuova password
settings-password-hint = Almeno 8 caratteri, con una lettera maiuscola, una minuscola, un numero e un simbolo. Le altre sessioni verranno chiuse.
settings-password-show = Mostra password
settings-password-changed = Password cambiata. Usa la nuova al prossimo accesso.
settings-password-changed-mailboxes = Password aggiornata per l'accesso e { $count } casella/e di posta.
settings-password-error-too-short = La nuova password deve avere almeno 8 caratteri.
settings-password-error-too-long = La nuova password può avere al massimo 128 caratteri.
settings-password-error-needs-lowercase = La nuova password deve contenere una lettera minuscola.
settings-password-error-needs-uppercase = La nuova password deve contenere una lettera maiuscola.
settings-password-error-needs-digit = La nuova password deve contenere un numero.
settings-password-error-needs-symbol = La nuova password deve contenere un simbolo, come ! o #.
settings-password-error-unchanged = La nuova password deve essere diversa da quella attuale.
settings-password-error-current-wrong = La password attuale non è corretta.
settings-password-error-refused = La directory ha rifiutato questa password. Scegline un’altra.
settings-password-error-directory-unavailable = Il servizio password non è disponibile ora. Riprova tra un istante.
settings-password-error-not-saved = Impossibile salvare la nuova password.
settings-password-error-mismatch = La nuova password e la conferma non coincidono.
settings-password-error-generic = Impossibile cambiare la password. Riprova.

# #3363 — suite audit: explicit empty/denied/unavailable states and mobile recovery.
settings-profile-saved = Profilo aggiornato

# Hardcoded UI strings moved to the catalogue (#i18n gate)
settings-theme-default = default
error-save-failed = Impossibile salvare le modifiche.
settings-ai-pair-qr-alt = Codice QR di abbinamento
settings-ai-pair-open = Apri pagina di abbinamento
settings-ai-pair-expires = Il codice scade tra { $minutes } minuti.
settings-pair-device-title = Abbina un dispositivo
settings-pair-device-desc = Genera un codice QR o un codice breve per accedere su un altro dispositivo senza digitare la password.
settings-pair-device-action-title = Accedi su un altro dispositivo
settings-pair-device-action-desc = Apri la pagina di accesso su quel dispositivo e scansiona il codice QR oppure inserisci il codice qui sotto.
settings-pair-device-start = Genera codice
settings-pair-device-regenerate = Genera nuovo codice
settings-pair-device-code-label = Codice di abbinamento
settings-pair-device-open = Apri pagina di abbinamento
settings-pair-device-expires = Il codice scade tra { $minutes } minuti.
settings-pair-device-expired = Questo codice è scaduto. Generane uno nuovo.
settings-pair-device-inactive = Questo codice non è più attivo. Controlla l’altro dispositivo.
settings-pair-device-claimed = Dispositivo abbinato. L’altro dispositivo ora è connesso.
settings-pair-device-error = Impossibile generare un codice di abbinamento: { $error }
settings-pair-device-unavailable = L’abbinamento non è disponibile in questo momento.
settings-pair-device-qr-alt = Codice QR per abbinare un dispositivo
settings-pair-device-cancel = Annulla richiesta
settings-pair-device-approved = Richiesta approvata. In attesa dell’altro dispositivo.
settings-pair-device-denied = Richiesta di abbinamento negata.
settings-pair-device-cancelled = Richiesta di abbinamento annullata.
settings-pair-device-request-device = Dispositivo richiedente: { $device }
settings-pair-device-purpose = Scopo: { $purpose }

# Settings MVP: app permissions, directory policy, account preferences (#4773)
settings-app-permissions-title = Autorizzazioni app
settings-app-permissions-subtitle = App in cui l'assistente può agire senza chiedere di nuovo. Revoca un'autorizzazione per richiedere di nuovo l'approvazione.
settings-app-permissions-list-title = Autorizzazioni concesse
settings-app-permissions-hint = La revoca rimuove l'autorizzazione salvata; l'azione successiva richiederà di nuovo il consenso.
settings-app-permissions-loading = Caricamento autorizzazioni app…
settings-app-permissions-scope-always = Sempre
settings-app-permissions-scope-run = Questa esecuzione
settings-app-permissions-scope-workspace = Questo workspace
settings-app-permissions-scope-conversation = Questa conversazione
settings-app-permissions-revoked-status = Revocata
settings-app-permissions-active = Attiva
settings-app-permissions-expired = Scaduta
settings-app-permissions-no-expiry = Nessuna scadenza
settings-app-permissions-expires = Scade il {date}
settings-app-permissions-empty = Nessuna autorizzazione app salvata per il tuo account.
settings-app-permissions-scope = Ambito
settings-app-permissions-revoke = Revoca
settings-app-permissions-denied = Non hai l'autorizzazione per visualizzare le autorizzazioni app.
settings-app-permissions-sign-in = Accedi di nuovo per gestire le autorizzazioni app.
settings-app-permissions-error = Le autorizzazioni app non sono disponibili al momento. Riprova.
settings-app-permissions-revoking = Revoca dell'autorizzazione…
settings-app-permissions-revoked = Autorizzazione revocata. La prossima azione richiederà di nuovo il consenso.
settings-app-permissions-not-found = Quell'autorizzazione è già stata rimossa.
settings-app-permissions-revoke-failed = Impossibile revocare l'autorizzazione. Riprova.
settings-directory-policy-title = Criteri directory
settings-directory-policy-subtitle = Regole password applicate dalla directory delle identità e criteri MFA attualmente in vigore.
settings-directory-policy-open-directory = Apri console directory
settings-directory-policy-password-title = Criteri password
settings-directory-policy-password-desc = Il salvataggio invia queste regole alla directory delle identità e le usa alla prossima impostazione di una password.
settings-directory-policy-min-length = Lunghezza minima
settings-directory-policy-max-length = Lunghezza massima
settings-directory-policy-require-lowercase = Richiedi lettere minuscole
settings-directory-policy-require-uppercase = Richiedi lettere maiuscole
settings-directory-policy-require-digit = Richiedi un numero
settings-directory-policy-require-symbol = Richiedi un simbolo
settings-directory-policy-max-length-note = La directory non ha un campo di lunghezza massima; il massimo è applicato da General Bots quando si imposta una password.
settings-directory-policy-save = Salva criteri password
settings-directory-policy-mfa-title = Autenticazione a più fattori
settings-directory-policy-mfa-desc = Criteri MFA effettivi letti dalla policy di accesso della directory.
settings-directory-policy-loading = Caricamento criteri directory…
settings-directory-policy-mfa-note = L'MFA è di sola lettura qui di proposito: imporla prima che gli account registrino un fattore può bloccarli. Modificala nella console della directory.
settings-directory-policy-unavailable = I criteri MFA della directory non sono disponibili.
settings-directory-policy-yes = Sì
settings-directory-policy-no = No
settings-directory-policy-unknown = Sconosciuto
settings-directory-policy-mfa-force = MFA richiesta
settings-directory-policy-mfa-second = Secondi fattori
settings-directory-policy-mfa-multi = Fattori multipli
settings-directory-policy-source-directory = Criteri directory
settings-directory-policy-source-local = Predefiniti locali (directory non disponibile)
settings-directory-policy-source-unavailable = Non disponibile
settings-directory-policy-denied = È necessario l'accesso amministratore per i criteri della directory.
settings-directory-policy-sign-in = Accedi di nuovo per visualizzare i criteri della directory.
settings-directory-policy-load-failed = Impossibile caricare i criteri della directory.
settings-directory-policy-invalid-min = La lunghezza minima deve essere almeno 8.
settings-directory-policy-invalid-max = La lunghezza massima deve essere tra il minimo e 128.
settings-directory-policy-invalid-classes = Richiedi almeno una classe di caratteri.
settings-directory-policy-saving = Salvataggio criteri password…
settings-directory-policy-saved = Criteri password salvati.
settings-directory-policy-invalid = La directory ha rifiutato queste regole. Controlla i valori e riprova.
settings-directory-policy-save-failed = Impossibile salvare i criteri password. Riprova.
settings-preferences-saved = Salvato nel tuo account.
settings-preferences-save-failed = Impossibile salvare le preferenze. Riprova.
settings-preferences-load-failed = Impossibile caricare le preferenze salvate; vengono mantenute le scelte di questo browser.

# #4638 — paired device revocation in Settings → Security.
settings-pair-device-list-title = Dispositivi associati
settings-pair-device-list-empty = Nessun dispositivo associato.
settings-pair-device-unknown = Dispositivo sconosciuto
settings-pair-device-purpose-login = Accesso dal browser
settings-pair-device-purpose-free-ai = Router IA gratuito
settings-pair-device-last-seen = Ultimo accesso: { $time }
settings-pair-device-revoke = Revoca
settings-pair-device-revoked = Dispositivo revocato.
settings-pair-device-load-failed = Impossibile caricare i dispositivi associati.
