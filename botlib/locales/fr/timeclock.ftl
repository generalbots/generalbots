timeclock-overtime-request = Demander des heures supplémentaires
timeclock-reason = Motif
timeclock-employee = Employé
timeclock-requested = Demande d'heures supplémentaires envoyée.
timeclock-send-failed = Impossible d'envoyer la demande.
timeclock-network-error = Erreur réseau. Veuillez réessayer.
timeclock-refresh = Actualiser
timeclock-team = Équipe
timeclock-reports = Rapports
timeclock-timezone = Fuseau horaire
timeclock-service-unavailable = Service indisponible
timeclock-title = Pointeuse électronique
timeclock-tab-records = Enregistrements
timeclock-tab-overtime = Heures supplémentaires
timeclock-tab-justifications = Justifications
timeclock-tab-schedule = Planning
timeclock-tab-holidays = Jours fériés
timeclock-tab-audit = Audit
timeclock-date = Date
timeclock-hours = Heures
timeclock-loading-panel = Chargement du tableau de bord…

# semantic i18n key (#2542)
timeclock-employee-placeholder = UUID de l'employé
timeclock-employee-selection-invalid = Choisissez un employé ou saisissez un identifiant valide.

# -----------------------------------------------------------------------------
# #2328 — loading / empty / error state copy
# -----------------------------------------------------------------------------
timeclock-state-empty-title = Aucune entrée pour le moment
timeclock-state-empty-desc = Pointez et ce tableau de bord montre votre journée, vos heures supplémentaires et les validations.

# #3534 — next punch and reconciled workday timeline
timeclock-next-punch = Prochain pointage
timeclock-punch-in = Pointer l'arrivée
timeclock-punch-out = Pointer la sortie
timeclock-break-start = Commencer la pause
timeclock-break-end = Terminer la pause
timeclock-worked-today = Heures travaillées aujourd'hui
timeclock-break-today = Pauses aujourd'hui
timeclock-day-state = État de la journée
timeclock-day-open = En service
timeclock-day-closed = Journée terminée
timeclock-timeline-title = Chronologie de la journée
timeclock-timeline-empty = Aucun pointage aujourd'hui.
timeclock-select-employee = Sélectionnez un employé pour voir le prochain pointage.
timeclock-overtime-close-pending = Une demande d'heures supplémentaires est toujours en cours d'envoi. Fermer n'a masqué que le formulaire.
timeclock-overtime-sent-for = Demande d'heures supplémentaires envoyée pour {employee} le {date}.
timeclock-overtime-refused-for = La demande d'heures supplémentaires de {employee} pour le {date} a été refusée.
timeclock-overtime-unconfirmed-for = La livraison pour {employee} le {date} n'a pas pu être confirmée. Vérifiez Heures supplémentaires.

# #4038 — a repeated submit reuses the pending overtime request
timeclock-overtime-sending = Envoi de la demande d'heures supplémentaires. Fermer cette boîte de dialogue laisse l'envoi en attente.
timeclock-overtime-unconfirmed = La livraison n'a pas pu être confirmée. Vérifiez Heures supplémentaires avant de renvoyer.

# #4782 — report generation and localized fragment surfaces
timeclock-tabs-label = Sections de la pointeuse
timeclock-report-generate = Générer le rapport
timeclock-report-sending = Génération du rapport…
timeclock-report-generated = Rapport généré pour {period}.
timeclock-report-failed = Impossible de générer le rapport : {error}
timeclock-records-empty = Aucun enregistrement sur cette période.
timeclock-overtime-empty = Aucune heure supplémentaire demandée.
timeclock-reports-empty = Aucun rapport généré pour le moment.
timeclock-approve = Approuver
timeclock-col-status = Statut
timeclock-col-actions = Actions
timeclock-col-period = Période
timeclock-col-total-hours = Heures totales
timeclock-col-overtime-hours = Heures supplémentaires
timeclock-col-employees = Employés
timeclock-col-generated-at = Généré le
timeclock-records-count = {count} enregistrement(s)
timeclock-status-open = Ouvert
timeclock-status-complete = Terminé
timeclock-status-pending = En attente
timeclock-status-approved = Approuvé
timeclock-status-rejected = Rejeté
timeclock-clock-in-recorded = Pointage d'arrivée enregistré
timeclock-clock-out-recorded = Pointage de départ enregistré
timeclock-break-start-recorded = Début de pause enregistré
timeclock-break-end-recorded = Fin de pause enregistrée
timeclock-punch-failed = Échec du pointage : {error}

# #4531 — reconciled task allocations, shifts, breaks and verified identity
timeclock-allocation-title = Affectations de tâches
timeclock-allocation-sign-in = Connectez-vous pour enregistrer des heures de tâches.
timeclock-allocation-cross-branch = Cet employé ou cette tâche n'est pas disponible dans l'espace de travail actuel.
timeclock-allocation-unlinked = Votre compte n'est pas vérifié pour cet employé. La présence reste disponible, mais les heures de tâches ne peuvent pas être créditées.
timeclock-allocation-ambiguous = Plusieurs fiches d'employé correspondent à votre compte. La présence reste disponible ; demandez à un administrateur de résoudre le lien avant d'affecter des heures de tâches.
timeclock-allocation-delegated = Vous pouvez pointer pour cet employé, mais les heures de tâches restent sur le compte de l'employé.
timeclock-allocation-open = Poste ouvert (provisoire)
timeclock-allocation-break = Pause (non comptée comme travail)
timeclock-allocation-confirmed = Confirmé
timeclock-allocation-unassigned = Non affecté
timeclock-allocation-pending = Mise à jour en aval en attente ; relancez la réconciliation.
timeclock-allocation-retry = Relancer la réconciliation
timeclock-allocation-switch = Changer de tâche
timeclock-allocation-resume = Reprendre la tâche
timeclock-allocation-none = Aucune tâche sélectionnée ; le temps reste non affecté jusqu'à ce que vous choisissiez une tâche.
timeclock-allocation-error = Impossible de mettre à jour les heures de tâche. Réessayez.
timeclock-allocation-stale = Cette journée a changé dans une autre fenêtre. Actualisez et réessayez.
timeclock-allocation-on-break = Vous êtes en pause. Après la pause, choisissez une tâche à reprendre.
timeclock-allocation-not-clocked-in = Pointez pour commencer à suivre les heures de tâches.
timeclock-allocation-task-unavailable = Cette tâche n'est plus disponible. Choisissez-en une autre ; vous pouvez toujours arrêter la tâche en cours.
timeclock-allocation-conflict = Cette mise à jour de tâche entre en conflit avec une demande précédente. Actualisez et réessayez.
timeclock-allocation-choose-task = Choisissez une tâche…
timeclock-allocation-start = Démarrer la tâche
timeclock-allocation-stop = Arrêter la tâche
timeclock-allocation-assigned = Affecté aujourd'hui
timeclock-allocation-worked = Travaillé aujourd'hui
timeclock-allocation-running = Tâche en cours
timeclock-allocation-open-task = Ouvrir la tâche
timeclock-allocation-task = Tâche
timeclock-allocation-minutes = Minutes
timeclock-allocation-state = Statut
timeclock-allocation-refresh = Actualiser
timeclock-allocation-saving = Enregistrement des heures de tâches…
timeclock-allocation-unconfirmed = La livraison n'a pas pu être confirmée. Réessayez pour répéter la même mise à jour.
timeclock-allocation-reconciled = Heures de tâches réconciliées.
