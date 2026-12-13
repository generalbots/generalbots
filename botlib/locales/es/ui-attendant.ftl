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
