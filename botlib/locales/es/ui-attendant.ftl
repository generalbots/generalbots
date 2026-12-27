# =============================================================================
# General Bots — es — Attendant (support queue)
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
attendant-xrm-disabled = Funciones de XRM no habilitadas
attendant-xrm-disabled-desc = La Attendant Console requiere que las funciones de XRM estén habilitadas para este bot. Esto permite a los agentes humanos recibir y responder a conversaciones transferidas desde el bot.
attendant-xrm-enable-instruction = Para habilitar las funciones de XRM, agregue esta línea a la lista de su bot
attendant-xrm-config-file = configuración.csv
attendant-xrm-create-attendant = Luego crea un
attendant-xrm-attendant-file = asistente.csv
attendant-xrm-configure-team = archivo para configurar tu equipo

# -----------------------------------------------------------------------------
# Queue Sidebar
# -----------------------------------------------------------------------------
attendant-title = Consola de operadora
attendant-status-online = En línea
attendant-status-busy = Ocupado
attendant-status-away = lejos
attendant-status-offline = Sin conexión
attendant-status-ready = En línea: listo para conversaciones
attendant-status-busy-msg = Ocupado: manejo de conversaciones
attendant-status-away-msg = Fuera - Volveremos pronto
attendant-status-offline-msg = Sin conexión: no disponible

# -----------------------------------------------------------------------------
# Queue Stats
# -----------------------------------------------------------------------------
attendant-waiting = esperando
attendant-active = Activo
attendant-resolved = Resuelto
attendant-mine = mio

# -----------------------------------------------------------------------------
# Queue Filters
# -----------------------------------------------------------------------------
attendant-filter-all = Todos
attendant-filter-waiting = esperando
attendant-filter-mine = mio
attendant-filter-priority = Prioridad

# -----------------------------------------------------------------------------
# Conversation List
# -----------------------------------------------------------------------------
attendant-no-conversations = No hay conversaciones en cola
attendant-new-conversations-appear = Nuevas conversaciones aparecerán aquí.
attendant-unread = No leído
attendant-typing = escribiendo...
attendant-select-conversation = Seleccione una conversación
attendant-select-conversation-desc = Elija una conversación de la cola para comenzar a responder

# -----------------------------------------------------------------------------
# Channel Tags
# -----------------------------------------------------------------------------
attendant-channel-whatsapp = WhatsApp
attendant-channel-teams = equipos
attendant-channel-instagram = Instagram
attendant-channel-web = Web
attendant-channel-telegram = telegrama
attendant-channel-email = Correo electrónico

# -----------------------------------------------------------------------------
# Priority Tags
# -----------------------------------------------------------------------------
attendant-priority-urgent = Urgente
attendant-priority-high = Alto
attendant-priority-normal = normales

# -----------------------------------------------------------------------------
# Chat Area
# -----------------------------------------------------------------------------
attendant-message-placeholder = Escribe tu mensaje...
attendant-send = enviar
attendant-attach-file = Adjuntar archivo
attendant-insert-emoji = Insertar emojis
attendant-quick-responses = Respuestas Rápidas
attendant-transfer = Transferir
attendant-resolve = resolver
attendant-more-actions = Más acciones

# -----------------------------------------------------------------------------
# Quick Responses
# -----------------------------------------------------------------------------
attendant-quick-greeting = ¡Hola! ¿Cómo puedo ayudarte hoy?
attendant-quick-thanks = Gracias por tu paciencia.
attendant-quick-checking = Déjame comprobarlo por ti.
attendant-quick-moment = Un momento por favor.

# -----------------------------------------------------------------------------
# Transfer Modal
# -----------------------------------------------------------------------------
attendant-transfer-title = Transferir conversación
attendant-transfer-to = Transferir a
attendant-transfer-reason = Razón (opcional)
attendant-transfer-reason-placeholder = ¿Por qué estás transfiriendo esta conversación?
attendant-transfer-cancel = Cancelar
attendant-transfer-confirm = Transferir

# -----------------------------------------------------------------------------
# AI Insights Sidebar
# -----------------------------------------------------------------------------
attendant-ai-insights = Perspectivas de IA
attendant-ai-summary = Resumen de la conversación
attendant-ai-tips = Consejos
attendant-ai-sentiment = Sentimiento del cliente
attendant-sentiment-positive = Positivo
attendant-sentiment-neutral = Neutro
attendant-sentiment-negative = Negativo
attendant-smart-replies = Respuestas inteligentes
attendant-confidence = confianza
attendant-source = Fuente

# -----------------------------------------------------------------------------
# Customer Details
# -----------------------------------------------------------------------------
attendant-customer-details = Detalles del cliente
attendant-customer-name = Nombre
attendant-customer-email = Correo electrónico
attendant-customer-phone = Teléfono
attendant-customer-location = Ubicación
attendant-customer-tags = Etiquetas

# -----------------------------------------------------------------------------
# Conversation History
# -----------------------------------------------------------------------------
attendant-history = Historia
attendant-history-resolved = Resuelto
attendant-history-transferred = Transferido
attendant-history-abandoned = abandonado
attendant-view-history = Ver historial completo

# -----------------------------------------------------------------------------
# Toast Messages
# -----------------------------------------------------------------------------
attendant-toast-transferred = Conversación transferida exitosamente
attendant-toast-resolved = Conversación marcada como resuelta
attendant-toast-assigned = Conversación asignada a ti
attendant-toast-error = Se produjo un error
attendant-toast-connection-lost = Conexión perdida. Reconectando...
attendant-toast-connection-restored = Conexión restaurada

# semantic i18n key (#2542)
handoff-title = Transferencia del chatbot y análisis

# semantic i18n key (#2542)
handoff-tab-queue = Cola de transferencia

# semantic i18n key (#2542)
handoff-tab-agents = Agentes

# semantic i18n key (#2542)
handoff-tab-channels = Canales

# semantic i18n key (#2542)
handoff-tab-csat = CSAT

# semantic i18n key (#2542)
handoff-tab-transcripts = Transcripciones

# semantic i18n key (#2542)
handoff-tab-sla = Monitor de SLA

# semantic i18n key (#2542)
handoff-transfer-title = Transferir conversación

# semantic i18n key (#2542)
handoff-transfer-reason-skill = Incompatibilidad de habilidades

# semantic i18n key (#2542)
handoff-transfer-reason-workload = Equilibrio de carga

# semantic i18n key (#2542)
handoff-transfer-reason-escalation = Escalamiento del cliente

# semantic i18n key (#2542)
handoff-transfer-reason-vip = Atención VIP

# semantic i18n key (#2542)
handoff-placeholder-search-conversations = Buscar conversaciones...
handoff-placeholder-search-transcripts = Buscar transcripciones por palabra clave o agente...
handoff-placeholder-transfer-note = Contexto opcional para el agente receptor

# semantic i18n key (#2542)
attendant-placeholder-transfer-reason = p. ej., Problema técnico, necesita especialista

# -----------------------------------------------------------------------------
# AI insights placeholder while the model answers
# -----------------------------------------------------------------------------
attendant-insights-analyzing = Analizando...

# #3363 — suite audit: explicit empty/denied/unavailable states and mobile recovery.
attendant-open-queue = Abrir la cola de conversaciones

# #3438 — Handoff console: queue → claim → resolve → transcript.
handoff-auth-required = Inicia sesión para abrir Handoff
handoff-queue-error = No se pudo cargar la cola: {error}
handoff-summary-pending = Transferencias pendientes
handoff-summary-total = Total en cola
handoff-summary-avg-wait = Espera media
handoff-summary-longest = Mayor espera
handoff-queue-empty-title = No hay handoffs abiertos
handoff-queue-empty-desc = Cuando un cliente pide a una persona en el chat (TRANSFER TO HUMAN) o un agente escala una conversación, aparece aquí.
handoff-claimed-by = Asignado a {agent}
handoff-unassigned = Sin asignar
handoff-unknown-customer = Cliente desconocido
handoff-no-topic = Sin asunto registrado
handoff-wait = Espera
handoff-priority = Prioridad
handoff-claim = Tomar
handoff-open = Abrir
handoff-resolve = Resolver
handoff-claimed = Conversación tomada
handoff-claim-failed = No se pudo tomar: {error}
handoff-no-conversation = Ninguna conversación seleccionada
handoff-select-agent = Seleccionar agente…
handoff-transferred = Conversación asignada
handoff-transferred-context = {conversation} transferida a {agent}.
handoff-transfer-failed = Transferencia fallida: {error}
handoff-conversation = Conversación
handoff-conversation-error = No se pudo cargar la conversación: {error}
handoff-no-session = Este handoff no tiene una sesión de chat vinculada.
handoff-thread-empty = Aún no hay mensajes guardados para esta conversación.
handoff-customer = Cliente
handoff-agent = Agente
handoff-reply-sent = Respuesta guardada en la conversación
handoff-reply-failed = Error al responder: {error}
handoff-rating-none = Sin valoración
handoff-resolved-transcript = Resuelto — transcripción {id} guardada
handoff-resolved = Conversación resuelta
handoff-resolve-failed = Error al resolver: {error}
handoff-agents-empty = Aún no hay agentes en este espacio de trabajo.
handoff-agents-error = Agentes no disponibles: {error}
handoff-join-agent = Unirme como agente
handoff-you = tú
handoff-agent-joined = Ahora eres agente
handoff-agent-join-failed = No se pudo crear el puesto de agente: {error}
handoff-agent-name = Nombre del agente:
handoff-agent-email = Correo del agente:
handoff-agent-skills = Habilidades (separadas por comas):
handoff-agent-create-failed = No se pudo crear el agente: {error}
handoff-sla-error = SLA no disponible: {error}
handoff-sla-no-data = Aún no hay conversaciones resueltas
handoff-sla-first-response = Primera respuesta < 30s
handoff-sla-resolution = Resolución < 4h
handoff-sla-csat = CSAT > 4,0
handoff-sla-target = Objetivo {target}%
handoff-sla-first-response-short = Primera respuesta
handoff-sla-breached = Incumplido
handoff-sla-no-breaches = Sin incumplimientos de SLA activos
handoff-transcripts-error = Transcripciones no disponibles: {error}
handoff-transcripts-empty = Aún no hay transcripciones. Resuelve una conversación para guardar una.
handoff-transcript = Transcripción
handoff-transcript-empty = No se guardó ninguna instantánea de mensajes para esta transcripción.
handoff-transcript-notes = Notas de resolución
handoff-transcript-error = Transcripción no disponible: {error}
handoff-deflection-empty = Sin datos de desvío
handoff-deflection-error = Datos de desvío no disponibles
handoff-analytics-error = Analíticas no disponibles: {error}
handoff-analytics-empty = Aún no hay conversaciones resueltas — las analíticas aparecen tras la primera transcripción.
handoff-analytics-transfers = Transferencias (guardadas)
handoff-analytics-periods = {count} días con actividad
handoff-analytics-avg-wait = Espera media antes de un agente
handoff-analytics-avg-handle = Tiempo medio de gestión
handoff-analytics-satisfaction = Satisfacción
handoff-channels-error = Canales no disponibles: {error}
handoff-channels-empty = Aún no hay canales. Un canal aparece cuando llega un handoff desde el chat.
handoff-channel-active = Activo
handoff-channel-waiting = En espera
handoff-channel-agents = Agentes
handoff-channel-kind = Tipo
handoff-channel-source = Origen
handoff-channel-derived = de la cola
handoff-channel-configured = configurado
handoff-csat-error = CSAT no disponible: {error}
handoff-csat-overall = Puntuación global
handoff-csat-count = {count} valoraciones
handoff-csat-positive = Valorado 4 o 5
handoff-csat-helpfulness = Utilidad
handoff-csat-responses = Respuestas
handoff-csat-collected = Recogidas al resolver
handoff-csat-recent = Valoraciones recientes
handoff-csat-empty = Aún sin valoraciones
handoff-csat-no-comment = Sin comentario
handoff-analytics-day-detail = espera {wait} · gestión {handle}
handoff-all-channels = Todos los canales
handoff-channel-webchat = Webchat
handoff-channel-whatsapp = WhatsApp
handoff-channel-telegram = Telegram
handoff-channel-email = Correo
handoff-refresh = Actualizar
handoff-stat-active = Conversaciones activas
handoff-stat-queue = En cola
handoff-stat-agents = Agentes disponibles
handoff-stat-wait = Espera media (s)
handoff-stat-csat = Puntuación CSAT
handoff-agents-invite = + Invitar agente
handoff-agents-export = Exportar CSV
handoff-col-agent = Agente
handoff-col-status = Estado
handoff-col-active-chats = Chats activos
handoff-col-handled-today = Atendidas hoy
handoff-col-avg-handling = Tiempo medio de gestión
handoff-col-csat = CSAT
handoff-col-skills = Habilidades
handoff-col-actions = Acciones
handoff-deflection-title = Principales motivos de desvío
handoff-col-reason = Motivo
handoff-col-count = Cantidad
handoff-col-trend = Tendencia
handoff-recent-csat = Respuestas CSAT recientes
handoff-col-date = Fecha
handoff-col-customer = Cliente
handoff-col-channel = Canal
handoff-col-rating = Valoración
handoff-col-comment = Comentario
handoff-col-duration = Duración
handoff-col-messages = Mensajes
handoff-col-outcome = Resultado
handoff-sla-breaches-title = Incumplimientos de SLA activos
handoff-col-conversation = Conversación
handoff-col-stage = Etapa
handoff-col-elapsed = Transcurrido
handoff-col-sla = SLA
handoff-target-agent = Agente de destino
handoff-transfer-reason = Motivo de la transferencia
handoff-internal-note = Nota interna
handoff-reply-placeholder = Escribe una respuesta al cliente…
handoff-reply-send = Enviar respuesta
handoff-resolve-title = Resolver conversación
handoff-outcome = Resultado
handoff-outcome-resolved = Resuelta
handoff-outcome-transferred = Transferida
handoff-outcome-abandoned = Abandonada
handoff-csat-rating = Valoración del cliente
handoff-notes = Notas de resolución
handoff-notes-placeholder = ¿Qué se hizo por este cliente?

# --- #3427 attendant join, queue and connection states ---
attendant-queue-loading = Cargando conversaciones…
attendant-queue-empty = No hay conversaciones en espera
attendant-filter-empty = Ninguna conversación coincide con este filtro.
attendant-filter-queue = Filtrar conversaciones
attendant-join-title = Unirse como agente
attendant-join-desc = Registra esta cuenta conectada para recibir conversaciones transferidas por el bot.
attendant-join = Unirse como agente
attendant-joining = Uniéndose…
attendant-join-failed = No se pudo unir como agente.
attendant-join-first = Únete como agente antes de tomar una conversación.
attendant-join-rejoin = Tu sesión anterior terminó. Únete de nuevo para recibir conversaciones.
attendant-not-joined = Sin registrar
attendant-status-not-joined = Únete para recibir conversaciones
attendant-status-waiting = En espera
attendant-status-queued = En cola
attendant-status-assigned = Asignada
attendant-status-active = Activa
attendant-status-resolved = Resuelta
attendant-anonymous = Anónimo
attendant-you = Tú
attendant-claim = Tomar
attendant-claim-next = Atender siguiente
attendant-claim-next-title = Atender la siguiente conversación de la cola (N)
attendant-claim-next-hint = Siguiente en la cola · pulsa N
attendant-claim-next-empty = No hay conversaciones en espera. La cola está vacía.
attendant-claim-next-taken = Otro agente tomó esa conversación. La cola se actualizó.
attendant-claim-next-denied = Únete como agente antes de atender la siguiente conversación.
attendant-claim-next-unavailable = La cola no está disponible en este momento. Inténtalo de nuevo.
attendant-claim-next-success = {name} atendido · posición {position} en la cola
attendant-claim-next-in-progress = Atendiendo la siguiente conversación…
attendant-retry = Reintentar
attendant-connection-offline = Sin conexión
attendant-connection-live = En directo
attendant-connection-polling = Actualización periódica
attendant-sign-in-required = Inicia sesión para usar la consola de agente.
attendant-forbidden = No tienes permiso para usar la consola de agente.
attendant-server-error = El servicio de agentes no está disponible. Inténtalo de nuevo.
attendant-http-error = La solicitud falló ({status})
attendant-history-empty = No hay conversaciones anteriores.
attendant-no-messages = Todavía no hay mensajes.
attendant-intent-empty = Esperando mensajes…
attendant-intent-general = Consulta general
attendant-summary-empty = Ninguna conversación seleccionada
attendant-ai-intent = Intención detectada
attendant-transfer-no-agents = No hay otros agentes en línea.
attendant-select-attendant = Selecciona un agente primero.
attendant-select-first = Selecciona una conversación primero.
attendant-toast-joined = Estás en línea como agente.
attendant-toast-message-sent = Mensaje enviado
attendant-toast-message-accepted = Mensaje aceptado para su entrega
attendant-toast-new-conversation = Nueva conversación en la cola
attendant-toast-new-message = Nuevo mensaje de {name}
attendant-toast-transfer-in = Se te ha transferido una conversación
attendant-just-now = Ahora mismo
attendant-reply-greeting = ¡Hola! ¿Cómo puedo ayudarte hoy?
attendant-reply-help = Con gusto te ayudo. Déjame revisarlo.
attendant-reply-anything = ¿Puedo ayudarte con algo más?
attendant-polish = Mejorar el mensaje con IA
attendant-polish-disabled = La mejora de mensajes está desactivada.
attendant-polish-done = Mensaje mejorado.
attendant-polish-empty = Escribe un mensaje primero.
attendant-quick-anything = ¿Puedo ayudarte con algo más?
attendant-status-abandoned = Abandonada

# --- #4727 attendant MVP: fixture, canned responses, tags and wrap-up ---
attendant-fixture-load = Cargar datos de ejemplo
attendant-fixture-ready = Los datos de ejemplo del agente están listos.
attendant-fixture-forbidden = Se requiere acceso de administrador para cargar los datos de ejemplo.
attendant-fixture-failed = No se pudieron cargar los datos de ejemplo: {error}
attendant-canned-load-failed = No se pudieron cargar las respuestas predefinidas.
attendant-tags-edit = Editar etiquetas de la conversación
attendant-tags-title = Etiquetas de la conversación
attendant-tags-empty = Ninguna etiqueta aplicada
attendant-tags-none-available = No hay etiquetas disponibles
attendant-tags-save = Guardar etiquetas
attendant-tags-saved = Etiquetas guardadas
attendant-tags-load-failed = No se pudieron cargar las etiquetas.
attendant-wrap-up-title = Finalizar conversación
attendant-wrap-up-code = Código de finalización
attendant-wrap-up-code-none = Sin código de finalización
attendant-wrap-up-no-codes = No hay códigos de finalización disponibles
attendant-wrap-up-notes = Notas de finalización
attendant-wrap-up-notes-placeholder = Añada notas de resolución para el registro
attendant-wrap-up-follow-up = Requiere seguimiento
attendant-wrap-up-follow-up-date = Fecha de seguimiento
attendant-wrap-up-confirm = Finalizar y cerrar
attendant-wrap-up-codes-load-failed = No se pudieron cargar los códigos de finalización.
attendant-wrap-up-failed = No se pudo finalizar la conversación: {error}
attendant-toast-wrap-up-done = Conversación finalizada
