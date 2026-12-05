# General Bots — de — Chat turn indicator (#2098)
# One .ftl per feature; keys are identical across all ten locales.

status-sending = Wird gesendet…
status-slow = Der Anbieter ist langsam… warte noch
chat-slow-hint = Das Modell antwortet langsam — du kannst stoppen und es erneut versuchen.

# Engine status, external-send confirmation and author heading (#3257)
chat-engine-status-label = Modell und Ziel
chat-engine-on-this-computer = auf diesem Rechner
chat-engine-on-your-network = in Ihrem Netzwerk
chat-engine-network-with-host = in Ihrem Netzwerk ({ $host })
chat-engine-external = extern
chat-engine-external-with-host = extern: { $host }
chat-external-confirm-title = Bestätigung
chat-external-confirm-body = Sie haben { $model } gewählt. Was Sie schreiben und anhängen, wird an { $host } gesendet, außerhalb dieses Rechners. Fortfahren?
chat-external-confirm-denied = Sie haben diesen Host zuvor abgelehnt. Fahren Sie nur fort, wenn Sie es so meinen.
chat-external-confirm-cancel = Abbrechen
chat-external-confirm-stay-local = Beim lokalen Modell bleiben
chat-external-confirm-continue = Fortfahren
chat-author-you = Sie
chat-author-assistant = Assistent

# Usage and limits drawer + composer Fast toggle (#3258)
# Same keys in all ten locales; values read from /api/llm/limits only.
chat-usage-trigger = Nutzung und Limits anzeigen
chat-usage-fast = Schnell
chat-usage-fast-title = Schnellere, kürzere Antworten. Erhöht den Verbrauch.
chat-usage-title = Nutzung und Limits
chat-usage-close = Schließen
chat-usage-limits = Limits
chat-usage-current = In Verwendung
chat-usage-no-model = Kein aktives Modell
chat-usage-refresh = Aktualisieren
chat-usage-refreshing = Wird aktualisiert…
chat-usage-refresh-failed = Aktualisierung gerade nicht möglich.
chat-usage-checked-at = Aktualisiert um { $time }
chat-usage-loading = Limits werden gelesen…
chat-usage-unavailable = Nutzung und Limits sind gerade nicht verfügbar.
chat-usage-empty = Dieser Server meldet keine Motor-Limits.
chat-usage-no-bars = Dieser Motor meldet weder Limits noch Erneuerung. Prüfen Sie es beim Anbieter.
chat-usage-local-open = Kein Kontingent und keine Kosten. Die Grenze ist der Arbeitsspeicher dieses Computers.
chat-usage-local-hw = { $device } · { $vram } GB Grafikspeicher
chat-usage-unlimited = Kein Kontingent
chat-usage-provenance = So wurde dies gelesen: { $parts }
chat-usage-seen = gesehen { $when }
chat-usage-refresh-note = Konnte gerade nicht gelesen werden; letzter bekannter Wert wird angezeigt.
chat-usage-adjust = Limits in den Einstellungen anpassen
chat-usage-reset-unknown = Erneuerung nicht gemeldet
chat-usage-value-left-of = { $remaining } von { $limit } übrig
chat-usage-value-left = { $remaining } übrig
chat-usage-value-limit = Limit { $limit }
chat-usage-reset-midnight = Erneuert sich um Mitternacht
chat-usage-reset-at = Erneuert sich um { $time }
chat-usage-reset-on = Erneuert sich { $when }
chat-usage-window-5h = 5-Stunden-Fenster
chat-usage-window-weekly = Wöchentliches Limit
chat-usage-window-requests = Anfragen
chat-usage-window-tokens = Tokens
chat-usage-window-input = Eingabe-Tokens
chat-usage-window-output = Ausgabe-Tokens
chat-usage-window-daily = Tägliches Limit
chat-usage-window-weekly-opus = Wöchentliches Limit · Opus
chat-usage-window-weekly-sonnet = Wöchentliches Limit · Sonnet
chat-usage-window-plan = Kontingent des Tarifs
chat-usage-status-within = Innerhalb des Limits
chat-usage-status-warning = Nahe am Limit
chat-usage-status-rejected = Kontingent aufgebraucht
chat-usage-how-live = beim Aktualisieren vom Dienst gelesen
chat-usage-how-answer = mit jeder Antwort gemeldet
chat-usage-how-none = meldet es erst, wenn das Kontingent aufgebraucht ist
chat-usage-source-session = Agent-Sitzung
chat-usage-source-service = vom Dienst gelesen
chat-usage-source-turn = letzte Antwort des Agenten
chat-usage-source-headers = Antwort des Anbieters
chat-usage-silent-codex = Codex hat sein Kontingent noch nicht gemeldet. Tippen Sie auf Aktualisieren oder senden Sie eine Nachricht mit Codex.
chat-usage-silent-claude = Claude Code meldet sein Kontingent mit jeder Antwort und hat seit dem Serverstart noch nicht geantwortet. Sie sehen es auch auf claude.ai unter Einstellungen › Nutzung.
chat-usage-silent-antigravity = Antigravity meldet hier keine Limits. Prüfen Sie das Kontingent in Antigravity mit demselben Google-Konto.
chat-usage-silent-plan = Der Tarif meldet seine Limits mit jeder Antwort, und seit dem Serverstart gab es keine Antwort.
chat-usage-silent-api-key = Dieser Anbieter hat noch keine Limits gesendet. Sie kommen mit jeder Antwort, wenn der Anbieter sie meldet.
