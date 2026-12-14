# =============================================================================
# General Bots - Admin Translations (English)
# =============================================================================
# Administrative interface translations for the GB Admin Panel
# =============================================================================

# -----------------------------------------------------------------------------
# Admin Navigation & Dashboard
# -----------------------------------------------------------------------------
admin-title = Administración
admin-dashboard = Panel de Administración
admin-overview = Resumen
admin-welcome = Bienvenido al Panel de Administración

admin-nav-dashboard = Panel
admin-nav-users = Usuarios
admin-nav-bots = Bots
admin-nav-tenants = Inquilinos
admin-nav-settings = Configuración
admin-nav-logs = Registros
admin-nav-analytics = Analíticas
admin-nav-security = Seguridad
admin-nav-integrations = Integraciones
admin-nav-billing = Facturación
admin-nav-support = Soporte
admin-nav-groups = Grupos
admin-nav-dns = DNS
admin-nav-system = Sistema

# -----------------------------------------------------------------------------
# Admin Quick Actions
# -----------------------------------------------------------------------------
admin-quick-actions = Acciones Rápidas
admin-create-user = Crear Usuario
admin-create-group = Crear Grupo
admin-register-dns = Registrar DNS
admin-recent-activity = Actividad Reciente
admin-system-health = Salud del Sistema

# -----------------------------------------------------------------------------
# User Management
# -----------------------------------------------------------------------------
admin-users-title = Gestión de Usuarios
admin-users-list = Lista de Usuarios
admin-users-add = Agregar Usuario
admin-users-edit = Editar Usuario
admin-users-delete = Eliminar Usuario
admin-users-search = Buscar usuarios...
admin-users-filter = Filtrar Usuarios
admin-users-export = Exportar Usuarios
admin-users-import = Importar Usuarios
admin-users-total = Total de Usuarios
admin-users-active = Usuarios Activos
admin-users-inactive = Usuarios Inactivos
admin-users-suspended = Usuarios Suspendidos
admin-users-pending = Verificación Pendiente
admin-users-last-login = Último Acceso
admin-users-created = Creado
admin-users-role = Rol
admin-users-status = Estado
admin-users-actions = Acciones
admin-users-no-users = No se encontraron usuarios
admin-users-confirm-delete = ¿Estás seguro de que deseas eliminar este usuario?
admin-users-deleted = Usuario eliminado exitosamente
admin-users-saved = Usuario guardado exitosamente
admin-users-invite = Invitar Usuario
admin-users-invite-sent = Invitación enviada exitosamente
admin-users-bulk-actions = Acciones Masivas
admin-users-select-all = Seleccionar Todo
admin-users-deselect-all = Deseleccionar Todo

# User Details
admin-user-details = Detalles del Usuario
admin-user-profile = Perfil
admin-user-email = Correo Electrónico
admin-user-name = Nombre
admin-user-phone = Teléfono
admin-user-avatar = Avatar
admin-user-timezone = Zona Horaria
admin-user-language = Idioma
admin-user-role-admin = Administrador
admin-user-role-manager = Gerente
admin-user-role-user = Usuario
admin-user-role-viewer = Visualizador
admin-user-status-active = Activo
admin-user-status-inactive = Inactivo
admin-user-status-suspended = Suspendido
admin-user-status-pending = Pendiente
admin-user-permissions = Permisos
admin-user-activity = Registro de Actividad
admin-user-sessions = Sesiones Activas
admin-user-terminate-session = Terminar Sesión
admin-user-terminate-all = Terminar Todas las Sesiones
admin-user-reset-password = Restablecer Contraseña
admin-user-force-logout = Forzar Cierre de Sesión
admin-user-enable-2fa = Habilitar 2FA
admin-user-disable-2fa = Deshabilitar 2FA

# -----------------------------------------------------------------------------
# Group Management
# -----------------------------------------------------------------------------
admin-groups-title = Gestión de Grupos
admin-groups-subtitle = Administra grupos, miembros y permisos
admin-groups-list = Lista de Grupos
admin-groups-add = Agregar Grupo
admin-groups-create = Crear Grupo
admin-groups-edit = Editar Grupo
admin-groups-delete = Eliminar Grupo
admin-groups-search = Buscar grupos...
admin-groups-filter = Filtrar Grupos
admin-groups-total = Total de Grupos
admin-groups-active = Grupos Activos
admin-groups-no-groups = No se encontraron grupos
admin-groups-confirm-delete = ¿Estás seguro de que deseas eliminar este grupo?
admin-groups-deleted = Grupo eliminado exitosamente
admin-groups-saved = Grupo guardado exitosamente
admin-groups-created = Grupo creado exitosamente
admin-groups-loading = Cargando grupos...

# Group Details
admin-group-details = Detalles del Grupo
admin-group-name = Nombre del Grupo
admin-group-description = Descripción
admin-group-visibility = Visibilidad
admin-group-visibility-public = Público
admin-group-visibility-private = Privado
admin-group-visibility-hidden = Oculto
admin-group-join-policy = Política de Unión
admin-group-join-invite = Solo por Invitación
admin-group-join-request = Solicitar Unirse
admin-group-join-open = Abierto
admin-group-members = Miembros
admin-group-member-count = { $count ->
    [one] { $count } member
   *[other] { $count } members
}
admin-group-add-member = Agregar Miembro
admin-group-remove-member = Eliminar Miembro
admin-group-permissions = Permisos
admin-group-settings = Configuración
admin-group-analytics = Analíticas
admin-group-overview = Resumen

# Group View Modes
admin-groups-view-grid = Vista de Cuadrícula
admin-groups-view-list = Vista de Lista
admin-groups-all-visibility = Toda Visibilidad

# -----------------------------------------------------------------------------
# DNS Management
# -----------------------------------------------------------------------------
admin-dns-title = Gestión de DNS
admin-dns-subtitle = Registra y administra nombres de host DNS para tus bots
admin-dns-register = Registrar Nombre de Host
admin-dns-registered = Nombres de Host Registrados
admin-dns-search = Buscar nombres de host...
admin-dns-refresh = Actualizar
admin-dns-loading = Cargando registros DNS...
admin-dns-no-records = No se encontraron registros DNS
admin-dns-confirm-delete = ¿Estás seguro de que deseas eliminar este nombre de host?
admin-dns-deleted = Nombre de host eliminado exitosamente
admin-dns-saved = Registro DNS guardado exitosamente
admin-dns-created = Nombre de host registrado exitosamente

# DNS Form Fields
admin-dns-hostname = Nombre de Host
admin-dns-hostname-placeholder = mibot.ejemplo.com
admin-dns-hostname-help = Ingresa el nombre de dominio completo que deseas registrar
admin-dns-record-type = Tipo de Registro
admin-dns-record-type-a = A (IPv4)
admin-dns-record-type-aaaa = AAAA (IPv6)
admin-dns-record-type-cname = CNAME
admin-dns-ttl = TTL (segundos)
admin-dns-ttl-5min = 5 minutos (300)
admin-dns-ttl-1hour = 1 hora (3600)
admin-dns-ttl-1day = 1 día (86400)
admin-dns-target = Destino/Dirección IP
admin-dns-target-placeholder-ipv4 = 192.168.1.1
admin-dns-target-placeholder-ipv6 = 2001:db8::1
admin-dns-target-placeholder-cname = destino.ejemplo.com
admin-dns-target-help-a = Ingresa la dirección IPv4 a la que apuntar
admin-dns-target-help-aaaa = Ingresa la dirección IPv6 a la que apuntar
admin-dns-target-help-cname = Ingresa el nombre de dominio destino
admin-dns-auto-ssl = Aprovisionar certificado SSL automáticamente

# DNS Table Headers
admin-dns-col-hostname = Nombre de Host
admin-dns-col-type = Tipo
admin-dns-col-target = Destino
admin-dns-col-ttl = TTL
admin-dns-col-ssl = SSL
admin-dns-col-status = Estado
admin-dns-col-actions = Acciones

# DNS Status
admin-dns-status-active = Activo
admin-dns-status-pending = Pendiente
admin-dns-status-error = Error
admin-dns-ssl-enabled = SSL Habilitado
admin-dns-ssl-disabled = Sin SSL
admin-dns-ssl-pending = SSL Pendiente

# DNS Info Cards
admin-dns-help-title = Ayuda de Configuración DNS
admin-dns-help-a-record = Registro A
admin-dns-help-a-record-desc = Mapea un nombre de dominio a una dirección IPv4. Úsalo para apuntar tu nombre de host directamente a una IP de servidor.
admin-dns-help-aaaa-record = Registro AAAA
admin-dns-help-aaaa-record-desc = Mapea un nombre de dominio a una dirección IPv6. Similar al registro A pero para conectividad IPv6.
admin-dns-help-cname-record = Registro CNAME
admin-dns-help-cname-record-desc = Crea un alias de un dominio a otro. Útil para apuntar subdominios a tu dominio principal.
admin-dns-help-ssl = SSL/TLS
admin-dns-help-ssl-desc = Aprovisiona automáticamente certificados Let's Encrypt para conexiones HTTPS seguras.

# DNS Edit/Remove Modals
admin-dns-edit-title = Editar Registro DNS
admin-dns-remove-title = Eliminar Nombre de Host
admin-dns-remove-warning = Esto eliminará el registro DNS y cualquier certificado SSL asociado. El nombre de host ya no resolverá.

# -----------------------------------------------------------------------------
# Bot Management
# -----------------------------------------------------------------------------
admin-bots-title = Gestión de Bots
admin-bots-list = Lista de Bots
admin-bots-add = Agregar Bot
admin-bots-edit = Editar Bot
admin-bots-delete = Eliminar Bot
admin-bots-search = Buscar bots...
admin-bots-filter = Filtrar Bots
admin-bots-total = Total de Bots
admin-bots-active = Bots Activos
admin-bots-inactive = Bots Inactivos
admin-bots-draft = Bots en Borrador
admin-bots-published = Bots Publicados
admin-bots-no-bots = No se encontraron bots
admin-bots-confirm-delete = ¿Estás seguro de que deseas eliminar este bot?
admin-bots-deleted = Bot eliminado exitosamente
admin-bots-saved = Bot guardado exitosamente
admin-bots-duplicate = Duplicar Bot
admin-bots-export = Exportar Bot
admin-bots-import = Importar Bot
admin-bots-publish = Publicar
admin-bots-unpublish = Despublicar
admin-bots-test = Probar Bot
admin-bots-logs = Registros del Bot
admin-bots-analytics = Analíticas del Bot
admin-bots-conversations = Conversaciones
admin-bots-templates = Plantillas
admin-bots-dialogs = Diálogos
admin-bots-knowledge-base = Base de Conocimiento

# Bot Details
admin-bot-details = Detalles del Bot
admin-bot-name = Nombre del Bot
admin-bot-description = Descripción
admin-bot-avatar = Avatar del Bot
admin-bot-language = Idioma
admin-bot-timezone = Zona Horaria
admin-bot-greeting = Mensaje de Saludo
admin-bot-fallback = Mensaje de Respaldo
admin-bot-channels = Canales
admin-bot-channel-web = Chat Web
admin-bot-channel-whatsapp = WhatsApp
admin-bot-channel-telegram = Telegram
admin-bot-channel-slack = Slack
admin-bot-channel-teams = Microsoft Teams
admin-bot-channel-email = Correo Electrónico
admin-bot-model = Modelo de IA
admin-bot-temperature = Temperatura
admin-bot-max-tokens = Máx Tokens
admin-bot-system-prompt = Prompt del Sistema

# -----------------------------------------------------------------------------
# Tenant Management
# -----------------------------------------------------------------------------
admin-tenants-title = Gestión de Inquilinos
admin-tenants-list = Lista de Inquilinos
admin-tenants-add = Agregar Inquilino
admin-tenants-edit = Editar Inquilino
admin-tenants-delete = Eliminar Inquilino
admin-tenants-search = Buscar inquilinos...
admin-tenants-total = Total de Inquilinos
admin-tenants-active = Inquilinos Activos
admin-tenants-suspended = Inquilinos Suspendidos
admin-tenants-trial = Inquilinos de Prueba
admin-tenants-no-tenants = No se encontraron inquilinos
admin-tenants-confirm-delete = ¿Estás seguro de que deseas eliminar este inquilino?
admin-tenants-deleted = Inquilino eliminado exitosamente
admin-tenants-saved = Inquilino guardado exitosamente

# Tenant Details
admin-tenant-details = Detalles del Inquilino
admin-tenant-name = Nombre del Inquilino
admin-tenant-domain = Dominio
admin-tenant-plan = Plan
admin-tenant-plan-free = Gratuito
admin-tenant-plan-starter = Inicial
admin-tenant-plan-professional = Profesional
admin-tenant-plan-enterprise = Empresarial
admin-tenant-users = Usuarios
admin-tenant-bots = Bots
admin-tenant-storage = Almacenamiento Usado
admin-tenant-api-calls = Llamadas API
admin-tenant-limits = Límites de Uso
admin-tenant-billing = Información de Facturación

# -----------------------------------------------------------------------------
# System Settings
# -----------------------------------------------------------------------------
admin-settings-title = Configuración del Sistema
admin-settings-general = Configuración General
admin-settings-security = Configuración de Seguridad
admin-settings-email = Configuración de Correo
admin-settings-storage = Configuración de Almacenamiento
admin-settings-integrations = Integraciones
admin-settings-api = Configuración de API
admin-settings-appearance = Apariencia
admin-settings-localization = Localización
admin-settings-notifications = Notificaciones
admin-settings-backup = Respaldo y Restauración
admin-settings-maintenance = Modo Mantenimiento
admin-settings-saved = Configuración guardada exitosamente
admin-settings-reset = Restablecer a Predeterminados
admin-settings-confirm-reset = ¿Estás seguro de que deseas restablecer toda la configuración a los valores predeterminados?

# General Settings
admin-settings-site-name = Nombre del Sitio
admin-settings-site-url = URL del Sitio
admin-settings-admin-email = Correo del Administrador
admin-settings-support-email = Correo de Soporte
admin-settings-default-language = Idioma Predeterminado
admin-settings-default-timezone = Zona Horaria Predeterminada
admin-settings-date-format = Formato de Fecha
admin-settings-time-format = Formato de Hora
admin-settings-currency = Moneda

# Email Settings
admin-settings-smtp-host = Servidor SMTP
admin-settings-smtp-port = Puerto SMTP
admin-settings-smtp-user = Usuario SMTP
admin-settings-smtp-password = Contraseña SMTP
admin-settings-smtp-encryption = Encriptación
admin-settings-smtp-from-name = Nombre de Remitente
admin-settings-smtp-from-email = Correo de Remitente
admin-settings-smtp-test = Enviar Correo de Prueba
admin-settings-smtp-test-success = Correo de prueba enviado exitosamente
admin-settings-smtp-test-failed = Error al enviar correo de prueba

# Storage Settings
admin-settings-storage-provider = Proveedor de Almacenamiento
admin-settings-storage-local = Almacenamiento Local
admin-settings-storage-s3 = Amazon S3
admin-settings-storage-otterio = OtterIO
admin-settings-storage-gcs = Google Cloud Storage
admin-settings-storage-azure = Azure Blob Storage
admin-settings-storage-bucket = Nombre del Bucket
admin-settings-storage-region = Región
admin-settings-storage-access-key = Clave de Acceso
admin-settings-storage-secret-key = Clave Secreta
admin-settings-storage-endpoint = URL del Endpoint

# -----------------------------------------------------------------------------
# System Logs
# -----------------------------------------------------------------------------
admin-logs-title = Registros del Sistema
admin-logs-search = Buscar registros...
admin-logs-filter-level = Filtrar por Nivel
admin-logs-filter-source = Filtrar por Fuente
admin-logs-filter-date = Filtrar por Fecha
admin-logs-level-all = Todos los Niveles
admin-logs-level-debug = Depuración
admin-logs-level-info = Información
admin-logs-level-warning = Advertencia
admin-logs-level-error = Error
admin-logs-level-critical = Crítico
admin-logs-export = Exportar Registros
admin-logs-clear = Limpiar Registros
admin-logs-confirm-clear = ¿Estás seguro de que deseas limpiar todos los registros?
admin-logs-cleared = Registros limpiados exitosamente
admin-logs-no-logs = No se encontraron registros
admin-logs-refresh = Actualizar
admin-logs-auto-refresh = Auto Actualizar
admin-logs-timestamp = Marca de Tiempo
admin-logs-level = Nivel
admin-logs-source = Fuente
admin-logs-message = Mensaje
admin-logs-details = Detalles

# -----------------------------------------------------------------------------
# Analytics
# -----------------------------------------------------------------------------
admin-analytics-title = Analíticas
admin-analytics-overview = Resumen
admin-analytics-users = Analíticas de Usuarios
admin-analytics-bots = Analíticas de Bots
admin-analytics-conversations = Analíticas de Conversaciones
admin-analytics-performance = Rendimiento
admin-analytics-period = Período de Tiempo
admin-analytics-period-today = Hoy
admin-analytics-period-week = Esta Semana
admin-analytics-period-month = Este Mes
admin-analytics-period-quarter = Este Trimestre
admin-analytics-period-year = Este Año
admin-analytics-period-custom = Rango Personalizado
admin-analytics-export = Exportar Reporte
admin-analytics-total-users = Total de Usuarios
admin-analytics-new-users = Nuevos Usuarios
admin-analytics-active-users = Usuarios Activos
admin-analytics-total-bots = Total de Bots
admin-analytics-active-bots = Bots Activos
admin-analytics-total-conversations = Total de Conversaciones
admin-analytics-avg-response-time = Tiempo Promedio de Respuesta
admin-analytics-satisfaction-rate = Tasa de Satisfacción
admin-analytics-resolution-rate = Tasa de Resolución

# -----------------------------------------------------------------------------
# Security
# -----------------------------------------------------------------------------
admin-security-title = Seguridad
admin-security-overview = Resumen de Seguridad
admin-security-audit-log = Registro de Auditoría
admin-security-login-attempts = Intentos de Inicio de Sesión
admin-security-blocked-ips = IPs Bloqueadas
admin-security-api-keys = Claves API
admin-security-webhooks = Webhooks
admin-security-cors = Configuración CORS
admin-security-rate-limiting = Limitación de Tasa
admin-security-encryption = Encriptación
admin-security-2fa = Autenticación de Dos Factores
admin-security-sso = Inicio de Sesión Único
admin-security-password-policy = Política de Contraseñas

# API Keys
admin-api-keys-title = Claves API
admin-api-keys-add = Crear Clave API
admin-api-keys-name = Nombre de la Clave
admin-api-keys-key = Clave API
admin-api-keys-secret = Clave Secreta
admin-api-keys-created = Creada
admin-api-keys-last-used = Última Vez Usada
admin-api-keys-expires = Expira
admin-api-keys-never = Nunca
admin-api-keys-revoke = Revocar
admin-api-keys-confirm-revoke = ¿Estás seguro de que deseas revocar esta clave API?
admin-api-keys-revoked = Clave API revocada exitosamente
admin-api-keys-created-success = Clave API creada exitosamente
admin-api-keys-copy = Copiar al Portapapeles
admin-api-keys-copied = ¡Copiado!
admin-api-keys-warning = ¡Asegúrate de copiar tu clave API ahora. No podrás verla de nuevo!

# -----------------------------------------------------------------------------
# Billing
# -----------------------------------------------------------------------------
admin-billing-title = Facturación
admin-billing-overview = Resumen de Facturación
admin-billing-current-plan = Plan Actual
admin-billing-usage = Uso
admin-billing-invoices = Facturas
admin-billing-payment-methods = Métodos de Pago
admin-billing-upgrade = Mejorar Plan
admin-billing-downgrade = Reducir Plan
admin-billing-cancel = Cancelar Suscripción
admin-billing-invoice-date = Fecha de Factura
admin-billing-invoice-amount = Monto
admin-billing-invoice-status = Estado
admin-billing-invoice-paid = Pagado
admin-billing-invoice-pending = Pendiente
admin-billing-invoice-overdue = Vencido
admin-billing-invoice-download = Descargar Factura

# -----------------------------------------------------------------------------
# Backup & Restore
# -----------------------------------------------------------------------------
admin-backup-title = Respaldo y Restauración
admin-backup-create = Crear Respaldo
admin-backup-restore = Restaurar Respaldo
admin-backup-schedule = Programar Respaldos
admin-backup-list = Historial de Respaldos
admin-backup-name = Nombre del Respaldo
admin-backup-size = Tamaño
admin-backup-created = Creado
admin-backup-download = Descargar
admin-backup-delete = Eliminar
admin-backup-confirm-restore = ¿Estás seguro de que deseas restaurar este respaldo? Esto sobrescribirá los datos actuales.
admin-backup-confirm-delete = ¿Estás seguro de que deseas eliminar este respaldo?
admin-backup-in-progress = Respaldo en progreso...
admin-backup-completed = Respaldo completado exitosamente
admin-backup-failed = Respaldo fallido
admin-backup-restore-in-progress = Restauración en progreso...
admin-backup-restore-completed = Restauración completada exitosamente
admin-backup-restore-failed = Restauración fallida

# -----------------------------------------------------------------------------
# Maintenance Mode
# -----------------------------------------------------------------------------
admin-maintenance-title = Modo Mantenimiento
admin-maintenance-enable = Habilitar Modo Mantenimiento
admin-maintenance-disable = Deshabilitar Modo Mantenimiento
admin-maintenance-status = Estado Actual
admin-maintenance-active = Modo mantenimiento activo
admin-maintenance-inactive = Modo mantenimiento inactivo
admin-maintenance-message = Mensaje de Mantenimiento
admin-maintenance-default-message = Estamos realizando mantenimiento programado. Por favor regresa pronto.
admin-maintenance-allowed-ips = Direcciones IP Permitidas
admin-maintenance-confirm-enable = ¿Estás seguro de que deseas habilitar el modo mantenimiento? Los usuarios no podrán acceder al sistema.

# -----------------------------------------------------------------------------
# Common Admin UI Elements
# -----------------------------------------------------------------------------
admin-required = Requerido
admin-optional = Opcional
admin-loading = Cargando...
admin-saving = Guardando...
admin-deleting = Eliminando...
admin-confirm = Confirmar
admin-cancel = Cancelar
admin-save = Guardar
admin-create = Crear
admin-update = Actualizar
admin-delete = Eliminar
admin-edit = Editar
admin-view = Ver
admin-close = Cerrar
admin-back = Atrás
admin-next = Siguiente
admin-previous = Anterior
admin-refresh = Actualizar
admin-export = Exportar
admin-import = Importar
admin-search = Buscar
admin-filter = Filtrar
admin-clear = Limpiar
admin-select = Seleccionar
admin-select-all = Seleccionar Todo
admin-deselect-all = Deseleccionar Todo
admin-actions = Acciones
admin-more-actions = Más Acciones
admin-no-data = No hay datos disponibles
admin-error = Ocurrió un error
admin-success = Éxito
admin-warning = Advertencia
admin-info = Información

# Table Pagination
admin-showing = Mostrando { $from } a { $to } de { $total } resultados
admin-page = Página { $current } de { $total }
admin-items-per-page = Elementos por página
admin-go-to-page = Ir a la página

# Bulk Actions
admin-bulk-delete = Eliminar Seleccionados
admin-bulk-export = Exportar Seleccionados
admin-bulk-activate = Activar Seleccionados
admin-bulk-deactivate = Desactivar Seleccionados
admin-selected-count = { $count ->
    [one] { $count } item selected
   *[other] { $count } items selected
}

admin-audit-subtitle = Registro de actividad del sistema
admin-users-subtitle = Personas con acceso a este espacio de trabajo
admin-bots-subtitle = Gestionar bots asistentes
admin-users = Usuarios
admin-groups = Grupos
admin-bots = Bots
admin-dns = DNS
admin-audit = Registro de auditoría


# ── #2307 Users & Groups dialogs / status regions ──────────────────
admin-add-user = Añadir usuario
admin-add-group = Añadir grupo
admin-search-users = Buscar usuarios...
admin-search-groups = Buscar grupos...
admin-confirm-title = Confirmar acción
admin-confirm-accept = Confirmar
admin-col-user = Usuario
admin-col-email = Correo electrónico
admin-col-organization = Organización
admin-col-roles = Roles
admin-col-status = Estado
admin-col-actions = Acciones
admin-status-active = Activo
admin-status-inactive = Inactivo
admin-action-edit = Editar
admin-action-delete = Eliminar
admin-view-members = Ver miembros
admin-members-suffix = miembros
admin-creating = Creando…
admin-user-created = Usuario creado y añadido a la organización
admin-group-created = Grupo creado correctamente
admin-user-deleted = Usuario eliminado
admin-group-deleted = Grupo eliminado
admin-member-removed = Miembro eliminado
admin-confirm-delete-user = ¿Eliminar este usuario?
admin-confirm-delete-group = ¿Eliminar este grupo?
admin-confirm-remove-member = ¿Eliminar miembro?
admin-failed-load-users = No se pudieron cargar los usuarios.
admin-failed-load-groups = No se pudieron cargar los grupos.
admin-failed-create-user = No se pudo crear el usuario.
admin-failed-create-group = No se pudo crear el grupo.
admin-no-users = No se encontraron usuarios
admin-no-groups = No se encontraron grupos

# semantic i18n key (#2542)
admin-org-switch-title = Cambiar organización

# semantic i18n key (#2542)
admin-org-create-new-title = Crear nueva organización

# semantic i18n key (#2542)
admin-org-name-label = Nombre de la organización

# semantic i18n key (#2542)
admin-org-url-slug-label = Slug de URL

# semantic i18n key (#2542)
admin-org-slug-preview = organization-slug

# semantic i18n key (#2542)
admin-org-plan-label = Plan

# semantic i18n key (#2542)
admin-org-plan-free = Gratuito

# semantic i18n key (#2542)
admin-org-plan-starter = Inicial

# semantic i18n key (#2542)
admin-org-create-btn = Crear organización

# semantic i18n key (#2542)
admin-filter-all-roles = Todos los roles

# semantic i18n key (#2542)
admin-user-role-moderator = Moderador

# semantic i18n key (#2542)
admin-filter-all-status = Todos los estados

# semantic i18n key (#2542)
admin-users-last-active = Última actividad

# semantic i18n key (#2542)
admin-users-loading = Cargando usuarios...

# semantic i18n key (#2542)
admin-users-create-new = Crear nuevo usuario

# semantic i18n key (#2542)
admin-users-send-welcome-email = Enviar correo de bienvenida

# semantic i18n key (#2542)
admin-users-require-password-change = Requerir cambio de contraseña en el primer inicio de sesión

# semantic i18n key (#2542)
admin-users-delete-warning = Esta acción no se puede deshacer. Todos los datos del usuario se eliminarán permanentemente.

# semantic i18n key (#2542)
accounts-subtitle = Administra tus integraciones de canales de redes sociales y mensajería

# semantic i18n key (#2542)
accounts-channel-facebook = Facebook

# semantic i18n key (#2542)
accounts-channel-twitter-x = Twitter / X

# semantic i18n key (#2542)
accounts-channel-bluesky = Bluesky

# semantic i18n key (#2542)
accounts-channel-threads = Threads

# semantic i18n key (#2542)
accounts-channel-tiktok = TikTok

# semantic i18n key (#2542)
accounts-channel-youtube = YouTube

# semantic i18n key (#2542)
accounts-channel-pinterest = Pinterest

# semantic i18n key (#2542)
accounts-channel-reddit = Reddit

# semantic i18n key (#2542)
accounts-channel-snapchat = Snapchat

# semantic i18n key (#2542)
accounts-messaging = Mensajería

# semantic i18n key (#2542)
accounts-channel-whatsapp-business = WhatsApp Business

# semantic i18n key (#2542)
accounts-channel-twilio-sms = Twilio SMS

# semantic i18n key (#2542)
accounts-channel-wechat = WeChat

# semantic i18n key (#2542)
accounts-channel-gmail-google-workspace = Gmail / Google Workspace

# semantic i18n key (#2542)
accounts-channel-outlook-office-365 = Outlook / Office 365

# semantic i18n key (#2542)
accounts-channel-custom-smtp = SMTP personalizado

# semantic i18n key (#2542)
accounts-redirecting-authorization = Redirigiendo a la autorización...

# semantic i18n key (#2542)
accounts-configure-smtp-server = Configurar servidor SMTP

# semantic i18n key (#2542)
accounts-save-configuration = Guardar configuración

# semantic i18n key (#2542)
accounts-account-details = Detalles de la cuenta

# semantic i18n key (#2542)
accounts-connection-status = Estado de la conexión

# semantic i18n key (#2542)
accounts-sample-username = @usuario

# semantic i18n key (#2542)
accounts-sample-connected-since = 15 de enero de 2025

# semantic i18n key (#2542)
accounts-permissions = Permisos

# semantic i18n key (#2542)
admin-groups-hidden = Oculto

# semantic i18n key (#2542)
admin-groups-detail-title = Detalles del grupo

# semantic i18n key (#2542)
admin-groups-tab-overview = Resumen

# semantic i18n key (#2542)
admin-groups-tab-members = Miembros

# semantic i18n key (#2542)
admin-groups-tab-permissions = Permisos

# semantic i18n key (#2542)
admin-groups-tab-kbs = Bases de conocimiento

# semantic i18n key (#2542)
admin-groups-create-title = Crear nuevo grupo

# semantic i18n key (#2542)
admin-groups-visibility = Visibilidad

# semantic i18n key (#2542)
admin-groups-join-policy = Política de unión

# semantic i18n key (#2542)
admin-groups-invite-only = Solo por invitación

# semantic i18n key (#2542)
admin-groups-request-join = Solicitar unirse

# semantic i18n key (#2542)
admin-groups-allow-member-invite = Permitir que los miembros inviten a otros

# semantic i18n key (#2542)
admin-groups-enable-chat = Habilitar chat de grupo

# semantic i18n key (#2542)
admin-groups-add-members = Agregar miembros

# semantic i18n key (#2542)
admin-groups-search-users = Buscar usuarios

# semantic i18n key (#2542)
admin-groups-selected-users = Usuarios seleccionados

# semantic i18n key (#2542)
admin-groups-no-users-selected = No hay usuarios seleccionados

# semantic i18n key (#2542)
admin-groups-role-member = Miembro

# semantic i18n key (#2542)
admin-groups-role-moderator = Moderador

# semantic i18n key (#2542)
admin-groups-send-invites = Enviar invitaciones

# semantic i18n key (#2542)
admin-groups-email-addresses = Direcciones de correo electrónico

# semantic i18n key (#2542)
admin-groups-emails-help = Introduce una dirección de correo por línea

# semantic i18n key (#2542)
admin-groups-personal-message-optional = Mensaje personal (opcional)

# semantic i18n key (#2542)
admin-groups-delete-warning = Esto eliminará a todos los miembros y borrará todos los datos del grupo. Esta acción no se puede deshacer.

# semantic i18n key (#2542)
admin-billing-dashboard-title = Panel de facturación

# semantic i18n key (#2542)
admin-billing-dashboard-subtitle = Análisis e información completos sobre la facturación y el uso de tu organización

# semantic i18n key (#2542)
admin-billing-dashboard-current-period = Período actual

# semantic i18n key (#2542)
admin-billing-dashboard-year-to-date = Año hasta la fecha

# semantic i18n key (#2542)
admin-billing-dashboard-current-spending = Gasto actual

# semantic i18n key (#2542)
admin-billing-dashboard-quota-utilization = Uso de cuota

# semantic i18n key (#2542)
admin-billing-dashboard-average-quotas = Promedio de todas las cuotas

# semantic i18n key (#2542)
admin-billing-dashboard-api-calls = Llamadas a la API

# semantic i18n key (#2542)
admin-billing-dashboard-storage-used = Almacenamiento usado

# semantic i18n key (#2542)
admin-billing-dashboard-spending-trends = Tendencias de gasto

# semantic i18n key (#2542)
admin-billing-dashboard-daily = Diario

# semantic i18n key (#2542)
admin-billing-dashboard-weekly = Semanal

# semantic i18n key (#2542)
admin-billing-dashboard-cost-breakdown = Desglose de costos por servicio

# semantic i18n key (#2542)
admin-billing-dashboard-quota-management = Gestión de cuotas

# semantic i18n key (#2542)
admin-billing-dashboard-team-members = Miembros del equipo

# semantic i18n key (#2542)
admin-billing-dashboard-no-alerts = No hay alertas configuradas

# semantic i18n key (#2542)
admin-billing-dashboard-usage-by-bot = Uso por bot

# semantic i18n key (#2542)
admin-billing-dashboard-bot-customer-support = Bot de atención al cliente

# semantic i18n key (#2542)
admin-billing-dashboard-bot-cs-01 = bot_cs_01

# semantic i18n key (#2542)
admin-billing-dashboard-bot-sales-assistant = Asistente de ventas

# semantic i18n key (#2542)
admin-billing-dashboard-bot-sa-01 = bot_sa_01

# semantic i18n key (#2542)
admin-billing-dashboard-bot-hr-assistant = Asistente de RR. HH.

# semantic i18n key (#2542)
admin-billing-dashboard-bot-hr-01 = bot_hr_01

# semantic i18n key (#2542)
admin-billing-dashboard-bot-it-helpdesk = Mesa de ayuda de TI

# semantic i18n key (#2542)
admin-billing-dashboard-bot-it-01 = bot_it_01

# semantic i18n key (#2542)
admin-billing-dashboard-recent-invoices = Facturas recientes

# semantic i18n key (#2542)
admin-billing-dashboard-alerts = Alertas de facturación

# semantic i18n key (#2542)
admin-billing-dashboard-invoice-generated-january = Factura generada para enero

# semantic i18n key (#2542)
admin-billing-dashboard-quota-settings = Configuración de cuotas

# semantic i18n key (#2542)
admin-billing-dashboard-invoices-limit = Límite de facturas

# semantic i18n key (#2542)
admin-billing-dashboard-team-members-limit = Límite de miembros del equipo

# semantic i18n key (#2542)
admin-billing-dashboard-bots-limit = Límite de bots

# semantic i18n key (#2542)
admin-billing-dashboard-alert-thresholds = Umbrales de alerta de facturación

# semantic i18n key (#2542)
admin-billing-subscription-title = Facturación y suscripción

# semantic i18n key (#2542)
admin-billing-manage-subscription-desc = Administra la suscripción, los métodos de pago y el historial de facturación de tu organización

# semantic i18n key (#2542)
admin-billing-per-month = /mes

# semantic i18n key (#2542)
admin-billing-next-billing-date = Próxima fecha de facturación:

# semantic i18n key (#2542)
admin-billing-next-billing-date-value = 21 de febrero de 2025

# semantic i18n key (#2542)
admin-billing-usage-this-period = Uso en este período

# semantic i18n key (#2542)
admin-billing-usage-period-value = 21 ene - 21 feb, 2025

# semantic i18n key (#2542)
admin-billing-payment-method = Método de pago

# semantic i18n key (#2542)
admin-billing-card-expiry-value = Vence 12/2026

# semantic i18n key (#2542)
admin-billing-billing-address = Dirección de facturación

# semantic i18n key (#2542)
admin-billing-address-suite = Suite 456

# semantic i18n key (#2542)
admin-billing-address-city = San Francisco, CA 94102

# semantic i18n key (#2542)
admin-billing-address-country = Estados Unidos

# semantic i18n key (#2542)
admin-billing-upgrade-your-plan = Mejora tu plan

# semantic i18n key (#2542)
admin-billing-recommended = Recomendado

# semantic i18n key (#2542)
admin-billing-priority-support = Soporte prioritario

# semantic i18n key (#2542)
admin-billing-upgrade-to-business = Actualizar a Business

# semantic i18n key (#2542)
admin-billing-enterprise = Enterprise

# semantic i18n key (#2542)
admin-billing-unlimited-everything = Todo ilimitado

# semantic i18n key (#2542)
admin-billing-dedicated-support = Soporte dedicado

# semantic i18n key (#2542)
admin-billing-custom-integrations = Integraciones personalizadas

# semantic i18n key (#2542)
admin-billing-sla-guarantee = Garantía de SLA

# semantic i18n key (#2542)
admin-billing-contact-sales = Contactar con ventas

# semantic i18n key (#2542)
admin-billing-prorated-notice = Tu próxima factura se prorrateará según el período de facturación restante.

# semantic i18n key (#2542)
admin-billing-sorry-to-see-you-go = ¡Lamentamos verte partir!

# semantic i18n key (#2542)
admin-billing-cancel-consider-options = Antes de cancelar, ¿te gustaría considerar alguna de estas opciones?

# semantic i18n key (#2542)
admin-billing-stay-reduced-rate = Quédate con nosotros con una tarifa reducida

# semantic i18n key (#2542)
admin-billing-accept-offer = Aceptar oferta

# semantic i18n key (#2542)
admin-billing-pause-your-subscription = Pausar tu suscripción

# semantic i18n key (#2542)
admin-billing-pause-up-to-3-months = Tómate un descanso de hasta 3 meses

# semantic i18n key (#2542)
admin-billing-pause-instead = Pausar en su lugar

# semantic i18n key (#2542)
admin-billing-downgrade-smaller-plan = Cambiar a un plan más pequeño

# semantic i18n key (#2542)
admin-billing-keep-essential-features = Mantén las funciones esenciales a un menor costo

# semantic i18n key (#2542)
admin-billing-view-plans = Ver planes

# semantic i18n key (#2542)
admin-billing-why-cancelling = ¿Por qué estás cancelando?

# semantic i18n key (#2542)
admin-billing-select-reason = Selecciona un motivo...

# semantic i18n key (#2542)
admin-billing-reason-too-expensive = Demasiado caro

# semantic i18n key (#2542)
admin-billing-reason-missing-features = Faltan funciones que necesito

# semantic i18n key (#2542)
admin-billing-reason-not-using = No lo uso lo suficiente

# semantic i18n key (#2542)
admin-billing-reason-switching = Cambiando a otro producto

# semantic i18n key (#2542)
admin-billing-reason-temporary = Temporal - volveré

# semantic i18n key (#2542)
admin-billing-additional-feedback = Comentarios adicionales (opcional)

# semantic i18n key (#2542)
admin-billing-keep-subscription = Mantener suscripción

# semantic i18n key (#2542)
admin-groups-placeholder-name = Equipo de ingeniería
admin-groups-placeholder-description = Describe el propósito de este grupo...
admin-groups-placeholder-search-members = Buscar por nombre o correo...
admin-groups-placeholder-invite-emails = Introduce direcciones de correo, una por línea...
admin-groups-placeholder-invite-message = Añade un mensaje personal a la invitación...

# semantic i18n key (#2542)
admin-org-placeholder-search = Buscar organizaciones...

# semantic i18n key (#2542)
accounts-placeholder-smtp-host = smtp.ejemplo.com
accounts-placeholder-smtp-username = tu@email.com
accounts-placeholder-smtp-password = ••••••••
accounts-placeholder-smtp-from-address = noreply@ejemplo.com
accounts-placeholder-smtp-from-name = Tu empresa

# semantic i18n key (#2542)
admin-placeholder-username = nombre de usuario
admin-placeholder-email = usuario@ejemplo.com
admin-placeholder-display-name = Juan Pérez
admin-placeholder-password = ••••••••
admin-placeholder-group-name = Equipo de ingeniería
admin-placeholder-group-description = Descripción del grupo...

# semantic i18n key (#2542)
admin-org-placeholder-name = Ingrese el nombre de la organización
admin-org-placeholder-slug = slug-de-organizacion
admin-billing-placeholder-feedback = Ayúdenos a mejorar...
admin-billing-dashboard-placeholder-invoices-limit = 100
admin-billing-dashboard-placeholder-team-limit = 50
admin-billing-dashboard-placeholder-bots-limit = 10
admin-billing-dashboard-warning-threshold = Umbral de advertencia (%)
admin-billing-dashboard-critical-threshold = Umbral crítico (%)
admin-billing-dashboard-exceeded-threshold = Umbral excedido (%)
admin-billing-dashboard-placeholder-warning = 80
admin-billing-dashboard-placeholder-critical = 90
admin-billing-dashboard-placeholder-exceeded = 100
# semantic i18n key (#2542)
admin-billing-dashboard-toggle-breakdown-view = Alternar vista del desglose

# #3618 — accounts permission list entry
admin-accounts-delete-posts = Eliminar publicaciones
