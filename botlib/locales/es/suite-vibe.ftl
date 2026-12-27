# Vibe app and its sub-views (browser, canvas, git, graph, members, metrics) — #2093

vibe-browser-close-session = ✕ Cerrar sesión
vibe-browser-create-failed = error al crear
vibe-browser-create-failed-reason = error al crear: { $reason }
vibe-browser-creating = Creando...
vibe-browser-creating-session = Creando sesión headless...
vibe-browser-custom-preview = vista previa de la app personalizada resuelta: { $url }
vibe-browser-empty-hint = Crea una sesión para empezar a navegar. El agente puede navegar, hacer clic y extraer contenido.
vibe-browser-error = error: { $reason }
vibe-browser-go = Ir
vibe-browser-live = en vivo
vibe-browser-navigate-error = error de navegación: { $reason }
vibe-browser-navigate-failed = fallo en la navegación
vibe-browser-navigate-first = navega primero
vibe-browser-navigating = navegando...
vibe-browser-new-session = ▶ Nueva sesión
vibe-browser-no-preview = No hay ninguna vista previa disponible
vibe-browser-no-screenshot = Aún no hay captura — { $reason }
vibe-browser-no-session = sin sesión
vibe-browser-open-app = Abrir app ↗
vibe-browser-pending = pendiente
vibe-browser-preview-resolved = vista previa de la app resuelta: { $url }
vibe-browser-project-lookup-failed = No se pudo consultar el proyecto
vibe-browser-publish-first = Publica el proyecto para crear la URL de la app
vibe-browser-restart-session = Reiniciar sesión
vibe-browser-run-first = Ejecuta el proyecto primero — la app Node se sirve desde su VM al iniciarse
vibe-browser-screenshot = 📸 Captura de pantalla
vibe-browser-screenshot-alt = captura de pantalla del navegador
vibe-browser-select-project = Selecciona un proyecto primero
vibe-browser-session-active = sesión activa
vibe-browser-session-created = sesión creada
vibe-browser-session-error = Error de sesión: { $reason }
vibe-browser-session-title = SESIÓN
vibe-canvas-clear = Limpiar
vibe-canvas-clear-hint = Limpiar elementos del diseño
vibe-canvas-design-surface = Lienzo de diseño visual
vibe-canvas-generate = ✦ Generar (LLM)
vibe-canvas-generate-hint = Generar la arquitectura con el LLM del bot (tokenrouter) y guardarla en project.draw
vibe-canvas-generated-layer = Diseño generado del proyecto
vibe-canvas-ready = Listo
vibe-canvas-tool-connector = Conector
vibe-canvas-tool-connector-hint = Dibujar un conector
vibe-canvas-tool-rectangle = Rectángulo
vibe-canvas-tool-rectangle-hint = Dibujar un rectángulo
vibe-canvas-tool-select = Seleccionar
vibe-canvas-tool-select-hint = Seleccionar y mover elementos
vibe-canvas-tool-text = Texto
vibe-canvas-tool-text-hint = Añadir texto
vibe-canvas-tools = Herramientas del lienzo
vibe-canvas-zoom-reset = Ajustar 100%
vibe-canvas-zoom-reset-hint = Restablecer zoom
vibe-db-loading = Cargando esquema de la base de datos…
vibe-deploy-loading = Cargando despliegue…
vibe-git-branch-error = Error de rama: { $reason }
vibe-git-branch-switch-failed = No se pudo cambiar de rama: { $reason }
vibe-git-commit-error = Error de commit: { $reason }
vibe-git-commit-failed = Falló el commit: { $reason }
vibe-git-committing = Confirmando…
vibe-git-diff-binary = Archivo binario — no hay diferencias de texto para mostrar.
vibe-git-diff-empty = Este archivo está vacío — nada que revisar.
vibe-git-diff-git-error = Error de Git: { $reason }
vibe-git-diff-oversized = El archivo es demasiado grande para previsualizarlo.
vibe-git-diff-request-error = No se pudo cargar el diff: { $reason }
vibe-git-diff-unavailable = Archivo no disponible — puede haber sido movido o eliminado.
vibe-git-diff-unchanged = Sin cambios textuales.
vibe-git-pull-error = Error de pull: { $reason }
vibe-git-pull-failed = Falló el pull: { $reason }
vibe-git-push-error = Error de push: { $reason }
vibe-git-push-failed = Falló el push: { $reason }
vibe-git-pushing = Enviando…
vibe-git-no-project = Selecciona un proyecto antes de usar el Control de versiones.
vibe-git-repository-unavailable = Repositorio no disponible: { $reason }
vibe-git-status-error = Error de estado: { $reason }
vibe-git-tree-load-failed = No se pudo cargar el árbol de archivos: { $reason }
vibe-git-branch-unavailable = Rama no disponible
vibe-git-unavailable = No disponible
vibe-graph-directives = Directivas de AGENTS.md
vibe-graph-loading = Cargando grafo…
vibe-graph-loading-asks = Cargando preguntas…
vibe-graph-loading-directives = Cargando directivas…
vibe-graph-loading-plan = Cargando plan…
vibe-graph-title = GRAFO DE CONOCIMIENTO
vibe-graph-todo-plan = Plan de TODO
vibe-graph-user-asks = Preguntas del usuario
vibe-members-add = Añadir
vibe-members-add-failed = No se pudo añadir el miembro
vibe-members-choose-owner = Elige un nuevo propietario primero.
vibe-members-choose-target = Elige un usuario o escribe el nombre de un grupo primero.
vibe-members-load-failed = No se pudieron cargar los miembros
vibe-members-loading = Cargando miembros…
vibe-members-loading-usage = Cargando uso…
vibe-members-search-placeholder = Buscar usuario por nombre o correo…
vibe-members-title = Miembros del proyecto
vibe-members-transfer = Transferir propiedad
vibe-members-transfer-confirm = ¿Transferir la propiedad de este proyecto a { $name }?
vibe-members-transfer-failed = Falló la transferencia
vibe-members-transfer-placeholder = Buscar nuevo propietario por nombre o correo…
vibe-members-usage = Uso (plan { $plan }): { $parts }
vibe-members-usage-empty = Uso: 0 minutos (plan { $plan })
vibe-metrics-loading = Cargando métricas…
vibe-metrics-refresh = Actualizar
vibe-metrics-title = 📊 MÉTRICAS DE VIBE
vibe-project-delete-confirm = ¿Eliminar el proyecto '{ $name }'? Esto elimina sus VM y archivos del espacio de trabajo y no se puede deshacer.
vibe-project-delete-default-confirm = Eliminar el proyecto del bot predeterminado: { $message }
vibe-project-delete-failed = No se pudo eliminar el proyecto: { $reason }
vibe-project-deleting = Eliminando proyecto…
vibe-project-delete-vm-pending = El proyecto '{ $name }' no se eliminó porque no se pudo confirmar la eliminación de la VM en el paso { $phase }. Vuelva a intentarlo cuando el proveedor de VM esté disponible.
vibe-project-delete-phase-check = comprobación del proveedor
vibe-project-delete-phase-stop = detención de la VM
vibe-project-delete-phase-delete = eliminación de la VM
vibe-project-delete-phase-confirm = confirmación de eliminación
vibe-project-delete-phase-record = registro de limpieza
vibe-project-delete-phase-ownership = comprobación de propiedad
vibe-unknown-error = desconocido

# semantic i18n key (#2542)
vibe-role-viewer = visualizador

# semantic i18n key (#2542)
vibe-role-developer = desarrollador

# semantic i18n key (#2542)
vibe-role-admin = admin

# semantic i18n key (#2542)
vibe-member-kind-user = usuario

# semantic i18n key (#2542)
vibe-member-kind-group = grupo

# semantic i18n key (#2542)
vibe-loading = Cargando Vibe…

# semantic i18n key (#2542)
vibe-service-unavailable = Servicio Vibe no disponible

# semantic i18n key (#2542)
vibe-agent-executing = AGENTE EJECUTANDO…

# semantic i18n key (#2542)
vibe-dialog-close = Cerrar ✕

# semantic i18n key (#2542)
vibe-role-user = usuario

# semantic i18n key (#2542)
vibe-role-group = grupo

# semantic i18n key (#2542)
vibe-transfer-ownership = Transferir propiedad

# semantic i18n key (#2542)
vibe-run-telemetry = telemetría de ejecución

# -----------------------------------------------------------------------------
# Database dialog: environment selector labels
# -----------------------------------------------------------------------------
vibe-db-env-production = producción
vibe-db-env-dev = desarrollo (gemelo _dev)
vibe-db-export-all = Exportar CSV
vibe-db-export-page = Exportar página actual
vibe-db-query-heading = Resultado de la consulta
vibe-db-query-empty = La consulta no devolvió filas.
vibe-db-query-error = Error de consulta: { $detail }
vibe-db-query-failed = falló
vibe-db-affected-rows = { $count } filas afectadas
vibe-db-saved-cell = guardado { $col } = { $value }
vibe-db-export-failed = Error al exportar: { $detail }
vibe-np-runtime-summary = Entorno de ejecución seleccionado: { $runtime }
vibe-np-runtime-summary-plain = Entorno de ejecución seleccionado: { $runtime }
vibe-np-runtime-changed = { $from } no está disponible para { $kind }; entorno cambiado a { $to }. Volver a { $previous } restaura { $from }.
vibe-np-runtime-required = Elige un entorno de ejecución compatible con este proyecto.
vibe-np-dir-label = Directorio del crate/paquete (opcional)
vibe-np-dir-placeholder = p. ej., apps/rust-starter
vibe-np-start-label = Comando de inicio (opcional)
vibe-np-start-placeholder = p. ej., cargo run --release

# #3363 — suite audit: explicit empty/denied/unavailable states and mobile recovery.
vibe-mobile-actions = Acciones del proyecto
vibe-mobile-tools-loading = Esperando la barra de herramientas…
vibe-transfer-search-placeholder = Buscar personas…

# #3457 — project discovery: failed vs empty.
vibe-projects-loading = Cargando proyectos…
vibe-projects-unavailable = Proyectos no disponibles
vibe-projects-load-failed = No se pudieron cargar tus proyectos. No se cambió nada.
vibe-projects-signin-hint = Inicia sesión para ver tus proyectos. Tu selección se mantuvo.
vibe-projects-signin = Iniciar sesión
vibe-projects-empty = Aún no hay proyectos: crea tu primer proyecto.
vibe-projects-create-first = Crear proyecto
vibe-projects-none = Sin proyectos
vibe-projects-info = Información del proyecto
vibe-projects-delete = Eliminar proyecto
vibe-projects-unnamed = Proyecto sin nombre
vibe-project-transition = Espera a que termine de cargar el proyecto seleccionado.
vibe-graph-outline-title = Esquema
vibe-graph-outline-toggle = Mostrar u ocultar el esquema

# Missing keys restored from the UI fallbacks (#i18n gate)
vibe-project-type-required = Please select a project type
vibe-project-name-required = Please enter a project name

# Hardcoded UI strings moved to the catalogue (#i18n gate)
vibe-run-empty = Run events appear here — use the Chat button to talk to the agent.
vibe-run-state-idle = IDLE
vibe-run-no-tests = No se ejecutaron pruebas
vibe-run-stage-pending = pendiente
vibe-run-stage-running = en ejecución
vibe-run-stage-completed = completado
vibe-run-stage-failed = fallido
vibe-run-stage-timed-out = tiempo agotado
vibe-run-stage-skipped = omitido
vibe-new-app-runtime = Aplicación Node, Python o Rust en una máquina virtual de desarrollo
vibe-deploy-projects-unavailable = projects unavailable
vibe-deploy-signin = sign in to list projects

# #4462 — development Run progress, failure phase and retry path.
vibe-run-select-project = SELECCIONA PRIMERO UN PROYECTO
vibe-run-starting = Iniciando { $project }…
vibe-run-provisioning = Iniciando { $project } — aprovisionando la VM de desarrollo…
vibe-run-opening-bot = Abriendo la ventana del bot (PRUEBA)…
vibe-run-bot-running = { $project } se está ejecutando — abriendo la conversación de PRUEBA…
vibe-run-bot-hint = BOT { $project } (PRUEBA) EN EJECUCIÓN
vibe-run-opening-browser = Abriendo la aplicación en el navegador…
vibe-run-running-status = Ejecutando { $project } en la VM de desarrollo
vibe-run-running-hint = EJECUTANDO { $project } EN LA VM DE DESARROLLO
vibe-run-running-dev-vm = EN EJECUCIÓN EN LA VM DE DESARROLLO — ABRIENDO NAVEGADOR
vibe-run-bot-unavailable = Conversación de PRUEBA abierta (VM de desarrollo no disponible)
vibe-run-bot-no-vm-hint = SIN VM DE DESARROLLO — CONVERSACIÓN DE PRUEBA ABIERTA
vibe-run-failed-status = { $project } falló durante { $phase } — { $reason }. Pulsa Run para reintentar.
vibe-run-failed-generic = Falló la ejecución de desarrollo
vibe-run-phase-provision = aprovisionamiento de VM
vibe-run-phase-start = inicio de VM
vibe-run-phase-file-transfer = transferencia de archivos
vibe-run-phase-app-process = proceso de la aplicación
vibe-run-phase-readiness = comprobación de disponibilidad
vibe-run-phase-preview = proxy de vista previa
vibe-run-phase-workspace = archivos del espacio de trabajo
vibe-run-phase-unknown = ejecución de desarrollo

# #4346 — Run Logger project-scoped history state.
vibe-run-history-select-project = Selecciona un proyecto para ver su historial de ejecuciones.

# #4342 — Run Logger tool-call accounting and waiting state.
vibe-run-tool-calls = llamadas a herramientas
vibe-run-tool-calls-unknown = llamadas a herramientas —
vibe-run-tool-calls-stale = llamadas a herramientas desactualizadas
vibe-run-failed-calls = fallidas
vibe-run-skipped-calls = omitidas
vibe-run-retried-calls = reintentadas
vibe-run-waiting-model = Esperando la respuesta del modelo
vibe-run-waiting-approval = Esperando aprobación
vibe-run-queued = En cola — esperando para iniciar
vibe-run-count-stale = Estado desactualizado — reintentando
vibe-run-calls = llamadas
vibe-run-calls-unknown = llamadas —
vibe-run-todo-empty = Aún no hay tareas — inicia una ejecución para ver sus etapas.
vibe-run-history-loading = Cargando ejecuciones…
vibe-run-history-unavailable = No se pudo cargar el historial de ejecuciones.
vibe-run-history-empty = Aún no hay ejecuciones para este proyecto.

# #4514 — Project Properties run totals cover all runs, while the list is bounded.
vibe-project-run-count = Número de ejecuciones
vibe-project-history-limited = Mostrando las últimas { $shown } de { $total } ejecuciones. Los totales incluyen todas las ejecuciones.

# #4471 — agent run stop control and cancellation states.
vibe-run-stopping = Deteniendo…
vibe-run-stop-agent = Detener agente
vibe-run-stop-failed = No se pudo detener la ejecución
vibe-run-stop-timeout = El tiempo de espera de la solicitud de detención expiró — la ejecución sigue activa
vibe-run-stop-confirm-timeout = Se solicitó la cancelación, pero la ejecución sigue activa
vibe-run-pause-unavailable = La pausa no es compatible — usa Detener agente
vibe-run-no-run-stop = No hay ninguna ejecución que detener
vibe-run-already-finished = La ejecución ya finalizó
vibe-run-preview-closed = Vista previa cerrada
vibe-run-status-running = EN EJECUCIÓN
vibe-run-status-start-failed = ERROR AL INICIAR
vibe-run-status-deploying = DESPLEGANDO
vibe-run-deploy-failed = ERROR DE DESPLIEGUE
vibe-run-run-in-progress = Ya hay una ejecución activa — detenla antes de desplegar.

# #4464 — automatic development workspace cleanup never targets non-development VMs.
vibe-dev-workspace-stop-failed = No se pudo detener el espacio de trabajo de desarrollo "{ $workspace }" (último estado conocido: { $state }). { $reason }
vibe-dev-vm-lookup-invalid = Respuesta no válida al listar las VM
vibe-dev-vm-lookup-failed = No se pudieron listar las VM
vibe-dev-vm-stop-invalid = Respuesta no válida al detener la VM
vibe-dev-vm-stop-failed = No se pudo detener la VM
vibe-dev-vm-stop-mismatch = La respuesta de detención de la VM corresponde a otra instancia
vibe-dev-vm-stop-unconfirmed = El proveedor de VM no confirmó que la instancia se detuviera

# #4518 — directorio de publicación para sitios importados con index.html en un subdirectorio.
vibe-publish-root-label = Directorio de publicación
vibe-np-website-committed-head = Run y Deploy publican la última revisión confirmada. Confirma tus cambios primero.
vibe-publish-root-placeholder = p. ej. site
vibe-publish-root-hint = Carpeta que contiene index.html (o app.py). Déjela vacía para publicar desde la raíz del repositorio.
vibe-publish-root-save = Guardar directorio de publicación
vibe-publish-root-saved = Directorio de publicación guardado.
vibe-publish-root-save-failed = No se pudo guardar el directorio de publicación
vibe-projects-checkout-failed = Falló el checkout
vibe-projects-checkout-error = Error de checkout
vibe-projects-retry-checkout = Reintentar checkout
vibe-np-checkout-failed-kept = El proyecto se conservó, pero falló el checkout del repositorio: { $reason }
vibe-np-shallow-label = Clonación superficial (profundidad 1 — más rápida para repositorios grandes)
vibe-deploy-app-security = 🔐 SEGURIDAD DE LA APP
vibe-run-last-check = Última comprobación
vibe-run-failed-chat = La ejecución falló: { $reason }
