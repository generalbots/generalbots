# #3253 — Goals template library.
# Keys used by botui/ui/suite/goals (gallery, apply and CRUD) and by the
# New Objective template picker. One key per line; no placeholders.
goals-templates = Plantillas
goals-templates-hint = Esqueletos de objetivos reutilizables en este espacio de trabajo.
goals-template-crud-title = Biblioteca de plantillas
goals-template-new = Nueva plantilla
goals-template-edit = Editar plantilla
goals-template-delete = Eliminar plantilla
goals-template-delete-confirm = ¿Eliminar esta plantilla? Los objetivos ya creados a partir de ella permanecen.
goals-template-apply = Aplicar
goals-template-apply-period = Aplicar al período
goals-template-copy-confirm = Esta plantilla ya se aplicó a este período. ¿Crear una copia independiente?
goals-template-name = Nombre
goals-template-description = Descripción
goals-template-category = Categoría
goals-template-period-kind = Período
goals-template-tags = Etiquetas
goals-template-tags-help = Separadas por comas
goals-template-objective-title = Título del objetivo
goals-template-objective-description = Descripción del objetivo
goals-template-key-results = Resultados clave
goals-template-key-result-help = título | métrica | meta | peso | puntuación
goals-template-system = Sistema
goals-template-select = Comenzar desde una plantilla
goals-template-none = Objetivo en blanco
goals-template-usage = Recuento de uso
goals-template-empty = Aún no hay plantillas.
goals-template-save = Guardar plantilla
goals-template-cancel = Cancelar
goals-template-saved = Plantilla guardada.
goals-template-deleted = Plantilla eliminada.
goals-template-applied = Plantilla aplicada.
goals-template-invalid = La plantilla no es válida.
goals-template-permission = Solo el creador o un administrador puede cambiar esta plantilla.
goals-template-duplicate = Ya aplicada a este período.
goals-template-load-failed = No se pudieron cargar las plantillas.
goals-template-kind-month = Mensual
goals-template-kind-quarter = Trimestral
goals-template-kind-half = Semestral
goals-template-kind-annual = Anual

# #3254 — Goals keyboard shortcuts and accessibility.
# Keys used by botui/ui/suite/goals (shortcut overlay, search, export, live
# region announcements and the icon-button accessible names). One key per line.

goals-shortcuts-title = Atajos de teclado
goals-shortcuts-hint = Los atajos funcionan mientras la ventana Objetivos está activa y el cursor no está en un campo.
goals-shortcuts-actions = Acciones
goals-shortcuts-navigation = Navegación
goals-shortcuts-dialogs = Diálogos
goals-shortcut-new-objective = Nuevo objetivo
goals-shortcut-new-key-result = Nuevo resultado clave
goals-shortcut-edit-objective = Editar el objetivo seleccionado
goals-shortcut-check-in = Registrar avance en el primer resultado clave
goals-shortcut-save = Guardar el diálogo abierto
goals-shortcut-filter = Enfocar el filtro de periodo
goals-shortcut-next-view = Vista siguiente
goals-shortcut-previous-view = Vista anterior
goals-shortcut-list-nav = Moverse entre objetivos
goals-shortcut-activate = Abrir el objetivo enfocado
goals-shortcut-close = Cerrar el diálogo o panel
goals-search-label = Buscar objetivos
goals-search-placeholder = Buscar objetivos…
goals-search-empty = Ningún objetivo coincide con esa búsqueda.
goals-search-results = Lista de objetivos actualizada.
goals-export = Exportar objetivos a CSV
goals-export-started = Exportación iniciada.
goals-select-objective = Seleccione primero un objetivo.
goals-no-key-results = Este objetivo aún no tiene resultados clave.
goals-no-description = Sin descripción
goals-open-objective = Abrir objetivo
goals-edit-objective = Editar objetivo
goals-delete-objective = Eliminar objetivo
goals-check-in-label = Registrar avance
goals-new-objective = Nuevo objetivo
goals-view-dashboard = Panel
goals-view-tree = Vista de árbol
goals-view-list = Lista
goals-view-runs = Ejecuciones
goals-refresh = Actualizar
goals-runs-title = Ejecuciones de objetivos
goals-runs-hint = Ejecuciones de puntos de control realizadas por el ejecutor de objetivos. La pausa congela el recuento de puntos de control; reanudar continúa desde el mismo valor.
goals-loading-runs = Cargando ejecuciones de objetivos...
goals-no-objectives = Aún no hay objetivos
goals-no-objectives-hint = Cree su primer objetivo para empezar a seguirlos
goals-create-objective = Crear objetivo
goals-status-label = Estado
goals-progress-label = Progreso
goals-description-label = Descripción
goals-owner-label = Responsable
goals-timeline-label = Periodo
goals-key-results-label = Resultados clave
goals-add-key-result = Añadir resultado clave
goals-unassigned = Sin asignar
goals-date-not-set = No definido
goals-average-progress = Progreso medio
goals-at-risk = En riesgo
goals-period-label = Periodo
goals-loading-alignment = Cargando árbol de alineación...
goals-objectives-list-label = Objetivos
goals-objectives-table-label = Tabla de objetivos
goals-views-label = Vistas
goals-details-label = Detalles del objetivo
goals-col-objective = Objetivo
goals-col-owner = Responsable
goals-col-progress = Progreso
goals-col-status = Estado
goals-col-key-results = Resultados clave
goals-col-actions = Acciones
goals-runs-pause = Pausar
goals-runs-resume = Reanudar
goals-runs-stop = Detener
goals-runs-empty = Aún no hay ejecuciones de objetivos. Las ejecuciones las crean el agente y la API.
goals-runs-load-failed = No se pudieron cargar las ejecuciones de objetivos.
goals-runs-objective = Objetivo
goals-runs-action-failed = No se pudo actualizar la ejecución del objetivo.
goals-runs-paused = Ejecución del objetivo pausada.
goals-runs-resumed = Ejecución del objetivo reanudada.
goals-runs-stopped = Ejecución del objetivo detenida.
goals-runs-updated = Ejecución del objetivo actualizada.
goals-objective-created = Objetivo creado.
goals-objective-create-failed = No se pudo crear el objetivo.
goals-objective-updated = Objetivo actualizado.
goals-objective-update-failed = No se pudo actualizar el objetivo.
goals-objective-deleted = Objetivo eliminado.
goals-objective-delete-failed = No se pudo eliminar el objetivo.
goals-key-result-added = Resultado clave añadido.
goals-key-result-add-failed = No se pudo añadir el resultado clave.

# #3250 — Registro de periodos y cambio de ciclo de los objetivos.
goals-period-title = Periodos
goals-period-custom = Periodo personalizado
goals-period-rolling = Ventana móvil
goals-period-key = Clave
goals-period-field-label = Nombre
goals-period-start = Fecha inicial
goals-period-end = Fecha final
goals-period-timezone = Zona horaria
goals-period-current = Periodo actual
goals-period-next = Siguiente ventana
goals-period-create = Crear periodo
goals-period-edit = Editar periodo
goals-period-save = Guardar periodo
goals-period-roll = Cambiar ciclo
goals-period-roll-preview = Previsualizar cambio
goals-period-roll-confirm = Confirmar cambio
goals-period-roll-to = Periodo destino
goals-period-roll-carry = Llevar objetivo
goals-period-roll-carried = Llevado
goals-period-roll-already-carried = Ya llevado
goals-period-roll-skipped-not-opted-in = No seleccionado
goals-period-roll-skipped-archived = Archivado
goals-period-roll-skipped-not-in-period = Fuera de este periodo
goals-period-error-overlap = Este rango se superpone con { $period }
goals-period-error-range = La fecha final debe ser posterior a la inicial
goals-period-error-key = La clave no es válida o ya está en uso
goals-period-error-immutable = La clave del periodo no se puede cambiar
goals-period-error-timezone = Zona horaria desconocida
goals-period-error-rule = Regla móvil desconocida

# #3252 — AI suggestions: dry-run LLM drafts and the typed refusals the API
# returns as machine codes. The Goals UI maps `code` to these keys.
goals-ai-title = Sugerencias de IA
goals-ai-dry-run = Solo borrador. No se crea nada hasta que aceptes una sugerencia.
goals-ai-source = Sugerido por { $model }
goals-ai-duplicates-filtered = { $count } sugerencias coincidían con objetivos ya seguidos y se ocultaron.
goals-ai-error-not-configured = Las sugerencias de IA no están configuradas en este espacio de trabajo.
goals-ai-error-timeout = El proveedor de IA tardó demasiado en responder. Inténtalo de nuevo.
goals-ai-error-invalid-output = La respuesta de la IA no se pudo usar. Inténtalo de nuevo.
goals-ai-error-rate-limited = Demasiadas solicitudes de IA. Espera un momento e inténtalo de nuevo.
goals-ai-error-provider = El proveedor de IA no está disponible ahora.

# #3227 — Goals autopilot markers (key results and goal runs).
# Keys used by botui/ui/suite/goals (badge, legend, run filter). The state
# names mirror the goal-run API; { $... } placeholders are filled by
# gbT(key, fallback, params).

goals-autopilot-label = Piloto automático
goals-autopilot-legend-title = Estados del piloto automático
goals-autopilot-legend-hint = El estado proviene de la API de ejecuciones: estado, motivo, fallos y última salida.
goals-autopilot-binding-note = Un resultado clave sin ejecución sigue siendo manual.
goals-autopilot-state-manual = Manual
goals-autopilot-state-running = En ejecución
goals-autopilot-state-paused = En pausa
goals-autopilot-state-failed = Fallido
goals-autopilot-state-done = Completado
goals-autopilot-manual-hint = Solo check-ins humanos.
goals-autopilot-running-hint = AutoTask vinculado y en ejecución.
goals-autopilot-paused-hint = En pausa por el responsable, por el límite de fallos o por un interruptor.
goals-autopilot-failed-hint = La última ejecución falló o el programa está desactualizado.
goals-autopilot-done-hint = Objetivo alcanzado.
goals-autopilot-a11y = Piloto automático: { $state }
goals-autopilot-open-runs = Abrir en la pestaña Ejecuciones
goals-autopilot-api-status = Estado de la API: { $status }
goals-autopilot-last-run = Última ejecución: { $when }
goals-autopilot-failure-count = Fallos: { $count }
goals-autopilot-failure-ratio = Fallos: { $count } de { $max }
goals-autopilot-program-none = Fuente de métrica
goals-autopilot-reason-owner = En pausa por el responsable
goals-autopilot-reason-failure = En pausa tras fallos repetidos
goals-autopilot-reason-archived = En pausa porque el objetivo está archivado
goals-autopilot-reason-budget = En pausa en el límite de checkpoints
goals-autopilot-reason-stopped = Ejecución detenida
goals-autopilot-reason-generic = Motivo: { $reason }
goals-autopilot-unknown = Estado de ejecución desconocido: { $status }
goals-autopilot-objective-summary = Piloto automático: { $states }
goals-autopilot-filter-label = Filtrado por el resultado clave: { $title }
goals-autopilot-filter-empty = Ninguna ejecución alimenta este resultado clave todavía.
goals-autopilot-filter-clear = Quitar filtro
goals-autopilot-filter-applied = Ejecuciones filtradas por este resultado clave.
goals-autopilot-last-output = Última salida: { $text }

# #3251 — goals organization hierarchy (company/department/team/individual).
# Keys used by botui/ui/suite/goals: the level field of the objective forms,
# the header level filter and the four by-level sections.
goals-level-label = Nivel
goals-level-all = Todos los niveles
goals-level-company = Empresa
goals-level-department = Departamento
goals-level-team = Equipo
goals-level-individual = Individual
goals-level-unknown = Nivel desconocido
goals-level-help-company = Alineado con toda la organización. No puede tener departamento ni equipo.
goals-level-help-department = Pertenece a un departamento. No debe tener equipo.
goals-level-help-team = Pertenece a un departamento y a un equipo.
goals-level-help-individual = Objetivo personal. Las unidades son contexto opcional.
goals-level-empty-company = Aún no hay objetivos de empresa.
goals-level-empty-department = Aún no hay objetivos de departamento.
goals-level-empty-team = Aún no hay objetivos de equipo.
goals-level-empty-individual = Aún no hay objetivos individuales.
goals-level-empty-hint = Borra el filtro de nivel o crea un objetivo en este nivel.
goals-level-filter-applied = Objetivos filtrados por { $level }.
goals-level-filter-cleared = Mostrando objetivos de todos los niveles.
goals-level-field-department = Departamento
goals-level-field-team = Equipo
goals-level-unit-hint = Pega el id del directorio de la organización. Un objetivo de empresa no tiene unidad.
goals-level-units-label = Unidades
goals-level-error-unit-required = Este nivel necesita su unidad: un departamento y, para equipos, también el equipo.
goals-level-error-unit-not-allowed = Este nivel no puede tener departamento ni equipo.
goals-level-error-unknown = Ese nivel de jerarquía no es uno de los cuatro niveles.
goals-level-error-cross-level = El objetivo padre acepta otro nivel.
goals-level-error-cross-department = El objetivo padre pertenece a otro departamento.
goals-level-error-cross-team = El objetivo padre pertenece a otro equipo.
goals-level-error-cross-owner = El objetivo padre pertenece a otro responsable.
goals-level-error-generic = El cambio de jerarquía fue rechazado.
goals-hierarchy-region = Jerarquía
goals-hierarchy-loading = Cargando jerarquía…
goals-hierarchy-loaded = Jerarquía cargada: { $count } objetivos.
goals-hierarchy-unavailable = Jerarquía no disponible.
goals-hierarchy-unavailable-hint = No se pudo cargar la jerarquía. Comprueba el servicio e inténtalo de nuevo.
goals-hierarchy-retry = Reintentar
goals-hierarchy-no-objectives = Esta jerarquía aún no tiene objetivos.
goals-hierarchy-node-label = { $title }, { $status }, { $level }, puntuación { $score }%
goals-alignment-list = Lista de alineación
goals-alignment-list-hint = Todos los objetivos del bosque, en orden de árbol.
goals-objectives-load-failed = No se pudieron cargar los objetivos.
goals-period-all = Todos los periodos
goals-objective-title-required = Un objetivo necesita un título.
goals-objective-form-edit = Editar objetivo
goals-objective-title-field = Título
goals-objective-description-field = Descripción
goals-objective-save = Guardar objetivo
goals-objective-cancel = Cancelar

# #3213 — chat delivery of a Goals alert. Placeholders: title, status, link.
goals-alert-chat = ⚠ Alerta de objetivo: { $title } está { $status }. Abrir en Objetivos: { $link }

# #3213 — in-app Goals alerts (badge, list, open, close).
goals-alerts-title = Alertas
goals-alerts-count = Alertas ({ $count })
goals-alerts-empty = No hay alertas abiertos.
goals-alerts-open = Abrir objetivo
goals-alerts-close = Cerrar alertas
# #3228 — Runs-tab AutoTask authoring wizard.
goals-autotask-title = Crear un AutoTask
goals-autotask-hint = Elige un resultado clave y describe la tarea en lenguaje natural. Revisa el programa BASIC generado antes de aprobarlo; no se guardará nada hasta entonces.
goals-autotask-objective = Objetivo
goals-autotask-key-result = Resultado clave
goals-autotask-description = Describe lo que debe hacer la tarea
goals-autotask-program = Programa BASIC
goals-autotask-program-hint = El código BASIC generado aparecerá en la tarjeta de consentimiento para revisarlo.
goals-autotask-draft = Generar borrador
goals-autotask-no-objectives = Crea un objetivo y un resultado clave antes de crear un AutoTask.
goals-autotask-pick-objective = Elige un objetivo
goals-autotask-pick-key-result = Elige un resultado clave
goals-autotask-error = No se pudo crear el borrador. Comprueba tus permisos e inténtalo de nuevo.
goals-autotask-working = Creando un borrador para revisar…

# #3328 — Business Plan view inside Goals.
goals-business-plan = Business Plan
goals-business-plan-hint = The current company plan, versioned by language.
goals-language = Language
goals-business-plan-empty = No business plan yet.
goals-business-plan-title = Title
goals-business-plan-text = Plan text
goals-business-plan-history = Versions
goals-business-plan-load-failed = Could not load the business plan.
goals-business-plan-title-required = A title is required.
goals-business-plan-saved = Business plan saved.
goals-business-plan-save-failed = Could not save the business plan.

# #3362 — audit fixes
goals-stats-error = No se pudieron cargar las métricas de los objetivos.
