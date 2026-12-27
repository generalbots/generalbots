# General Bots - Error Messages (English)
# This file contains all error message translations

# =============================================================================
# HTTP Errors
# =============================================================================

error-http-400 = Solicitud incorrecta. Por favor verifica tu entrada.
error-http-401 = Autenticación requerida. Por favor inicia sesión.
error-http-403 = No tienes permiso para acceder a este recurso.
error-http-404 = { $entity } no encontrado.
error-http-409 = Conflicto: { $message }
error-http-429 = Demasiadas solicitudes. Por favor espera { $seconds } segundos.
error-http-500 = Error interno del servidor. Por favor intenta más tarde.
error-http-502 = Puerta de enlace incorrecta. El servidor recibió una respuesta inválida.
error-http-503 = Servicio temporalmente no disponible. Por favor intenta más tarde.
error-http-504 = La solicitud expiró después de { $milliseconds }ms.

# =============================================================================
# Validation Errors
# =============================================================================

error-validation-required = { $field } es requerido.
error-validation-email = Por favor ingresa una dirección de correo válida.
error-validation-url = Por favor ingresa una URL válida.
error-validation-phone = Por favor ingresa un número de teléfono válido.
error-validation-min-length = { $field } debe tener al menos { $min } caracteres.
error-validation-max-length = { $field } no debe tener más de { $max } caracteres.
error-validation-min-value = { $field } debe ser al menos { $min }.
error-validation-max-value = { $field } no debe ser mayor que { $max }.
error-validation-pattern = El formato de { $field } es inválido.
error-validation-unique = { $field } ya existe.
error-validation-mismatch = { $field } no coincide con { $other }.
error-validation-date-format = Por favor ingresa una fecha válida en el formato { $format }.
error-validation-date-past = { $field } debe ser en el pasado.
error-validation-date-future = { $field } debe ser en el futuro.

# =============================================================================
# Authentication Errors
# =============================================================================

error-auth-invalid-credentials = Correo o contraseña inválidos.
error-auth-account-locked = Tu cuenta ha sido bloqueada. Por favor contacta a soporte.
error-auth-account-disabled = Tu cuenta ha sido deshabilitada.
error-auth-session-expired = Tu sesión ha expirado. Por favor inicia sesión nuevamente.
error-auth-token-invalid = Token inválido o expirado.
error-auth-token-missing = Se requiere token de autenticación.
error-auth-mfa-required = Se requiere autenticación de múltiples factores.
error-auth-mfa-invalid = Código de verificación inválido.
error-auth-password-weak = La contraseña es muy débil. Por favor usa una contraseña más fuerte.
error-auth-password-expired = Tu contraseña ha expirado. Por favor restablécela.

# =============================================================================
# Configuration Errors
# =============================================================================

error-config = Error de configuración: { $message }
error-config-missing = Configuración faltante: { $key }
error-config-invalid = Valor de configuración inválido para { $key }: { $reason }
error-config-file-not-found = Archivo de configuración no encontrado: { $path }
error-config-parse = Error al analizar configuración: { $message }

# =============================================================================
# Database Errors
# =============================================================================

error-database = Error de base de datos: { $message }
error-database-connection = Error al conectar a la base de datos.
error-database-timeout = La operación de base de datos expiró.
error-database-constraint = Violación de restricción de base de datos: { $constraint }
error-database-duplicate = Ya existe un registro con este { $field }.
error-database-migration = La migración de base de datos falló: { $message }

# =============================================================================
# File & Storage Errors
# =============================================================================

error-file-not-found = Archivo no encontrado: { $filename }
error-file-too-large = El archivo es muy grande. El tamaño máximo es { $maxSize }.
error-file-type-not-allowed = Tipo de archivo no permitido. Tipos permitidos: { $allowedTypes }.
error-file-upload-failed = La subida del archivo falló: { $message }
error-migration-bundle-unsupported = Este paquete fue exportado por otro asistente en un formato que este importador no lee ({ $detectedFormat } v{ $detectedVersion }); este servidor lee { $expectedFormat } v{ $expectedVersion }.
error-migration-bundle-unreadable = No se pudo leer el paquete: falta el manifiesto o no es JSON válido.
error-file-read = Error al leer archivo: { $message }
error-file-write = Error al escribir archivo: { $message }
error-storage-full = Cuota de almacenamiento excedida.
error-storage-unavailable = El servicio de almacenamiento no está disponible.

# =============================================================================
# Network & External Service Errors
# =============================================================================

error-network = Error de red: { $message }
error-network-timeout = La conexión expiró.
error-network-unreachable = El servidor no es alcanzable.
error-service-unavailable = Servicio no disponible: { $service }
error-external-api = Error de API externa: { $message }
error-rate-limit = Límite de tasa alcanzado. Reintentar después de { $seconds }s.

# =============================================================================
# Bot & Dialog Errors
# =============================================================================

error-bot-not-found = Bot no encontrado: { $botId }
error-bot-disabled = Este bot está actualmente deshabilitado.
error-bot-script-error = Error de script en línea { $line }: { $message }
error-bot-timeout = La respuesta del bot expiró.
error-bot-quota-exceeded = Cuota de uso del bot excedida.
error-dialog-not-found = Diálogo no encontrado: { $dialogId }
error-dialog-invalid = Configuración de diálogo inválida: { $message }

# =============================================================================
# LLM & AI Errors
# =============================================================================

error-llm-unavailable = El servicio de IA no está disponible actualmente.
error-llm-timeout = La solicitud de IA expiró.
error-llm-rate-limit = Límite de tasa de IA excedido. Por favor espera antes de intentar nuevamente.
error-llm-content-filter = El contenido fue filtrado por las pautas de seguridad.
error-llm-context-length = La entrada es muy larga. Por favor acorta tu mensaje.
error-llm-invalid-response = Se recibió una respuesta inválida del servicio de IA.
error-llm-empty-response = Lo siento, no pude procesar tu mensaje ahora. Intenta de nuevo en unos segundos.
error-model-busy = El modelo local está ocupado con otras solicitudes. Espera un momento e inténtalo de nuevo.
error-model-not-ready = El modelo local aún no está listo. Espera un momento e inténtalo de nuevo.

# =============================================================================
# Email Errors
# =============================================================================

error-email-send-failed = Error al enviar correo: { $message }
mail-ui-no-account = Añade una cuenta de correo para enviar este mensaje. No se envió nada.
mail-ui-not-configured = Añade una cuenta de correo para enviar este mensaje. No se envió nada.
mail-ui-unreachable = No se pudo contactar con el servidor de correo { $server } en el puerto { $port }. Comprueba tu conexión y vuelve a intentarlo.
mail-ui-auth-failed = El servidor de correo { $server } rechazó el inicio de sesión. Vuelve a iniciar sesión y reinténtalo.
mail-ui-oauth-not-connected = Tu sesión de correo ha caducado o fue rechazada. No se envió nada.
mail-ui-queued = El servidor de correo no está accesible en este momento. El mensaje quedó en cola localmente y se enviará automáticamente: no hace falta reenviarlo.
error-email-invalid-recipient = Dirección de correo del destinatario inválida: { $email }
error-email-attachment-failed = Error al adjuntar archivo: { $filename }
error-email-template-not-found = Plantilla de correo no encontrada: { $template }

# =============================================================================
# Calendar & Scheduling Errors
# =============================================================================

error-calendar-conflict = El horario conflictúa con un evento existente.
error-calendar-past-date = No se pueden programar eventos en el pasado.
error-calendar-invalid-recurrence = Patrón de recurrencia inválido.
error-calendar-event-not-found = Evento no encontrado: { $eventId }

# =============================================================================
# Task Errors
# =============================================================================

error-task-not-found = Tarea no encontrada: { $taskId }
error-task-already-completed = La tarea ya ha sido completada.
error-task-circular-dependency = Se detectó una dependencia circular en las tareas.
error-task-invalid-status = Transición de estado de tarea inválida.

# =============================================================================
# Permission Errors
# =============================================================================

error-permission-denied = No tienes permiso para realizar esta acción.
error-permission-resource = No tienes acceso a este { $resource }.
error-permission-action = No puedes { $action } este { $resource }.
error-permission-owner-only = Solo el propietario puede realizar esta acción.

# =============================================================================
# Generic Errors
# =============================================================================

error-internal = Error interno: { $message }
error-unexpected = Ocurrió un error inesperado. Por favor intenta nuevamente.
error-not-implemented = Esta función aún no está implementada.
error-maintenance = El sistema está en mantenimiento. Por favor intenta más tarde.
error-unknown = Ocurrió un error desconocido.

# =============================================================================
# Contrato de API localizado (#2094) — códigos estables, mensajes localizados
# =============================================================================

error-locale-invalid = El idioma solicitado no es válido.
error-locale-unsupported = Este idioma no está disponible.
error-locale-persist-failed = No se pudo guardar tu preferencia de idioma.
error-bot-id-required = El id del bot es obligatorio.
error-bot-id-invalid = El id del bot no es válido.
error-bot-name-required = El nombre del bot es obligatorio.
error-token-invalid-format = El formato del token no es válido.
error-token-signing-failed = No se pudo firmar el token.
error-token-signature-invalid = La firma del token no es válida.
error-token-payload-invalid = El contenido del token no es válido.
error-token-payload-json-invalid = El contenido del token no es un JSON válido.
error-cloud-token-required = Proporciona un cloud_token.
error-llm-subscription-token-missing = Falta el token de suscripción.
error-llm-token-store-unavailable = El almacén de tokens no está disponible.
error-llm-subscription-token-expired = El token de suscripción expiró; envía el mensaje de nuevo.
error-llm-prompt-missing = No hay ningún prompt en la solicitud.
error-llm-account-unlinked = Conecta tu cuenta de Claude o ChatGPT en Ajustes → Cuentas de IA primero.

error-timeout = La solicitud ha caducado. Inténtalo de nuevo.

# =============================================================================
# Errores de API localizados — rutas, sincronización, pares, uso del equipo (#2094)
# =============================================================================

error-agent-drive-database-unavailable = El almacén de archivos no está disponible temporalmente.
error-agent-drive-lookup-failed = No se pudo leer la conversación. Inténtalo de nuevo.
error-agent-drive-conversation-not-found = Conversación no encontrada.
error-agent-drive-bad-owner = El registro del propietario de la conversación no es válido.
error-agent-drive-forbidden = Esta conversación pertenece a otro usuario.
error-agent-drive-bad-bot = El registro del bot de esta conversación no es válido.
error-agent-drive-workspace-stopped = El espacio de trabajo del agente no está en ejecución.
error-agent-drive-no-files = No hay archivos en la carpeta de salida del espacio de trabajo.
error-agent-drive-named-files-missing = Los archivos solicitados no están en la carpeta de salida del espacio de trabajo.
error-agent-drive-save-failed = No se pudo guardar ningún archivo en Drive.
error-agent-drive-file-missing = El archivo no está en la carpeta de salida del espacio de trabajo.
error-agent-drive-save-one-failed = No se pudo guardar el archivo en Drive.
error-agent-drive-bad-path = La ruta de Drive devuelta por el almacén no es válida.
error-agent-drive-link-failed = No se pudo crear el enlace para compartir.
error-subagent-no-llm = No hay ningún proveedor de LLM configurado para subagentes.
error-goal-run-not-running = Esta ejecución de meta no está en curso.
error-goal-run-not-paused = Esta ejecución de meta no está en pausa.
error-goal-run-program-required = Una ejecución de meta necesita un programa (tool:<nombre>) o un resultado clave con una fuente de métrica.
error-goal-run-program-invalid = La referencia del programa debe nombrar un tool del .gbdialog de este bot (tool:<nombre>).
error-goal-run-program-missing = El programa tool:<nombre> no está versionado en el .gbdialog de este bot. Haz el commit antes de vincular una ejecución.
error-goal-run-demo-disabled = Las ejecuciones simuladas de metas están desactivadas. Configura un programa o una fuente de métrica.
error-goal-run-key-result-required = Elige el resultado clave que actualiza esta ejecución.
error-goal-run-not-found = Ejecución de meta no encontrada.
error-goal-run-cron-invalid = La expresión cron no es válida. Usa cinco campos: minuto hora día mes día de la semana.
error-goal-run-cron-required = El modo cron necesita una expresión.
error-goal-run-timezone-invalid = La zona horaria no es un nombre IANA válido (por ejemplo America/New_York).
error-goal-run-schedule-conflict = La programación entra en conflicto con esta ejecución: una expresión cron exige el modo cron y una ejecución de demostración no se puede programar.
error-goal-run-schedule-mode-invalid = El modo de programación debe ser interval o cron.
error-goal-run-already-active = Este resultado clave ya tiene una ejecución activa. Pausa o detén la existente primero.
error-goal-run-schedule-locked = Pausa la ejecución antes de cambiar su programación.
error-autotask-not-found = Tarea automática no encontrada.
error-autotask-intent-required = Describe qué debe hacer la tarea.
error-peer-network-disabled = La red de pares está desactivada en este nodo.
error-peer-network-unauthorized = Se requiere un token de par válido.
error-peer-network-unconfigured = Este nodo no tiene token de par configurado, así que los endpoints de par están cerrados.
error-peer-network-forbidden = Se requiere una sesión de administrador para este control de par.
error-peer-network-invalid = La solicitud de par no es válida: { $message }
error-peer-network-unknown-node = Nodo de par desconocido: { $message }
error-peer-network-registry-full = El registro de pares está lleno.
error-peer-network-payload-store-full = El almacén de cargas de par está lleno: { $message }
error-peer-network-recipient-required = El parámetro de consulta recipient es obligatorio.
error-drive-sync-field-required = { $field } es obligatorio.
error-drive-sync-field-absolute = { $field } debe ser una ruta absoluta.
error-drive-sync-field-parent = { $field } no puede contener '..'.
error-drive-sync-field-not-folder = { $field } no es una carpeta en esta máquina: { $path }
error-drive-sync-field-outside-workspace = { $field } must be inside the caller's workspace: { $path }
error-drive-sync-field-local-folder = La carpeta local
error-drive-sync-field-drive-folder = La carpeta de Drive
error-drive-sync-job-not-found = La tarea de sincronización { $id } no se encontró.
error-drive-sync-job-name-required = El nombre de la tarea de sincronización es obligatorio.
error-drive-sync-job-exists = Ya existe una tarea de sincronización llamada { $name }.
error-drive-sync-conflict-path-required = La ruta del conflicto es obligatoria.
error-drive-sync-conflict-path-escape = La ruta del conflicto se sale de su carpeta de sincronización.
error-drive-sync-task-failed = La tarea { $task } falló: { $error }
error-org-auth-service-unavailable = El servicio de directorio no está disponible.
error-org-default-delete = La organización predeterminada no se puede eliminar.
error-org-settings-save-failed = No se pudo guardar la configuración de la organización.
error-org-name-required = El nombre de la organización es obligatorio.
error-org-tenant-missing = Todavía no existe un tenant: ejecuta las migraciones o el arranque primero.
error-computer-use-session-required = Se requiere un id de sesión.
error-computer-use-kind-invalid = El tipo debe ser 'browser' o 'terminal'.
error-computer-use-action-not-found = Acción no encontrada.
error-computer-use-no-consent = No hay registro de consentimiento para esta acción; apruébala primero.
error-computer-use-browser-only = Esta acción debe ejecutarse en el panel del navegador.
error-computer-use-url-missing = La acción no tiene URL.
error-terminal-approval-required = La ejecución en terminal requiere la aprobación explícita del usuario.
error-agent-vm-disabled = El Agente/VM está desactivado en esta conversación. Actívalo en los controles del chat para usar el espacio de trabajo.
error-terminal-action-id-required = La ejecución en terminal requiere un id de acción aprobado.
error-terminal-command-required = El comando es obligatorio.
error-terminal-command-too-long = El comando está limitado a 16000 caracteres.
error-terminal-blocked-pattern = El comando coincide con un patrón destructivo bloqueado.
error-terminal-workspace-stopped = El espacio de trabajo del agente no está en ejecución. Termina el aprovisionamiento (o reinicia la aplicación) e inténtalo de nuevo.
error-terminal-timeout = El comando agotó el tiempo de espera.

# =============================================================================
# Colaboración, grupos, autotareas y cuentas de IA (#2094)
# =============================================================================

error-db-unavailable = La base de datos no está disponible en este momento. Inténtalo de nuevo.
error-collab-invalid-resource = El tipo o el id del recurso no es válido.
error-collab-owner-only = Solo el propietario puede hacer esto.
error-collab-invalid-grantee-type = El tipo de destinatario debe ser 'user' o 'domain'.
error-collab-invalid-role = El rol no es válido.
error-collab-invalid-grantee-id = El id del destinatario no es válido.
error-collab-grant-not-found = No se encontró el permiso.
error-collab-invalid-new-owner = El id del nuevo propietario no es válido.
error-collab-link-not-found = No se encontró el enlace para compartir.
error-collab-comment-not-found = No se encontró el comentario.
error-collab-comment-resolve-forbidden = No se encontró el comentario, o no es tuyo para resolverlo.
error-collab-comment-body-required = El cuerpo del comentario es obligatorio.
error-collab-comment-too-long = El comentario está limitado a 8000 caracteres.
error-collab-invalid-emoji = El emoji no es válido.
error-collab-invalid-cursor = El cursor 'before' no es válido.
error-collab-invalid-action = La acción no es válida.
error-collab-invalid-name = El nombre no es válido.
error-collab-content-required = El contenido es obligatorio.
error-collab-content-too-large = El contenido es demasiado grande.
error-collab-version-not-found = No se encontró la versión.
error-collab-invalid-base-version = La versión base no es válida.
error-collab-invalid-client-op-id = El identificador de la operación no es válido.
error-collab-stale-base-version = El recurso cambió desde esa versión base.
error-collab-invalid-parent = El id del padre no es válido.
error-collab-invalid-op-type = El tipo de operación no es válido.
error-collab-operation-not-found = No se encontró la operación.
error-collab-not-a-conflict = La operación no es un conflicto sin resolver.
error-collab-invalid-resolution = La resolución debe ser 'accept-server' o 'accept-client'.
error-group-budget-not-found = No se encontró el presupuesto del grupo.
error-group-budget-invalid-id = El id del presupuesto no es válido.
error-group-budget-amount-invalid = El importe debe ser cero o positivo.
error-group-budget-caps-invalid = Los límites deben ser cero o positivos (cero significa sin límite).
error-autotask-fields-required = El título, la programación y el comando son obligatorios.
error-autotask-kind-invalid = El tipo debe ser 'cron' o 'systemd'.
error-autotask-schedule-invalid = La programación debe ser una expresión cron válida de cinco campos.
error-conversation-not-found = No se encontró la conversación.
error-conversation-session-invalid = La sesión de la conversación no es válida.
error-subagent-invalid-tasks = Las tareas del subagente no son válidas.
error-ai-account-unknown-provider = El proveedor de cuenta de IA es desconocido.
error-ai-account-workspace-unavailable = El espacio de trabajo del agente no está disponible en esta compilación.
error-ai-account-agent-invalid = El agente debe ser reasoning, agentic o fast.
error-ai-account-not-connected-vibe = Conecta la cuenta antes de asignarla a Vibe.
error-ai-account-not-connected-chat = Conecta la cuenta antes de seleccionarla para el chat.
error-computer-use-action-id-mismatch = El id de la acción no coincide con la ruta.
error-http-no-route = Ninguna ruta coincide con esta ruta.
error-goal-run-advance-refused = La ejecución no puede avanzar en su estado actual.

# =============================================================================
# People, attendance and products routes (#2094)
# =============================================================================

error-person-not-found = Persona no encontrada.
error-team-not-found = Equipo no encontrado.
error-time-off-not-found = Solicitud de ausencia no encontrada.
error-people-invalid-start-date = La fecha inicial no es válida. Usa el formato AAAA-MM-DD.
error-people-invalid-end-date = La fecha final no es válida. Usa el formato AAAA-MM-DD.
error-attendance-webhook-not-found = Webhook no encontrado.
error-attendance-session-id-invalid = El id de la sesión no es válido.
error-attendance-session-not-found = Sesión no encontrada.
error-attendance-attendant-id-required = El id del agente es obligatorio.
attendance-no-attendant-matching-skills = No se encontró ningún agente con las habilidades requeridas.
attendance-response-sent = Respuesta enviada.
error-product-not-found = Producto no encontrado.
error-product-name-required = El nombre del producto es obligatorio.
error-product-invalid-price = Introduce un precio válido de cero o más.
error-product-invalid-cost = Introduce un costo válido de cero o más o déjalo en blanco.
error-product-invalid-tax-rate = Introduce una tasa de impuesto válida de cero o más.
error-product-invalid-unit = Introduce una unidad.
error-product-invalid-stock = Introduce una cantidad entera de stock de -1 o más.
error-product-invalid-threshold = Introduce un umbral entero de stock bajo de cero o más.
error-product-invalid-status = Elige Activo o Inactivo.
error-product-invalid-movement = Elige un tipo de movimiento de stock válido.
error-product-invalid-quantity = Introduce una cantidad en stock de cero o más.
error-product-invalid-result = La cantidad resultante en stock está fuera de rango.
error-service-not-found = Servicio no encontrado.
error-service-invalid-value = El valor del servicio no es válido.
error-service-price-required = Este servicio no tiene precio; informa un valor.

# Service-tax value validation (#2094)
error-invalid-value = No se pudo interpretar el valor indicado.
error-value-required = Es necesario indicar un valor para este servicio.
error-file-archive-unsafe = The archive was refused: { $reason }.
error-file-content-mismatch = The file content does not match its type ({ $expected } expected, { $detected } found).
error-file-empty = The uploaded file is empty.
error-file-extension-blocked = Files with the .{ $extension } extension are not allowed.
error-file-extension-unknown = The .{ $extension } extension is not recognised.
error-file-name-invalid = The file name is not valid.
error-collab-comment-denied = Un visor no puede comentar en este recurso.
error-collab-link-limit = Este recurso ya tiene el número máximo de enlaces para compartir.

# Goals × AutoTask conversational authoring (#3228)
error-goals-automation-draft-not-approved = Este borrador cambió desde su revisión. Revise el código actual y apruébelo de nuevo.
error-goals-automation-repo-required = Este bot no tiene repositorio de código fuente, así que la automatización no se puede guardar. Conecte el bot a un repositorio primero.
error-goals-automation-write-failed = No se pudo guardar la automatización en el repositorio del bot. Inténtelo de nuevo.
error-goals-automation-kr-not-found = No se encontró el resultado clave de esta automatización.
error-goals-automation-kr-unavailable = No se pudo leer el resultado clave ahora. Inténtelo de nuevo.
error-goals-automation-invalid = La automatización no se puede crear a partir de este objetivo y resultado clave.
error-goals-automation-objective-not-found = No se encontró el objetivo.
error-goals-automation-forbidden = Solo el responsable de este resultado clave o un administrador puede automatizarlo.

# #3370/#3371 share notifications
error-collab-unknown-recipient = No existe ninguna cuenta con ese correo en este espacio de trabajo.
error-collab-recipient-outside-workspace = Esa cuenta pertenece a otro espacio de trabajo.

# --- #3427 attendant flow errors ---
error-attendance-not-queued = Esta conversación no está esperando a un agente.
error-attendance-already-claimed = Otro agente ya ha tomado esta conversación.
error-attendance-queue-empty = No hay conversaciones en espera en la cola.
error-attendance-unavailable = La cola de atención no está disponible en este momento. Inténtalo de nuevo.
error-attendance-join-required = Únete como agente antes de tomar esta conversación.
error-attendance-not-owner = Esta conversación pertenece a otro agente.
error-attendance-agent-not-found = Ese agente no se ha unido a la consola.
attendance-response-accepted = Respuesta aceptada para su entrega.
error-attendance-save-failed = No se pudo guardar la respuesta. Inténtalo de nuevo.
error-attendance-delivery-failed = La respuesta se guardó, pero no se pudo entregar al cliente. Reintenta para entregarla.
error-attendance-delivery-unavailable = Esta conversación no puede recibir la respuesta en este momento. Inténtalo de nuevo.
error-attendance-message-id-invalid = La referencia de la respuesta no es válida.

error-service-name-required = El nombre del servicio es obligatorio.
error-service-invalid-type = Elija Tarifa por Hora, Precio Fijo o Recurrente.
error-service-conflicting-rates = Envíe solo la tarifa del tipo de servicio seleccionado.
error-service-invalid-rate = Introduzca una tarifa válida de cero o más.
error-service-invalid-hours = Introduzca horas válidas de cero o más, con el máximo no inferior al mínimo.
error-service-invalid-billing-cycle = Elija Mensual, Trimestral o Anual.
error-service-invalid-trial-days = Introduzca un período de prueba entero de cero o más días.

# Chat model, attachment, Drive listing and workspace errors (chat/Drive UAT #2996)
error-model-unreachable = No se pudo contactar con el modelo de lenguaje. Revisa la conexión e inténtalo de nuevo.
error-model-auth = El modelo de lenguaje rechazó las credenciales. Revisa la clave en Configuración.
error-model-rate-limited = El modelo de lenguaje está limitando solicitudes ahora. Espera un momento e inténtalo de nuevo.
error-model-error = El modelo de lenguaje devolvió un error. Inténtalo de nuevo.
error-model-timeout = El modelo de lenguaje tardó demasiado en responder. Inténtalo de nuevo.
error-model-context = La conversación es más larga de lo que el modelo puede leer de una vez. Inicia una nueva conversación o acorta el mensaje.
workspace-step-starting-vm = Iniciando la máquina virtual
workspace-step-starting-vm-detail = El primer inicio puede tardar unos minutos.
error-workspace-start-timeout = La máquina virtual no inició a tiempo. Sigue iniciándose en segundo plano; inténtalo de nuevo en unos minutos.
error-workspace-start-failed = No se pudo iniciar la máquina virtual. Inténtalo de nuevo; si sigue fallando, revisa la máquina virtual en Configuración.
error-workspace-service-restarting = Reiniciando el servicio de la máquina virtual…
error-workspace-service-failed = El servicio de la máquina virtual no respondió. Reinicia el equipo o WSL.
error-attachment-storage-full = El disco de este equipo está lleno: el archivo no se guardó. Libera espacio y vuelve a adjuntarlo.
error-attachment-not-stored = El archivo no se pudo guardar en Drive.
error-attachment-too-large = El archivo supera el límite de 50 MB.
error-attachment-not-read = El archivo no se pudo guardar o leer.
error-memory-not-updated = No pude actualizar tu memoria guardada. Inténtalo de nuevo.
memory-forgot-none = Nada en tu memoria coincidía con eso, así que no se eliminó nada.
memory-forgot-one = Hecho: eliminé 1 elemento de tu memoria.
memory-forgot-many = Hecho: eliminé { $count } elementos de tu memoria.
error-command-failed = No pude completar esa acción. Inténtalo de nuevo o pregunta de otra forma.
error-tool-invalid-name = Nombre de herramienta inválido: { $name }
error-tool-not-available = La herramienta «{ $name }» no está disponible aquí.
chat-drive-unavailable = Drive no está disponible para este espacio de trabajo.
chat-drive-list-failed = No se pudieron listar los archivos de tu Drive.
chat-drive-list-empty = No se encontraron archivos en tu Drive.
chat-drive-list-empty-query = No se encontraron archivos que coincidan con «{ $query }» en tu Drive.
chat-drive-list-heading = Archivos en tu Drive (más recientes primero, hasta { $limit }):
chat-drive-list-heading-query = Archivos en tu Drive que coinciden con «{ $query }» (más recientes primero, hasta { $limit }):
chat-drive-open = Abrir en Drive
