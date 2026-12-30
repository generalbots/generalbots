# Transactional email text (#2094). Subject and body only; MIME and envelope stay untouched.

email-greeting = Hola { $name },
email-signoff = Atentamente,
email-team = Equipo de General Bots
email-welcome-subject = Bienvenido a General Bots Cloud — plan { $plan }
email-welcome-body = ¡Bienvenido a General Bots Cloud! Su plan { $plan } ya está activo. Puede empezar a crear bots y gestionar su espacio de trabajo en { $url }
email-invoice-subject = Factura #{ $invoice } — General Bots Cloud
email-invoice-body = Se ha creado una nueva factura. Factura: { $invoice }. Importe: { $amount } { $currency }. Vea los detalles en { $url }
email-payment-success-subject = Pago confirmado — General Bots Cloud
email-payment-success-body = Su pago de { $amount } { $currency } ha sido confirmado. Plan: { $plan }. ¡Gracias por su suscripción!
email-subscription-activated-subject = Suscripción activada — General Bots Cloud
email-subscription-activated-body = Su suscripción { $plan } ya está activa. Puede gestionarla en { $url }
email-recurring-charge-subject = Cargo recurrente — factura #{ $invoice }
email-recurring-charge-body = Se ha cobrado su suscripción recurrente. Factura: { $invoice }. Importe: { $amount } { $currency }. Vea los detalles en { $url }
email-payment-failed-subject = Pago fallido — se requiere acción
email-payment-failed-body = Su pago de { $amount } { $currency } ha fallado. Factura: { $invoice }. Actualice su método de pago en { $url }
email-subscription-cancelled-subject = Suscripción cancelada — General Bots Cloud
email-subscription-cancelled-body = Su suscripción { $plan } ha sido cancelada. Si desea reactivarla, visite { $url }
email-grace-warning-subject = Pago vencido — aviso de suspensión del servicio
email-grace-warning-body = Su pago está vencido. El servicio se suspenderá en { $days } días. Actualice su método de pago de inmediato en { $url }
email-invitation-subject = Invitación para unirse a { $org }
email-invitation-body = Ha sido invitado a unirse a { $org }. Acepte su invitación en { $url }. Esta invitación caduca el { $expires }.
email-quota-limit-reached = Ha alcanzado el límite de su cuota de { $metric }.
email-quota-threshold = Ha usado { $current }% de su cuota de { $metric } (umbral: { $threshold }%).
email-metric-messages = mensajes
email-metric-storage = almacenamiento
email-metric-api-calls = llamadas de API
email-metric-bots = bots
email-metric-users = usuarios
email-metric-kb-documents = documentos de la base de conocimiento
email-metric-apps = aplicaciones
email-metric-emails-per-day = correos por día
email-metric-builds-per-day = compilaciones por día
email-metric-uploads-per-hour = cargas por hora

# Sharing and mention notifications (#2094)
email-share-subject = { $sender } compartió "{ $file }" con usted
email-share-download = Descargar { $file }
email-share-link-expires = Este enlace caduca el { $date }. Puede revocarlo en cualquier momento.
email-share-link-no-expiry = Este enlace no caduca. Puede revocarlo en cualquier momento.
email-mention-subject = { $author } le mencionó en un comentario
email-mention-body = { $author } le mencionó en { $resource_type } ({ $resource_id }). "{ $preview }" Abra la aplicación para ver y responder.

# semantic i18n key (#2542)
mail-new-message = Nuevo mensaje

# semantic i18n key (#2542)
mail-cc-bcc = Cc/Cco

# semantic i18n key (#2542)
mail-subject-label = Asunto:

# semantic i18n key (#2542)
mail-track-opens = Rastrear aperturas

# semantic i18n key (#2542)
mail-request-read-receipt = Solicitar confirmación de lectura

# semantic i18n key (#2542)
mail-priority-normal = Prioridad normal

# semantic i18n key (#2542)
mail-priority-high = Alta prioridad

# semantic i18n key (#2542)
mail-priority-low = Baja prioridad

# semantic i18n key (#2542)
mail-dialog-templates-title = Plantillas de correo

# semantic i18n key (#2542)
mail-dialog-new-template = + Nueva plantilla

# semantic i18n key (#2542)
mail-dialog-signatures-title = Firmas de correo

# semantic i18n key (#2542)
mail-dialog-new-signature = + Nueva firma

# semantic i18n key (#2542)
mail-dialog-rules-title = Reglas de correo

# semantic i18n key (#2542)
mail-dialog-new-rule = + Nueva regla

# semantic i18n key (#2542)
mail-dialog-automatic-replies-title = Respuestas automáticas

# semantic i18n key (#2542)
mail-dialog-send-automatic-replies = Enviar respuestas automáticas

# semantic i18n key (#2542)
mail-dialog-start-date = Fecha de inicio

# semantic i18n key (#2542)
mail-dialog-end-date = Fecha de finalización

# semantic i18n key (#2542)
mail-autoreply-error-date-invalid = Introduce una fecha de inicio y una fecha de fin válidas.

# semantic i18n key (#2542)
mail-autoreply-error-end-before-start = Elige una fecha de fin posterior a la fecha de inicio.

# semantic i18n key (#2542)
mail-autoreply-error-body = Escribe la respuesta que recibirán las personas.

# semantic i18n key (#2542)
mail-autoreply-saving = Guardando…

# semantic i18n key (#2542)
mail-autoreply-saved = Configuración de respuesta automática guardada.

# semantic i18n key (#2542)
mail-autoreply-save-failed = No se pudo guardar la respuesta automática. Inténtalo de nuevo.

# semantic i18n key (#2542)
mail-dialog-reply-only-org = Enviar solo a personas de mi organización

# semantic i18n key (#2542)
mail-dialog-add-account-title = Agregar cuenta de correo

# semantic i18n key (#2542)
mail-dialog-account-name = Nombre de la cuenta

# semantic i18n key (#2542)
mail-dialog-imap-server = Servidor IMAP

# semantic i18n key (#2542)
mail-dialog-imap-port = Puerto IMAP

# semantic i18n key (#2542)
mail-dialog-smtp-server = Servidor SMTP

# semantic i18n key (#2542)
mail-dialog-smtp-port = Puerto SMTP

# semantic i18n key (#2542)
mail-dialog-use-ssl-tls = Usar SSL/TLS

# semantic i18n key (#2542)
mail-dialog-add-account-action = Agregar cuenta

# semantic i18n key (#2542)
mail-dialog-schedule-send-title = Programar envío

# semantic i18n key (#2542)
mail-dialog-schedule-action = Programar

# semantic i18n key (#2542)
mail-manage-labels-title = Administrar etiquetas

# semantic i18n key (#2542)
mail-label-name = Nombre de la etiqueta

# semantic i18n key (#2542)
mail-label-color = Color

# semantic i18n key (#2542)
mail-new-signature-title = Nueva firma de correo electrónico

# semantic i18n key (#2542)
mail-signature-name = Nombre de la firma

# semantic i18n key (#2542)
mail-html-content = Contenido HTML

# semantic i18n key (#2542)
mail-new-rule-title = Nueva regla de correo

# semantic i18n key (#2542)
mail-rule-name = Nombre de la regla

# semantic i18n key (#2542)
mail-condition-sender-contains = Condición (el remitente contiene)

# semantic i18n key (#2542)
mail-action-star = Destacar

# semantic i18n key (#2542)
mail-new-template-title = Nueva plantilla de correo

# semantic i18n key (#2542)
mail-template-name = Nombre de la plantilla

# semantic i18n key (#2542)
mail-body-html = Cuerpo HTML

# semantic i18n key (#2542)
mail-placeholder-label-name = p. ej. Trabajo
mail-placeholder-signature-name = p. ej. Firma profesional
mail-placeholder-signature-content = Saludos cordiales,<br><b>Su nombre</b>

# semantic i18n key (#2542)
mail-placeholder-rule-name = p. ej. Archivar boletines
mail-placeholder-rule-condition = p. ej. newsletter
mail-placeholder-template-name = p. ej. Correo de bienvenida
mail-placeholder-template-subject = Asunto estándar de bienvenida
mail-placeholder-template-body = Hola {{name}}, ¡bienvenido a nuestra plataforma!
mail-placeholder-autoreply-subject = Asunto de la respuesta
mail-placeholder-autoreply-message = Su mensaje de respuesta automática...

# semantic i18n key (#2542)
mail-placeholder-search-emails = Buscar correos...
mail-placeholder-recipients = Destinatarios
mail-placeholder-carbon-copy = Copia
mail-placeholder-blind-carbon-copy = Copia oculta
mail-placeholder-subject = Asunto
mail-placeholder-compose-message = Escriba su mensaje...
mail-placeholder-account-name = Trabajo, Personal, etc.

# semantic i18n key (#2542)
mail-placeholder-imap-server = imap.ejemplo.com
mail-placeholder-smtp-server = smtp.ejemplo.com
mail-placeholder-username-or-email = usuario o correo
mail-placeholder-password = ••••••••

# -----------------------------------------------------------------------------
# #2328 — loading / empty / error state copy
# -----------------------------------------------------------------------------
mail-state-empty-title = Esta carpeta está vacía
mail-state-empty-desc = Los mensajes nuevos llegan aquí. Escribe uno si necesitas iniciar la conversación.
mail-state-empty-action = Escribir un mensaje
mail-state-loading = Cargando correos…
mail-templates-empty-title = Todavía no hay plantillas
mail-templates-empty-desc = Una plantilla guarda un asunto y un cuerpo que envías a menudo, para no reescribirlos.
mail-templates-empty-action = Crear una plantilla
mail-signatures-empty-title = Todavía no hay firmas
mail-signatures-empty-desc = Una firma se añade a los mensajes que envías. Indica nombre, cargo y contacto una sola vez.
mail-signatures-empty-action = Crear una firma
mail-rules-empty-title = Todavía no hay reglas
mail-rules-empty-desc = Una regla archiva, marca o elimina correos entrantes automáticamente, por ejemplo todo lo de un remitente.
mail-rules-empty-action = Crear una regla
mail-rules-error-title = No se pudieron cargar tus reglas
mail-rules-error-desc = No se pudo cargar la lista de reglas. Comprueba tu conexión e inténtalo de nuevo.
mail-rule-updating = Actualizando…
mail-rule-enabled = Regla activada
mail-rule-disabled = Regla desactivada
mail-rule-update-failed = No se pudo actualizar la regla. Inténtalo de nuevo.

mail-rule-name-required = Ponle un nombre a la regla.
mail-rule-sender-required = Escribe parte de la dirección del remitente, por ejemplo @empresa.com.
mail-rule-scope-hint = Solo se revisan los correos nuevos que llegan. Los mensajes que ya están en tu buzón no cambian.
mail-rule-effect = Los correos nuevos que coincidan se establecerán como: { $action }.
mail-rule-created = Regla «{ $name }» creada
mail-rule-create-failed = No se pudo crear la regla. Inténtalo de nuevo.

mail-recipient-suggestions = Recipient suggestions

# Compose attachment action (#3100)
mail-remove-attachment = Eliminar archivo adjunto

# Message list marker for a message that carries parts (#3075)
mail-has-attachment = Tiene adjuntos

# Chat SEND MAIL configuration and delivery notices (#3083)
mail-send-not-configured = El envío de correo no está configurado: faltan { $keys }. Añade la configuración del buzón en Ajustes › Correo.
mail-send-no-mailbox = No hay ninguna cuenta de correo conectada: añade tu cuenta en Ajustes › Correo para que los mensajes salgan de tu dirección y no del relé compartido del bot.
mail-send-mailbox-credential = El buzón { $account } no tiene credenciales utilizables: vuelve a conectarlo en Ajustes › Correo.
mail-send-delivery-failed = No se pudo entregar el correo: el servidor de correo no lo aceptó. Un administrador puede revisar el registro del servidor.
mail-send-disabled = El envío de correo no está disponible en esta compilación (la función de correo no está habilitada).

# Mailbox sync failure banner in the message list (#3206)
mail-sync-banner-title = No se pudo sincronizar el buzón
mail-sync-banner-last-sync = Última sincronización correcta:
mail-sync-banner-never = nunca
mail-sync-banner-retry = Reintentar
mail-sync-banner-stale = Se muestran los últimos mensajes descargados.

# Plain reason shown instead of the server's raw error text (#3230)
# The raw text stays in user_email_accounts.last_error and the log.
mail-sync-reason-auth = El servidor de correo rechazó el nombre de usuario o la contraseña.
mail-sync-reason-connect = No se pudo contactar con el servidor de correo.
mail-sync-reason-unknown = No se pudo sincronizar el buzón. Revisa la configuración de la cuenta.
mail-sync-badge-error = Error de sincronización

mail-send-sent = Correo enviado: { $id }

# Conversation view (#3232): one row per thread.
mail-thread-message-count = { $count } mensajes
mail-thread-unread-count = { $count } sin leer
mail-thread-senders-more = +{ $count } más
mail-thread-show-quoted = Mostrar texto citado
mail-thread-empty = No hay mensajes en esta conversación
mail-thread-mark-read = Marcar como leído
mail-thread-mark-unread = Marcar como no leído
mail-thread-star = Destacar
mail-thread-unstar = Quitar destacado
mail-thread-starred = Destacado
mail-thread-archive = Archivar
mail-thread-actions = Acciones de la conversación
mail-thread-signin-required = Inicia sesión para cambiar esta conversación
mail-thread-action-failed = No se pudo actualizar la conversación
mail-conversation-empty = Aún no hay conversaciones
mail-list-error-title = No se pudieron cargar los correos
mail-list-error-desc = Se produjo un error. Inténtalo de nuevo más tarde.
mail-thread-refresh = Actualizar conversación

# #3298 — un mensaje en cola dice cuánto lleva esperando y cuándo se reintenta.
mail-queue-title = Bandeja de salida — esperando envío
mail-queue-to = para { $recipients }
mail-queue-waiting = en cola hace { $age } · reintento en { $wait }
mail-queue-waiting-due = en cola hace { $age } · reintento ahora
mail-queue-attempts-none = aún no se intentó
mail-queue-attempts-one = 1 intento fallido
mail-queue-attempts-many = { $count } intentos fallidos
mail-queue-dead = no enviado — consulta el registro
mail-queue-dead-count = { $count } mensajes no se enviaron — consulta el registro
mail-queue-duration-seconds = { $count } s
mail-queue-duration-minutes = { $count } min
mail-queue-duration-hours = { $count } h
mail-queue-duration-days = { $count } d

# #3370/#3371 share notifications
email-share-invite-subject = { $sender } compartió un elemento contigo
email-share-invite-body = { $sender } te dio acceso de { $role } a un elemento compartido en General Bots.
email-share-invite-open = Abrir en General Bots

# #3487 — shared Send email action: Mail compose draft from an app record
mail-record-subject = Sobre { $label }
mail-record-context = En relación con { $label }
mail-record-draft-ready = Borrador listo en Mail: revísalo y envíalo cuando quieras. No se ha enviado nada.
mail-record-draft-waiting = Otro borrador está abierto. Termínalo o descártalo y elige Enviar correo de nuevo.
mail-record-draft-denied = No tienes permiso para enviar correo.
mail-record-no-recipient = Este registro no tiene dirección de correo.

# #3483 / #3484 — recipient chips, drafts and the signature designer
mail-recipient-source-xrm = Contacto
mail-recipient-source-recent = Reciente
mail-recipient-source-directory = Directorio
mail-recipient-scope = Sugerencias para { $account }
mail-recipient-invalid = { $address } no es una dirección de correo válida.
mail-recipient-domain-unknown = { $address } no es una dirección de correo completa y no hay un dominio de la organización configurado.
mail-recipient-duplicate = { $address } ya es un destinatario.
mail-recipient-count = { $count } destinatarios seleccionados
mail-recipient-added = { $count } direcciones añadidas
mail-recipient-pasted = { $count } direcciones pegadas
mail-recipient-removed = { $address } eliminado
mail-recipient-moved = { $address } movido a { $field }.
mail-recipient-move = Mover destinatario
mail-recipient-move-to = Mover a
mail-recipient-move-heading = Mover { $address } a…
mail-recipient-remove = Quitar { $address }
mail-recipient-required = Añade al menos un destinatario.
mail-recipient-fix-invalid = Corrige la dirección resaltada antes de enviar: { $address }
mail-compose-minimize = Minimizar
mail-attachment-inline = En línea
mail-attachment-unreadable = No se pudo leer { $name }. El mensaje no se envió: elimina este archivo adjunto o vuelve a seleccionar el archivo.
mail-attachment-unreadable-generic = No se pudo leer un archivo adjunto. El mensaje no se envió: elimínalo o vuelve a seleccionar el archivo.
mail-schedule-date-required = Selecciona una fecha y hora
mail-schedule-datetime-invalid = Selecciona una fecha y hora válidas
mail-schedule-future-required = Elige una fecha y hora futuras
mail-schedule-unavailable = La programación no está disponible. El mensaje permanece en Borradores.
mail-schedule-created = Programado para { $when }
mail-draft-kept = Borrador guardado en este dispositivo
mail-draft-restored = Borrador restaurado

mail-compose-discard-title = ¿Descartar este borrador?
mail-compose-discard-message = Se cerrará el editor y se eliminarán los destinatarios, el asunto, el texto y los archivos adjuntos sin enviar, incluida la copia guardada en este dispositivo.
mail-compose-discard-confirm = Descartar borrador
mail-compose-discard-cancel = Seguir editando
mail-draft-unsent = Hay un borrador sin enviar disponible.
mail-draft-restore-action = Restaurar borrador
mail-draft-replace-title = ¿Reemplazar la respuesta que estás escribiendo?
mail-draft-replace-message = ¿Restaurar “{ $subject }”? Reemplaza el destinatario, el asunto y el texto de este editor. Tu respuesta se mantiene si sigues escribiendo.
mail-draft-replace-confirm = Reemplazar con el borrador
mail-draft-replace-cancel = Seguir escribiendo la respuesta
mail-draft-attachment-missing = Vuelve a adjuntar { $name }: era demasiado grande.
mail-draft-local-failed = El borrador solo se queda en esta ventana: el almacenamiento del navegador está lleno.
mail-signature-editor-title = Editor de firma
mail-signature-content = Contenido
mail-signature-layout = Diseño
mail-signature-layout-stacked = Apilado
mail-signature-layout-inline = Lado a lado
mail-signature-display-name = Nombre mostrado
mail-signature-role = Puesto
mail-signature-email = Correo
mail-signature-phone = Teléfono
mail-signature-links = Enlaces
mail-signature-add-link = Añadir enlace
mail-signature-link-label = Texto del enlace
mail-signature-link-url = Dirección del enlace
mail-signature-link-placeholder = https://
mail-signature-remove-link = Quitar enlace
mail-signature-logo = Logotipo (SVG)
mail-signature-logo-alt = Descripción del logotipo
mail-signature-remove-logo = Quitar logotipo
mail-signature-scope = Uso y apariencia
mail-signature-accent = Color de acento
mail-signature-background = Color de fondo
mail-signature-accounts = Usar con cuentas
mail-signature-use-new = Mensajes nuevos
mail-signature-use-replies = Respuestas
mail-signature-preview-desktop = Escritorio
mail-signature-preview-narrow = Estrecho
mail-signature-preview-plain = Texto sin formato
mail-signature-preview-dark = Modo oscuro
mail-signature-preview-placeholder = La vista previa usa valores de ejemplo; los marcadores nunca se guardan.
mail-signature-saved = Firma guardada
mail-signature-name-required = Dale un nombre a la firma.
mail-signature-load-failed = No se pudo cargar la firma.
mail-signature-none = No hay una firma predeterminada configurada. Elige una firma predeterminada en Firmas y vuelve a insertarla.
mail-signature-insert = Insertar firma
mail-signature-default = Predeterminada
mail-signature-preview = Vista previa de la firma
mail-signature-rendering = Generando la imagen…
mail-signature-logo-ready = Logotipo comprobado y listo.
mail-signature-save-failed = La firma no se guardó.
signature-source-empty = El logotipo está vacío.
signature-source-too-large = El logotipo es demasiado grande.
signature-source-active-content = El logotipo contiene contenido activo y fue rechazado.
signature-source-external-resource = El logotipo intenta cargar un recurso externo y fue rechazado.
signature-source-dimensions = Las dimensiones del logotipo son demasiado grandes.
signature-source-not-svg = Elige un logotipo SVG.
signature-design-invalid = El diseño de la firma no es válido.
signature-design-invalid-link = Un enlace debe empezar por https://, mailto: o tel:.
signature-design-too-long = Una línea de la firma es demasiado larga.
signature-design-required = Añade contenido a la firma.
signature-image-invalid = La imagen de la firma no es válida.
signature-image-missing = Falta la imagen de la firma.
signature-image-too-large = La imagen de la firma es demasiado grande.
signature-image-not-jpeg = La imagen de la firma debe ser JPEG.
signature-image-dimensions = Las dimensiones de la imagen de la firma están fuera de rango.
signature-image-encode-failed = No se pudo codificar la imagen de la firma.
signature-image-content-id = La referencia de la imagen de la firma no es válida.

# #3485 tone review, #3486 thread context, #3468/#3469 tracking privacy

mail-tone-label = Tono
mail-tone-neutral = Neutro
mail-tone-warm = Cálido
mail-tone-concise = Conciso
mail-tone-formal = Formal
mail-tone-firm = Firme
mail-tone-review = Revisar reescritura
mail-tone-hint = Nada cambia hasta que lo apliques.
mail-tone-review-title = Revisar la reescritura
mail-tone-review-note = Las citas, enlaces, direcciones, valores y tu firma permanecen igual.
mail-tone-before = Antes
mail-tone-after = Después
mail-tone-protected = Protegido y sin cambios.
mail-tone-discard = Descartar
mail-tone-undo = Deshacer última aplicación
mail-tone-apply = Aplicar
mail-tone-sensitive-confirm = Este borrador puede contener material sensible. Acepto enviarlo al proveedor de IA para esta reescritura.
mail-tone-continue = Continuar
mail-tone-working = Preparando la comparación…
mail-tone-sensitive = Este borrador puede contener material sensible. Confirma antes de enviarlo al proveedor de IA.
mail-tone-sensitive-required = Marca la confirmación para continuar.
mail-tone-disabled = Las ediciones de tono están desactivadas en esta organización.
mail-tone-offline = No se pudo preparar la reescritura. El borrador no cambió; inténtalo de nuevo.
mail-tone-empty = No había nada que reescribir.
mail-tone-protected-list = Sin cambios: 
mail-tone-protected-none = Nada necesitó protección en este borrador.
mail-tone-source-ai = Escrito por el asistente de IA — revisa antes de aplicar.
mail-tone-source-offline = Creado a partir de tu texto sin proveedor de IA.
mail-tone-unchanged = La reescritura es idéntica al borrador.
mail-tone-changed = El borrador cambió durante la preparación. Se conserva el texto más nuevo — repite la comparación.
mail-tone-compare-again = Comparar de nuevo
mail-tone-applied = Reescritura aplicada. Aún puedes deshacerla.
mail-tone-undone = Se restauró el texto anterior.
mail-tone-discarded = Reescritura descartada. El borrador no cambió.
mail-track-opens-optional = Seguir posibles aperturas (opcional)
mail-tracking-disclosure = Entiendo que la carga de una imagen es solo una estimación y puede bloquearse.
mail-notify-opens = Avisarme de una posible apertura
mail-possible-open-title = Posible apertura
mail-possible-open-body = Un mensaje enviado puede haberse abierto. Abre Sent para revisarlo.
mail-tracking-empty-title = Ningún mensaje seguido
mail-tracking-empty-desc = El seguimiento es opcional y está desactivado. Actívalo para un mensaje en el compositor.
mail-tracking-disclaimer = La carga de una imagen no prueba que alguien leyera el mensaje. Son estimaciones.
mail-tracking-none = Sin actividad
mail-tracking-one = Posible apertura
mail-tracking-many = { $count } posibles aperturas
mail-tracking-unknown = Actividad — desconocida
mail-tracking-uncertain = incierto
mail-tracking-estimated = estimado
mail-tracking-revoked = revocado
mail-tracking-last = Última actividad: { $date }
mail-tracking-estimated-opens = posibles aperturas (estimación)
mail-tracking-unknown-short = Desconocido
mail-tracking-no-eligible = Ninguna solicitud pudo atribuirse a una persona.
mail-tracking-revoke = Revocar seguimiento
mail-tracking-revoked-note = El seguimiento fue revocado. Las solicitudes posteriores se ignoran.
mail-tracking-detail-meta = Actividad de envío de este mensaje
mail-tracking-sent = Enviado
mail-tracking-to = Para
mail-tracking-expires = El token expira
mail-tracking-breakdown = Cargas brutas: { $raw } · no atribuidas: { $unknown }
mail-tracking-delete = Eliminar datos de seguimiento
mail-tracking-back = Volver a Sent
mail-sent-summary-possible = { $count } posibles aperturas (estimación)
mail-sent-summary-unknown = { $count } con actividad no atribuida
mail-sent-summary-details = Ver actividad de Sent
mail-tracking-deleted = Datos de seguimiento eliminados
mail-tracking-deleted-desc = Este mensaje ya no informa aperturas.
mail-tracking-revoke-failed = No se pudo revocar el seguimiento.
mail-tracking-delete-failed = No se pudieron eliminar los datos de seguimiento.
mail-assist-title = Preguntar sobre esta conversación
mail-assist-scope-note = Solo se leen los mensajes marcados; Cco y seguimiento quedan fuera.
mail-assist-intent = Intención
mail-assist-intent-placeholder = ¿Qué quieres saber o redactar?
mail-assist-reference = Referencia
mail-assist-scope = Mensajes en el alcance
mail-assist-mode-ask = Preguntar sobre la conversación
mail-assist-mode-summarize = Resumir
mail-assist-mode-commitments = Buscar compromisos
mail-assist-mode-draft = Redactar respuesta
mail-assist-ai = Escrito por el asistente de IA — revisa antes de usarlo.
mail-assist-offline = Creado a partir del texto seleccionado sin proveedor de IA.
mail-assist-use-draft = Usar como borrador de respuesta
mail-assist-disclaimer = El texto de IA puede equivocarse. Verifica hechos, nombres, fechas y adjuntos antes de enviar.
mail-assist-failed = El asistente no pudo responder. Inténtalo de nuevo.
mail-smart-reply-title = Respuestas inteligentes
mail-smart-reply-preparing = Preparando sugerencias…
mail-smart-reply-unavailable = Sugerencias no disponibles. Escribe una respuesta o inténtalo de nuevo.
mail-smart-reply-templates = Plantillas de respuesta
mail-smart-reply-question-1 = Sí — puedo ayudar con eso.
mail-smart-reply-question-2 = Necesito un detalle más para responder con precisión. ¿Puedes aclararlo?
mail-smart-reply-question-3 = Voy a comprobar los datos y responder con la información exacta.
mail-smart-reply-scheduling-1 = El horario propuesto me viene bien.
mail-smart-reply-scheduling-2 = No puedo en ese horario. ¿Podemos elegir otro?
mail-smart-reply-scheduling-3 = Por favor, confirma el horario que te viene bien.
mail-smart-reply-thanks-1 = De nada.
mail-smart-reply-thanks-2 = Me alegra que haya ayudado.
mail-smart-reply-thanks-3 = Gracias por la actualización.
mail-smart-reply-data-1 = Puedo enviar el elemento solicitado.
mail-smart-reply-data-2 = Voy a comprobar lo que tengo y compartirlo.
mail-smart-reply-data-3 = ¿Qué elemento necesitas? Quiero enviar el correcto.
mail-smart-reply-stale = El mensaje cambió. Elige una respuesta de nuevo.
mail-smart-reply-ready = Respuesta para { $name } lista para revisar
mail-followup-title = Crear desde esta conversación
mail-followup-status = Preparado — aún no creado
mail-followup-destination = Destino
mail-followup-permissions = Permisos
mail-followup-time = Horarios
mail-followup-attachments = Contenido adjunto
mail-followup-open = Abrir destino
mail-followup-no-attachments = Ningún adjunto seleccionado.
mail-followup-retry = La acción ya existía; se muestra la misma, sin duplicarla.
mail-followup-default-title = Seguimiento de una conversación
mail-followup-failed = No se pudo preparar el seguimiento. Inténtalo de nuevo.
mail-followup-task = Tarea
mail-followup-calendar = Invitación de calendario
mail-followup-meet = Seguimiento en Meet
mail-followup-drive = Copia en Drive
mail-related-title = Registros relacionados
mail-related-note = Solo lo que esta conversación ya muestra — Cco y seguimiento siguen privados.
mail-related-none = Ningún registro vinculado. Busca abajo para conectar esta conversación.
mail-related-unlink = Desvincular
mail-related-contact = Contacto
mail-related-account = Cuenta
mail-related-opportunity = Oportunidad
mail-related-ticket = Ticket
mail-related-search-placeholder = Buscar en este workspace
mail-related-hint = Elige un tipo y busca en el workspace.
mail-related-no-match = Ningún registro coincide en este workspace.
mail-related-link = Vincular
mail-related-audit = Historial de vínculos
mail-related-link-failed = No se pudo vincular el registro.
mail-related-unlink-failed = No se pudo desvincular el registro.
mail-related-search-failed = Búsqueda no disponible.

# Mail inbox, folders, triage and reading pane (#3466 / #3481 / #3482 / #3502)
mail-account-all = Todos los buzones
mail-account-label = Buzón
mail-account-setup-hint = Usa la dirección del buzón y los nombres de los servidores de entrada y salida de tu proveedor. Nada se guarda hasta probar la conexión.
mail-accounts = Cuentas
mail-add-account = Añadir cuenta

# First-run sender/setup failures (#3831) — no server field names here.
mail-setup-missing-sender = Añade una cuenta de correo para enviar este mensaje. No se envió nada.
mail-setup-missing-sender-detail = Tu mensaje sigue abierto. Después de configurar la cuenta, revísalo y pulsa Enviar.
mail-setup-auth-expired = Tu sesión de correo ha caducado o fue rechazada. No se envió nada.
mail-setup-auth-expired-detail = Vuelve a iniciar sesión en la cuenta y reintenta el envío. Tu mensaje sigue abierto.
mail-setup-permission = Esta cuenta no tiene permiso para enviar correo. No se envió nada.
mail-setup-permission-detail = Usa otro remitente o pide permiso a un administrador y vuelve a intentarlo.
mail-setup-load-failed = No se pudieron cargar tus cuentas de correo. No se envió nada.
mail-setup-load-failed-detail = Comprueba tu conexión y vuelve a intentarlo.
mail-setup-unreachable = No se pudo contactar con el servidor de correo. No se envió nada.
mail-setup-unreachable-detail = Comprueba tu conexión y la configuración del servidor de la cuenta, y vuelve a intentarlo.
mail-setup-choose-account = Elige una cuenta para enviar este mensaje. No se envió nada.
mail-setup-choose-account-detail = Selecciona una de tus cuentas de correo y pulsa Enviar de nuevo.
mail-setup-choose-account-action = Elegir cuenta
mail-setup-loading = Cargando tus cuentas de correo…
mail-setup-unknown = El correo no pudo enviar este mensaje. No se envió nada.
mail-setup-unknown-detail = Vuelve a intentarlo. Si sigue ocurriendo, comprueba la configuración de la cuenta.
mail-apply = Aplicar
mail-archive-denied = Tu sesión caducó. Inicia sesión de nuevo para archivar correo.
mail-archive-done = Archivado. { $count } conversaciones movidas.
mail-archive-error = No se pudo completar el archivo. Tus mensajes no han cambiado.
mail-archive-none-selected = Selecciona primero una conversación.
mail-archive-nothing = No se archivó nada: la selección ya no está en este buzón.
mail-archive-offline = Estás sin conexión. No se archivó nada.
mail-archive-partial = Archivadas { $done } de { $total }; { $failed } ya no estaban disponibles.
mail-archive-selection = Archivar selección
mail-archive-single = Archivar mensaje
mail-archive-thread = Archivar conversación
mail-archive-undo = Deshacer
mail-archive-undo-progress = Restaurando…
mail-archive-undone = Restaurados { $count } mensajes en sus carpetas.
mail-categories = Categorías
mail-categories-empty = Aún no hay categorías. Crea una para agrupar correo sin moverlo.
mail-categorize = Categorizar…
mail-categorize-apply = Aplicar
mail-categorize-done = Categorías actualizadas.
mail-categorize-none = No cambió nada.
mail-categorize-remove = Quitar
mail-categorize-title = Aplicar o quitar categorías
mail-category-active = Filtro de categoría: { $names }
mail-category-clear = Quitar filtro
mail-category-create = Nueva categoría
mail-category-empty-title = Ningún mensaje tiene esta categoría
mail-category-empty-desc = Aplica la categoría a un mensaje o elige otra en la navegación.
mail-chat-access-denied = Ya no tienes acceso a esta conversación.
mail-chat-ask = Preguntar al Chat
mail-chat-checking = Comprobando acceso…
mail-chat-context-prefix = Contexto: correo { $label }
mail-chat-default-question = Redacta una respuesta cordial a este mensaje.
mail-chat-folder = Carpeta
mail-chat-from-line = De { $sender } · { $count } mensajes en esta conversación
mail-chat-includes = Qué se añadirá
mail-chat-insert = Añadir al borrador de respuesta
mail-chat-inserted = Añadido al borrador de respuesta. Revísalo y envíalo cuando quieras.
mail-chat-messages = Mensajes en la conversación: { $count }
mail-chat-opening = Abriendo la conversación…
mail-chat-question = Tu pregunta
mail-chat-question-prefix = Pregunta: { $question }
mail-chat-question-required = Escribe una pregunta primero.
mail-chat-reference = Mensaje: { $subject }
mail-chat-remove-context = Quitar contexto
mail-chat-review = Revisa el contexto y añádelo al borrador del chat.
mail-chat-review-empty = Prepara una respuesta en Chat primero y revísala aquí.
mail-chat-review-ready = Hay una respuesta lista. Revísala antes de añadirla al borrador.
mail-chat-review-stale = El borrador cambió mientras se preparaba la respuesta. Revisa la sugerencia de nuevo.
mail-chat-sender = De: { $sender }
mail-chat-type-mail = correo
mail-chat-unavailable = El chat no está disponible ahora. Abre Chat e inténtalo de nuevo.
mail-clear-selection = Limpiar selección
mail-collapse-all = Contraer todo
mail-conversation-timeline = Cronología de la conversación
mail-count-messages = { $count } conversaciones
mail-count-one = 1 conversación
mail-density-comfortable = Cómoda
mail-density-compact = Compacta
mail-density-toggle = Vista compacta
mail-draft-reply-chat = Redactar respuesta a este mensaje
mail-reply-target-required = Elige un mensaje al que responder.
mail-empty-setup-action = Añadir un buzón
mail-empty-setup-desc = El correo necesita un buzón del que leer. Añade tu dirección y los servidores del proveedor; la conexión se prueba antes de guardarla.
mail-empty-setup-title = Conecta tu primer buzón
mail-expand-all = Expandir todo
mail-filter-attachment = Con adjunto
mail-filter-date = Desde
mail-filter-from = De
mail-filter-unread = Sin leer
mail-folder-actions = Acciones de carpeta
mail-folder-created = Carpeta creada en este buzón.
mail-folder-local-only = Las carpetas son locales a este buzón; el proveedor no cambia.
mail-folder-name = Nombre de carpeta
mail-folder-name-required = Escribe un nombre de carpeta.
mail-folder-new = Nueva carpeta
mail-folder-pin = Fijar carpeta
mail-folder-remove = Quitar carpeta
mail-folder-remove-confirm = ¿Quitar “{ $name }”? Sus mensajes van a la Papelera.
mail-folder-removed = Carpeta quitada; sus mensajes fueron a la Papelera.
mail-folder-rename = Renombrar carpeta
mail-folder-renamed = Carpeta renombrada en este buzón.
mail-folder-unpin = Dejar de fijar
mail-folder-unread-count = { $count } sin leer
mail-folders-aria = Buzones
mail-folders-title = Tus carpetas
mail-list-empty-search-desc = Quita un filtro o prueba otro remitente, fecha o adjunto.
mail-list-empty-search-title = Ningún mensaje coincide
mail-move-done = { $count } conversaciones movidas a { $folder }.
mail-move-no-match = Ninguna carpeta coincide.
mail-move-none = No se movió nada.
mail-move-one-account = Selecciona mensajes de un buzón a la vez.
mail-move-search = Buscar carpetas
mail-move-title = Mover a la carpeta
mail-move-to = Mover a…
mail-offline-desc = Mostrando los mensajes ya descargados. Enviar y archivar necesitan conexión.
mail-online-resumed = De nuevo en línea.
mail-rail-collapse = Contraer buzones
mail-rail-expand = Expandir buzones
mail-rail-toggle = Mostrar u ocultar los buzones
mail-reading-pane-hide = Ocultar panel de lectura
mail-reading-pane-show = Mostrar panel de lectura
mail-refresh = Actualizar
mail-shortcut-archive = Archivar conversación
mail-forwarded-message = Mensaje reenviado
mail-forward-from = De: { $value }
mail-forward-date = Fecha: { $value }
mail-forward-subject = Asunto: { $value }
mail-forward-empty = El mensaje original no tiene cuerpo de texto.
mail-forward-attachments = Adjuntos: { $value }
mail-forward-load-failed = No se pudo cargar el mensaje original, así que no se reenvió.
mail-forward-attachments-unnamed = Adjuntos: incluidos (nombres de archivo no disponibles)
mail-shortcut-compose = Nuevo mensaje
mail-shortcut-disabled-hint = Los atajos se pausan mientras escribes en un campo.
mail-shortcut-forward = Reenviar
mail-shortcut-help = Mostrar esta guía
mail-shortcut-next = Conversación siguiente
mail-shortcut-open-conv = Abrir conversación
mail-shortcut-previous = Conversación anterior
mail-shortcut-reply = Responder
mail-shortcut-reply-all = Responder a todos
mail-shortcut-search = Buscar
mail-shortcut-undo = Deshacer archivo
mail-shortcuts-title = Atajos de teclado
mail-thread-forward = Reenviar
mail-thread-more = Más
mail-thread-select = Seleccionar { $subject }
mail-undo-expired = El plazo para deshacer ha terminado.
mail-tracking-prefs = Ajustes de notificaciones
mail-tracking-mute = Silenciar avisos de posible apertura durante 24 horas
mail-tracking-quiet = Horas de silencio
mail-tracking-quiet-from = desde
mail-tracking-quiet-to = hasta
mail-tracking-prefs-save = Guardar ajustes de notificaciones
mail-tracking-prefs-saved = Ajustes de notificaciones guardados.
mail-tracking-prefs-failed = No se guardaron los ajustes de notificaciones.
mail-count-selected = { $count } seleccionados
mail-search-results = { $count } resultados para “{ $query }”
mail-search-load-more = Cargar más
mail-search-loaded = { $count } cargados para “{ $query }”
mail-search-loaded-count = { $count } cargados

# #3675 — Mail compose toolbar commands (mail keeps its own namespace).
mail-command-attach = Adjuntar archivo
mail-command-bold = Negrita
mail-command-italic = Cursiva
mail-command-underline = Subrayado
mail-command-bulleted-list = Lista con viñetas
mail-command-numbered-list = Lista numerada
mail-command-insert-link = Insertar enlace
mail-command-insert-image = Insertar imagen
mail-command-insert-template = Insertar plantilla
mail-command-insert-signature = Insertar firma
mail-placeholder-email = tu@ejemplo.com
mail-refresh-unavailable = No se pudieron actualizar los correos. Inténtalo de nuevo.

mail-followup-review = Revisar antes de crear
mail-followup-review-hint = Preparado desde la conversación de correo “{title}”. Nada se crea hasta que confirmes.
mail-followup-prefill = Prellenado para revisión
mail-followup-thread = Conversación de correo
mail-followup-opened = Abierto en {app} para revisión — aún no creado.
mail-followup-confirm-copy = Confirmar copia
mail-followup-drive-saving = Guardando copia en Drive...
mail-followup-drive-created = Copia guardada en Drive.
mail-followup-destination-task = Tareas — nueva tarea
mail-followup-destination-calendar = Calendario — nuevo evento
mail-followup-destination-meet = Meet — nueva sala de reunión
mail-followup-destination-drive = Drive — copia desde el correo
mail-followup-permission-task = Crea una tarea visible para el espacio de trabajo y sus responsables.
mail-followup-permission-calendar = Crea un evento en tu calendario; los invitados necesitan invitación.
mail-followup-permission-meet = Crea una sala de reunión en este espacio; las entradas usan tu cuenta.
mail-followup-permission-drive = Copia el contenido seleccionado en tu espacio de Drive.
mail-followup-prefill-task = Título y fecha de vencimiento (si se indican) con la referencia de la conversación; nada se guarda hasta Crear tarea.
mail-followup-prefill-calendar = Título y hora de inicio/fin con la referencia de la conversación; nada se guarda hasta Guardar.
mail-followup-prefill-meet = Título y descripción con la referencia de la conversación; nada se crea hasta Crear y unirse.
mail-followup-prefill-drive = Copia en Drive con la referencia de la conversación y archivos adjuntos; nada se guarda hasta Confirmar copia.
mail-download-attachment = Descargar archivo adjunto
mail-sent-success = Correo enviado
mail-sent-local-demo = Guardado en Enviados del buzón de demostración local. No se envió ningún mensaje externo.
mail-label-created = Etiqueta creada
mail-template-saved = Plantilla guardada
mail-rule-delete-confirm = ¿Eliminar esta regla?
mail-rule-deleted = Regla eliminada
mail-rule-delete-failed = No se pudo eliminar la regla. Vuelve a intentarlo.

# #3680 work item / narrow / review strings
mail-followup-from-email = Seguimiento del correo
mail-followup-participants = Participantes
mail-followup-participants-empty = No hay participantes seleccionados.
mail-rail-resize-label = Cambiar tamaño de la barra de buzones
mail-rail-resize-hint = Arrastra o usa las teclas de flecha para cambiar el tamaño de la barra de buzones
mail-draft-minimized-label = Borrador minimizado: {subject}
