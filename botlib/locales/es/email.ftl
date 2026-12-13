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
