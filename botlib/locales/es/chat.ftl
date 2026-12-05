# General Bots — es — Chat turn indicator (#2098)
# One .ftl per feature; keys are identical across all ten locales.

status-sending = Enviando…
status-slow = El proveedor es lento… aún esperando
chat-slow-hint = El modelo tarda en responder — puedes detenerlo e intentarlo de nuevo.

# Engine status, external-send confirmation and author heading (#3257)
chat-engine-status-label = Modelo y destino
chat-engine-on-this-computer = en este equipo
chat-engine-on-your-network = en tu red
chat-engine-network-with-host = en tu red ({ $host })
chat-engine-external = externo
chat-engine-external-with-host = externo: { $host }
chat-external-confirm-title = Confirmación
chat-external-confirm-body = Elegiste { $model }. Lo que escribas y adjuntes se enviará a { $host }, fuera de este equipo. ¿Continuar?
chat-external-confirm-denied = Rechazaste este host antes. Continúa solo si es lo que quieres.
chat-external-confirm-cancel = Cancelar
chat-external-confirm-stay-local = Seguir con el modelo local
chat-external-confirm-continue = Continuar
chat-author-you = Tú
chat-author-assistant = Asistente

# Usage and limits drawer + composer Fast toggle (#3258)
# Same keys in all ten locales; values read from /api/llm/limits only.
chat-usage-trigger = Ver uso y límites
chat-usage-fast = Rápido
chat-usage-fast-title = Respuestas más rápidas y breves. Aumenta el consumo.
chat-usage-title = Uso y límites
chat-usage-close = Cerrar
chat-usage-limits = Límites
chat-usage-current = En uso
chat-usage-no-model = Sin modelo activo
chat-usage-refresh = Actualizar
chat-usage-refreshing = Actualizando…
chat-usage-refresh-failed = No se pudo actualizar ahora.
chat-usage-checked-at = Actualizado a las { $time }
chat-usage-loading = Leyendo los límites…
chat-usage-unavailable = El uso y los límites no están disponibles ahora.
chat-usage-empty = Este servidor no informa los límites de los motores.
chat-usage-no-bars = Este motor no informa límites ni renovación. Consúltalo con el proveedor.
chat-usage-local-open = No hay cuota ni coste. El límite es la capacidad de este ordenador.
chat-usage-local-hw = { $device } · { $vram } GB de memoria de vídeo
chat-usage-unlimited = Sin cuota
chat-usage-provenance = Cómo se leyó esto: { $parts }
chat-usage-seen = visto { $when }
chat-usage-refresh-note = No se pudo leer ahora; se muestra el último valor conocido.
chat-usage-adjust = Ajustar límites en Ajustes
chat-usage-reset-unknown = Renovación no informada
chat-usage-value-left-of = quedan { $remaining } de { $limit }
chat-usage-value-left = quedan { $remaining }
chat-usage-value-limit = límite { $limit }
chat-usage-reset-midnight = se renueva a medianoche
chat-usage-reset-at = se renueva a las { $time }
chat-usage-reset-on = se renueva { $when }
chat-usage-window-5h = Ventana de 5 horas
chat-usage-window-weekly = Límite semanal
chat-usage-window-requests = Solicitudes
chat-usage-window-tokens = Tokens
chat-usage-window-input = Tokens de entrada
chat-usage-window-output = Tokens de salida
chat-usage-window-daily = Límite diario
chat-usage-window-weekly-opus = Límite semanal · Opus
chat-usage-window-weekly-sonnet = Límite semanal · Sonnet
chat-usage-window-plan = Cuota del plan
chat-usage-status-within = Dentro del límite
chat-usage-status-warning = Cerca del límite
chat-usage-status-rejected = Cuota agotada
chat-usage-how-live = leído del servicio al actualizar
chat-usage-how-answer = informado con cada respuesta
chat-usage-how-none = solo avisa cuando se agota la cuota
chat-usage-source-session = sesión del agente
chat-usage-source-service = leído del servicio
chat-usage-source-turn = última respuesta del agente
chat-usage-source-headers = respuesta del proveedor
chat-usage-silent-codex = Codex aún no ha informado su cuota. Pulsa Actualizar para leerla ahora o envía un mensaje con Codex.
chat-usage-silent-claude = Claude Code informa su cuota con cada respuesta y aún no ha respondido desde que se inició el servidor. También puedes verla en claude.ai, en Ajustes › Uso.
chat-usage-silent-antigravity = Antigravity no informa límites aquí. Consulta la cuota en el propio Antigravity, con la misma cuenta de Google.
chat-usage-silent-plan = El plan informa sus límites con cada respuesta y aún no ha habido respuesta desde que se inició el servidor.
chat-usage-silent-api-key = Este proveedor aún no ha enviado límites. Llegan con cada respuesta, cuando el proveedor los informa.
