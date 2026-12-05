# General Bots — fr — Chat turn indicator (#2098)
# One .ftl per feature; keys are identical across all ten locales.

status-sending = Envoi…
status-slow = Le fournisseur est lent… toujours en attente
chat-slow-hint = Le modèle met du temps à répondre — vous pouvez arrêter et réessayer.

# Engine status, external-send confirmation and author heading (#3257)
chat-engine-status-label = Modèle et destination
chat-engine-on-this-computer = sur cet ordinateur
chat-engine-on-your-network = sur votre réseau
chat-engine-network-with-host = sur votre réseau ({ $host })
chat-engine-external = externe
chat-engine-external-with-host = externe : { $host }
chat-external-confirm-title = Confirmation
chat-external-confirm-body = Vous avez choisi { $model }. Ce que vous écrivez et joignez sera envoyé à { $host }, en dehors de cet ordinateur. Continuer ?
chat-external-confirm-denied = Vous avez refusé cet hôte auparavant. Continuez seulement si c'est voulu.
chat-external-confirm-cancel = Annuler
chat-external-confirm-stay-local = Rester sur le modèle local
chat-external-confirm-continue = Continuer
chat-author-you = Vous
chat-author-assistant = Assistant

# Usage and limits drawer + composer Fast toggle (#3258)
# Same keys in all ten locales; values read from /api/llm/limits only.
chat-usage-trigger = Voir l’usage et les limites
chat-usage-fast = Rapide
chat-usage-fast-title = Réponses plus rapides et plus courtes. Augmente la consommation.
chat-usage-title = Usage et limites
chat-usage-close = Fermer
chat-usage-limits = Limites
chat-usage-current = En cours
chat-usage-no-model = Aucun modèle actif
chat-usage-refresh = Actualiser
chat-usage-refreshing = Actualisation…
chat-usage-refresh-failed = Impossible d’actualiser maintenant.
chat-usage-checked-at = Mis à jour à { $time }
chat-usage-loading = Lecture des limites…
chat-usage-unavailable = L’usage et les limites sont indisponibles pour le moment.
chat-usage-empty = Ce serveur n’indique pas les limites des moteurs.
chat-usage-no-bars = Ce moteur n’indique ni limites ni renouvellement. Vérifiez auprès du fournisseur.
chat-usage-local-open = Aucun quota ni coût. La limite est la capacité de cet ordinateur.
chat-usage-local-hw = { $device } · { $vram } Go de mémoire vidéo
chat-usage-unlimited = Sans quota
chat-usage-provenance = Comment cela a été lu : { $parts }
chat-usage-seen = vu { $when }
chat-usage-refresh-note = Lecture impossible maintenant ; affichage de la dernière valeur connue.
chat-usage-adjust = Régler les limites dans Réglages
chat-usage-reset-unknown = Renouvellement non indiqué
chat-usage-value-left-of = { $remaining } sur { $limit } restants
chat-usage-value-left = { $remaining } restants
chat-usage-value-limit = limite { $limit }
chat-usage-reset-midnight = renouvellement à minuit
chat-usage-reset-at = renouvellement à { $time }
chat-usage-reset-on = renouvellement { $when }
chat-usage-window-5h = Fenêtre de 5 heures
chat-usage-window-weekly = Limite hebdomadaire
chat-usage-window-requests = Requêtes
chat-usage-window-tokens = Jetons
chat-usage-window-input = Jetons d’entrée
chat-usage-window-output = Jetons de sortie
chat-usage-window-daily = Limite quotidienne
chat-usage-window-weekly-opus = Limite hebdomadaire · Opus
chat-usage-window-weekly-sonnet = Limite hebdomadaire · Sonnet
chat-usage-window-plan = Quota du forfait
chat-usage-status-within = Dans la limite
chat-usage-status-warning = Proche de la limite
chat-usage-status-rejected = Quota épuisé
chat-usage-how-live = lu depuis le service à l’actualisation
chat-usage-how-answer = indiqué à chaque réponse
chat-usage-how-none = il ne le signale que lorsque le quota est épuisé
chat-usage-source-session = session de l’agent
chat-usage-source-service = lu depuis le service
chat-usage-source-turn = dernière réponse de l’agent
chat-usage-source-headers = réponse du fournisseur
chat-usage-silent-codex = Codex n’a pas encore indiqué son quota. Touchez Actualiser pour le lire, ou envoyez un message avec Codex.
chat-usage-silent-claude = Claude Code indique son quota à chaque réponse et n’a pas répondu depuis le démarrage du serveur. Vous pouvez aussi le voir sur claude.ai, dans Réglages › Usage.
chat-usage-silent-antigravity = Antigravity n’indique pas de limites ici. Consultez le quota dans Antigravity, avec le même compte Google.
chat-usage-silent-plan = Le forfait indique ses limites à chaque réponse, et aucune réponse n’est arrivée depuis le démarrage du serveur.
chat-usage-silent-api-key = Ce fournisseur n’a pas encore envoyé de limites. Elles arrivent avec chaque réponse, lorsque le fournisseur les indique.
