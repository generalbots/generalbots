# General Bots — en — Chat turn indicator (#2098)
# One .ftl per feature; keys are identical across all ten locales.

status-sending = Invio...
status-slow = Il fornitore è lento... ancora in attesa
chat-slow-hint = Il modello è lento a rispondere

# Engine status, external-send confirmation and author heading (#3257)
chat-engine-status-label = Modello e destinazione
chat-engine-on-this-computer = su questo computer
chat-engine-on-your-network = sulla tua rete
chat-engine-network-with-host = sulla tua rete ({ $host })
chat-engine-external = esterno
chat-engine-external-with-host = esterno: { $host }
chat-external-confirm-title = Conferma
chat-external-confirm-body = Hai scelto { $model }. Ciò che scrivi e alleghi verrà inviato a { $host }, fuori da questo computer. Continuare?
chat-external-confirm-denied = Hai rifiutato questo host in precedenza. Continua solo se è quello che vuoi.
chat-external-confirm-cancel = Annulla
chat-external-confirm-stay-local = Resta sul modello locale
chat-external-confirm-continue = Continua
chat-author-you = Tu
chat-author-assistant = Assistente

# Usage and limits drawer + composer Fast toggle (#3258)
# Same keys in all ten locales; values read from /api/llm/limits only.
chat-usage-trigger = Vedi utilizzo e limiti
chat-usage-fast = Rapido
chat-usage-fast-title = Risposte più rapide e brevi. Aumenta il consumo.
chat-usage-title = Utilizzo e limiti
chat-usage-close = Chiudi
chat-usage-limits = Limiti
chat-usage-current = In uso
chat-usage-no-model = Nessun modello attivo
chat-usage-refresh = Aggiorna
chat-usage-refreshing = Aggiornamento…
chat-usage-refresh-failed = Impossibile aggiornare ora.
chat-usage-checked-at = Aggiornato alle { $time }
chat-usage-loading = Lettura dei limiti…
chat-usage-unavailable = Utilizzo e limiti non sono disponibili ora.
chat-usage-empty = Questo server non segnala i limiti dei motori.
chat-usage-no-bars = Questo motore non segnala limiti né rinnovi. Verifica con il fornitore.
chat-usage-local-open = Nessuna quota e nessun costo. Il limite è la memoria di questo computer.
chat-usage-local-hw = { $device } · { $vram } GB di memoria video
chat-usage-unlimited = Nessuna quota
chat-usage-provenance = Come è stato letto: { $parts }
chat-usage-seen = visto { $when }
chat-usage-refresh-note = Impossibile leggerlo ora; è mostrato l’ultimo valore noto.
chat-usage-adjust = Regola i limiti nelle Impostazioni
chat-usage-reset-unknown = Rinnovo non segnalato
chat-usage-value-left-of = { $remaining } di { $limit } rimasti
chat-usage-value-left = { $remaining } rimasti
chat-usage-value-limit = limite { $limit }
chat-usage-reset-midnight = si rinnova a mezzanotte
chat-usage-reset-at = si rinnova alle { $time }
chat-usage-reset-on = si rinnova { $when }
chat-usage-window-5h = Finestra di 5 ore
chat-usage-window-weekly = Limite settimanale
chat-usage-window-requests = Richieste
chat-usage-window-tokens = Token
chat-usage-window-input = Token di input
chat-usage-window-output = Token di output
chat-usage-window-daily = Limite giornaliero
chat-usage-window-weekly-opus = Limite settimanale · Opus
chat-usage-window-weekly-sonnet = Limite settimanale · Sonnet
chat-usage-window-plan = Quota del piano
chat-usage-status-within = Entro il limite
chat-usage-status-warning = Vicino al limite
chat-usage-status-rejected = Quota esaurita
chat-usage-how-live = letto dal servizio all’aggiornamento
chat-usage-how-answer = segnalato a ogni risposta
chat-usage-how-none = lo segnala solo quando la quota è esaurita
chat-usage-source-session = sessione dell’agente
chat-usage-source-service = letto dal servizio
chat-usage-source-turn = ultima risposta dell’agente
chat-usage-source-headers = risposta del fornitore
chat-usage-silent-codex = Codex non ha ancora segnalato la sua quota. Tocca Aggiorna per leggerla ora, o invia un messaggio con Codex.
chat-usage-silent-claude = Claude Code segnala la quota a ogni risposta e non ha ancora risposto dall’avvio del server. Puoi vederla anche su claude.ai, in Impostazioni › Utilizzo.
chat-usage-silent-antigravity = Antigravity non segnala limiti qui. Controlla la quota in Antigravity, con lo stesso account Google.
chat-usage-silent-plan = Il piano segnala i limiti a ogni risposta e non ci sono risposte dall’avvio del server.
chat-usage-silent-api-key = Questo fornitore non ha ancora inviato limiti. Arrivano con ogni risposta, quando il fornitore li segnala.
