# =============================================================================
# General Bots — es — Settings
#
# Split from ui.ftl (#2087). English is the source of truth: author keys in
# botlib/locales/en/ and never define the same key in two files.
# =============================================================================

# -----------------------------------------------------------------------------
# Settings
# -----------------------------------------------------------------------------
settings-title = Configuración
settings-general = General
settings-account = Cuenta
settings-notifications = Notificaciones
settings-privacy = Privacidad
settings-security = Configuración de Seguridad

# -----------------------------------------------------------------------------
# Settings navigation of the assistant shell (#3293)
# -----------------------------------------------------------------------------
settings-persona = Persona
settings-back-to-chat = Volver a la conversación
settings-sign-out = Cerrar sesión
settings-language = Idioma
settings-theme = Tema
settings-theme-light = Claro
settings-theme-dark = Oscuro
settings-theme-system = Sistema
settings-save = Guardar Cambios
settings-saved = Configuración guardada exitosamente
settings-create-api-key = Crear clave API
settings-api-key-name = Nombre clave
settings-api-key-scopes = Ámbitos (separados por comas)
settings-api-key-scopes-hint = Déjelo vacío para el ámbito de "usuario" predeterminado.
settings-api-key-expiry = Vence en (días)
settings-api-key-expiry-hint = Déjelo vacío sin vencimiento.
settings-add-webhook = Agregar webhook
settings-webhook-url = URL de webhook
settings-webhook-events = Eventos (separados por comas)
settings-webhook-events-hint = Déjelo vacío para recibir todos los eventos.
settings-timezone = Zona Horaria
settings-date-format = Formato de Fecha
settings-time-format = Formato de Hora

# -----------------------------------------------------------------------------
# Settings - Language & Localization
# -----------------------------------------------------------------------------
settings-language-desc = Elige tu idioma preferido
settings-display-language = Idioma de Visualización
settings-language-affects = Afecta todo el texto en la aplicación
settings-date-format-desc = Cómo se muestran las fechas
settings-time-format-desc = Reloj de 12 horas o 24 horas
settings-language-changed = Idioma cambiado exitosamente
settings-reload-required = Se requiere recargar la página para aplicar cambios

# Settings - Profile
settings-profile-desc = Administra tu información personal y preferencias
settings-profile-photo = Foto de Perfil
settings-profile-photo-desc = Tu foto de perfil es visible para otros usuarios
settings-upload-photo = Subir Foto
settings-remove-photo = Eliminar
settings-basic-info = Información Básica
settings-display-name = Nombre para Mostrar
settings-username = Nombre de Usuario
settings-email-address = Correo Electrónico
settings-bio = Biografía
settings-bio-placeholder = Cuéntanos sobre ti...
settings-contact-info = Información de Contacto
settings-phone-number = Número de Teléfono
settings-location = Ubicación
settings-website = Sitio Web

# Settings - Security
settings-security-desc = Protege tu cuenta con seguridad mejorada
settings-change-password = Cambiar Contraseña
settings-change-password-desc = Actualiza tu contraseña regularmente para mejor seguridad
settings-current-password = Contraseña Actual
settings-new-password = Nueva Contraseña
settings-confirm-password = Confirmar Nueva Contraseña
settings-update-password = Actualizar Contraseña
settings-2fa = Autenticación de Dos Factores
settings-2fa-desc = Agrega una capa extra de seguridad a tu cuenta
settings-authenticator-app = Aplicación de Autenticación
settings-authenticator-desc = Usa una app de autenticación para códigos 2FA
settings-enable-2fa = Habilitar 2FA
settings-disable-2fa = Deshabilitar 2FA
settings-active-sessions = Sesiones Activas
settings-active-sessions-desc = Administra tus sesiones de inicio de sesión activas
settings-this-device = Este dispositivo
settings-terminate-session = Terminar
settings-terminate-all = Terminar Todas las Otras Sesiones

# Settings - Appearance
settings-appearance = Apariencia
settings-appearance-desc = Personaliza cómo se ve la aplicación
settings-theme-selection = Tema
settings-theme-selection-desc = Elige tu tema de color preferido
settings-theme-blue = Azul
settings-theme-purple = Púrpura
settings-theme-green = Verde
settings-theme-orange = Naranja
settings-layout-preferences = Preferencias de Diseño
settings-compact-mode = Modo Compacto
settings-compact-mode-desc = Reduce el espaciado para más contenido
settings-show-sidebar = Mostrar Barra Lateral
settings-show-sidebar-desc = Siempre mostrar la barra de navegación
settings-animations = Animaciones
settings-animations-desc = Habilitar animaciones y transiciones de UI

# Settings - Notifications
settings-notifications-title = Notificaciones
settings-notifications-desc = Controla cómo recibes notificaciones
settings-email-notifications = Notificaciones por Correo
settings-direct-messages = Mensajes Directos
settings-direct-messages-desc = Recibir correo para nuevos mensajes directos
settings-mentions = Menciones
settings-mentions-desc = Recibir correo cuando alguien te menciona
settings-weekly-digest = Resumen Semanal
settings-weekly-digest-desc = Obtén un resumen semanal de actividad
settings-marketing = Marketing
settings-marketing-desc = Recibir noticias y actualizaciones de productos
settings-push-notifications = Notificaciones Push
settings-enable-push = Habilitar Notificaciones Push
settings-enable-push-desc = Recibir notificaciones push del navegador
settings-notification-sound = Sonido
settings-notification-sound-desc = Reproducir sonido para notificaciones
settings-in-app-notifications = Notificaciones en la App

# Settings - Storage
settings-storage = Almacenamiento
settings-storage-desc = Administra tu uso de almacenamiento
settings-storage-usage = Uso de Almacenamiento
settings-storage-used = { $used } de { $total } usado
settings-storage-upgrade = Mejorar Almacenamiento

# Settings - Privacy
settings-privacy-title = Privacidad
settings-privacy-desc = Controla tu configuración de privacidad
settings-data-collection = Recolección de Datos
settings-analytics = Analíticas
settings-analytics-desc = Ayúdanos a mejorar enviando datos de uso anónimos
settings-crash-reports = Reportes de Errores
settings-crash-reports-desc = Enviar reportes de errores automáticamente
settings-download-data = Descargar Tus Datos
settings-download-data-desc = Obtén una copia de todos tus datos
settings-delete-account = Eliminar Cuenta
settings-delete-account-desc = Eliminar permanentemente tu cuenta y todos los datos
settings-delete-account-warning = Esta acción no se puede deshacer

# Settings - Billing
settings-billing = Facturación
settings-billing-desc = Administra tu suscripción y métodos de pago
settings-current-plan = Plan Actual
settings-free-plan = Plan Gratuito
settings-pro-plan = Plan Pro
settings-enterprise-plan = Plan Empresarial
settings-upgrade-plan = Mejorar Plan
settings-payment-methods = Métodos de Pago
settings-add-payment = Agregar Método de Pago
settings-billing-history = Historial de Facturación

# -----------------------------------------------------------------------------
# OAuth Account Linking (Settings)
# -----------------------------------------------------------------------------
oauth-connected-accounts = Cuentas Conectadas
oauth-connect = Conectar
oauth-unlink = Desvincular
oauth-not-connected = No conectada
oauth-linked = Vinculada
oauth-no-accounts = No hay cuentas vinculadas todavía.
oauth-loading = Cargando cuentas vinculadas…

## Payment cards (Stripe SetupIntent)
cards-title = Pago y Tarjetas
cards-saved = Tarjetas guardadas
cards-hint = Las tarjetas se almacenan de forma segura en nuestro proveedor de pagos. Los números de tarjeta nunca llegan a nuestros servidores.
cards-add = Añadir tarjeta
cards-add-first = Añadir su primera tarjeta
cards-none = Aún no hay tarjetas guardadas
cards-empty-hint = Añada una tarjeta para habilitar la facturación automática y pagos más rápidos. Será redirigido a nuestro proveedor de pagos seguro para introducir los datos de su tarjeta.
cards-default = Predeterminada
cards-set-default = Establecer como predeterminada
cards-default-btn = Tarjeta predeterminada
cards-remove = Eliminar
cards-remove-confirm = ¿Eliminar esta tarjeta?
cards-expires = Vence
cards-load-error = No se pudieron cargar las tarjetas guardadas.
cards-add-error = No se pudo añadir una tarjeta
cards-default-error = No se pudo actualizar la tarjeta predeterminada
cards-remove-error = No se pudo eliminar la tarjeta
cards-default-updated = Tarjeta predeterminada actualizada
cards-removed = Tarjeta eliminada

# Settings → Model (#2568)
mdl-title = Modelo
mdl-subtitle = Dónde piensa el asistente. Elija un modelo que se ejecute en este equipo, el endpoint de su proveedor, el modelo gratuito alojado o su agente por suscripción.
mdl-current = Modelo actual
mdl-where = Dónde piensa el asistente
mdl-local = En este equipo
mdl-own = El servidor de su organización o su clave
mdl-free = Modelo gratuito alojado
mdl-active = En uso
mdl-endpoint = URL del endpoint
mdl-model = Modelo
mdl-key = Clave de API
mdl-key-stored = clave guardada
mdl-test = Probar
mdl-save = Guardar
mdl-test-ok = Accesible, latencia %ms ms
mdl-test-fail = Error: %e
mdl-testing = Probando…
mdl-saving = Guardando…
mdl-saved = Guardado. Se aplica desde el próximo mensaje.
mdl-swapped = Listo. El nuevo modelo ya está activo.
mdl-restart = Guardado. Reinicie la aplicación para usar el nuevo modelo.
mdl-admin-only = Solo el administrador puede cambiar el modelo.
mdl-loading = Cargando…
mdl-local-active = Modelo local activo: %m
mdl-local-hint = Elija un modelo en la página On-device AI para usarlo aquí.
mdl-local-open = Abrir On-device AI
mdl-free-note = Todo lo que escriba y adjunte se envía a %h.
mdl-inconsistent = La configuración del modelo es inconsistente.
mdl-restore-free = Restaurar modelo gratuito
mdl-confirm-external = Lo que escriba y adjunte se enviará a %h, fuera de este equipo. ¿Continuar?
mdl-scope-machine = En este equipo
mdl-scope-network = El servidor de su organización (%h)
mdl-scope-external = Un host externo (%h)
mdl-unavailable = Este servidor no expone la API de modelos.
mdl-acp = Agente por suscripción
mdl-acp-hint = El agente se ejecuta aparte del resto del sistema, en una máquina virtual aislada en este equipo. Su suscripción responde a través de él y usted lo elige en el menú de motor del chat.
mdl-acp-none = Todavía no hay ninguna cuenta por suscripción conectada.
mdl-acp-connect = Conectar una cuenta
mdl-acp-use = Usar en el chat
mdl-acp-used = El chat ahora usa %a.

mdl-acp-scope = En uso en el chat, en el espacio aislado de este equipo.
mdl-acp-retry = Intentar de nuevo
mdl-acp-store-fail = Este navegador no permite que la página guarde el motor del chat.
mdl-local-failed = El modelo local %m no se inició. %e
mdl-fail-too-old = El motor de inferencia es más antiguo que este modelo. Actualice el motor local en la página On-device AI e inténtelo de nuevo.
mdl-fail-memory = No hay memoria libre suficiente para este modelo. Elija uno más pequeño en la página On-device AI.
mdl-fail-integrity = Los archivos del motor cambiaron desde la instalación. Reinstale el motor local en la página On-device AI.
mdl-fail-generic = No se pudo iniciar el modelo.
mdl-local-retry = Reintentar local
mdl-local-retrying = Iniciando el modelo local de nuevo…
mdl-local-retry-ok = El modelo local vuelve a funcionar.
mdl-local-use-free = Usar modelo gratuito
# Settings → Model: sampling, response cache and the engine values (#3236)
mdl-cache-title = Caché de respuestas
mdl-cache-subtitle = Reutiliza una respuesta para la misma pregunta en lugar de pagarla dos veces.
mdl-cache-enabled = Guardar respuestas en caché
mdl-cache-semantic = Reconocer preguntas parecidas, no solo el texto idéntico
mdl-cache-semantic-note = Requiere el motor de embeddings instalado en este equipo.
mdl-cache-threshold = Umbral de similitud
mdl-cache-threshold-hint = Una pregunta al menos así de parecida a una guardada reutiliza su respuesta. Valor predeterminado: %v.
mdl-cache-ttl = Conservar una respuesta durante (segundos)
mdl-cache-save = Guardar caché
mdl-cache-saved = Caché guardada. Se aplica desde el próximo mensaje.
mdl-cache-invalid-threshold = El umbral debe ser mayor que 0 y como máximo 1.
mdl-cache-invalid-ttl = La retención debe estar entre %min y %max segundos.
mdl-temp-title = Generación
mdl-temp-label = Temperatura
mdl-temp-hint = 0 mantiene las respuestas cerca de la fuente, 2 las hace variar más (predeterminado %v). La petición de chat aún envía el valor predeterminado del proveedor hasta que la tubería lea este valor.
mdl-temp-invalid = La temperatura debe estar entre 0 y 2.
mdl-temp-save = Guardar generación
mdl-temp-saved = Generación guardada.
mdl-derived-title = Avanzado: valores que fija el motor
mdl-derived-subtitle = Provienen del motor instalado y de este equipo, no de un ajuste. Ayudan a diagnosticar el modelo local y no se pueden editar aquí.
mdl-derived-source-engine = motor instalado
mdl-derived-source-host = este equipo
mdl-derived-source-model = el archivo del modelo
mdl-derived-source-limits = límites de ejecución
mdl-derived-source-stack = diseño de la instalación
mdl-tuning-loading = Cargando…
mdl-tuning-unavailable = Este servidor no expone la API de ajustes del modelo.
# Settings → Model — provider picker and per-key models (#2568)
mdl-prov-intro = Elija el proveedor. La dirección se rellena sola; usted solo elige el modelo y pega la clave.
mdl-prov-search = Buscar proveedor
mdl-prov-connect = Conectar
mdl-prov-none = Ningún proveedor con ese nombre.
mdl-prov-org-title = Servidor de su organización
mdl-prov-org-desc = Cualquier servidor compatible con la API de OpenAI (vLLM, Ollama, LM Studio, Azure…)
mdl-prov-add = Añadir
mdl-prov-back = Todos los proveedores
mdl-prov-address = Dirección
mdl-prov-auto = automática
mdl-prov-url-ph = https://server.example/v1/chat/completions
mdl-prov-model-list = Lista de modelos
mdl-prov-other = Otro modelo…
mdl-prov-other-ph = Nombre exacto del modelo
mdl-prov-get-key = Dónde obtenerla
mdl-prov-key-ph = Pegue la clave aquí
mdl-prov-key-opt = Déjelo vacío si el servidor no pide clave.
mdl-prov-key-again = Hay una clave guardada. Vuelva a pegar la clave para guardar.
mdl-prov-sent = Lo que escriba y adjunte se envía a %h, fuera de este ordenador.
mdl-prov-said = El proveedor dijo:
mdl-prov-test = Probar conexión
mdl-prov-use = Usar este proveedor
mdl-prov-url-needed = Introduzca la dirección del servidor.
mdl-prov-model-needed = Elija el modelo.
mdl-prov-key-needed = Pegue la clave de API.
mdl-err-key-refused = la clave fue rechazada
mdl-err-provider-refused = el proveedor rechazó la solicitud: revise la clave y el modelo
mdl-err-not-found = no se encontró el modelo o la dirección
mdl-err-limit = se alcanzó el límite de uso
mdl-err-no-answer = el servidor no respondió
mdl-err-timeout = el servidor tardó demasiado
mdl-prov-desc-openai = Modelos GPT
mdl-prov-desc-xai = Modelos Grok
mdl-prov-desc-kimi = Modelos Kimi
mdl-prov-desc-zhipu = Modelos GLM
mdl-prov-desc-hunyuan = Modelos Hunyuan
mdl-prov-desc-minimax = Modelos MiniMax
mdl-prov-desc-anthropic = Claude Opus, Sonnet y Haiku
mdl-prov-desc-gemini = Gemini mediante Google AI Studio
mdl-prov-desc-meta = Llama mediante la API de Meta
mdl-prov-desc-mistral = Mistral Large y Small (Europa)
mdl-prov-desc-deepseek = DeepSeek Chat y Reasoner
mdl-prov-desc-qwen = Qwen mediante Model Studio
mdl-prov-desc-openrouter = Cientos de modelos con una sola clave
mdl-prov-desc-groq = Modelos abiertos con respuestas muy rápidas
mdl-km-title = Modelos de esta clave
mdl-km-fetch = Buscar modelos
mdl-km-hint = Busque los modelos que desbloquea esta clave y active los que deben aparecer en el menú del chat.
mdl-km-unavailable = Este servidor no ofrece descubrimiento de modelos.
mdl-km-no-match = Ningún modelo con ese nombre.
mdl-km-filter = Filtrar modelos
mdl-km-count = %n de %t activados
mdl-km-save = Guardar modelos
mdl-km-fetch-fail = No se pudieron obtener los modelos (%e).
mdl-km-empty = El proveedor no devolvió ningún modelo.
mdl-km-fetching = Buscando modelos…
mdl-km-saving = Guardando…
mdl-km-saved = Modelos guardados. Los activados aparecen en el menú del chat.
mdl-km-save-fail = No se pudo guardar (%e).
mdl-km-stored = Con el campo de la clave vacío, la búsqueda usa la clave guardada.

# Settings → Instructions, Shortcuts, Text size (#2568)
instr-title = Instrucciones personalizadas
instr-subtitle = Cuéntele al asistente sobre usted y cómo quiere que responda.
instr-enabled = Activar instrucciones personalizadas
instr-enabled-desc = Cuando está desactivado, el asistente responde sin estas instrucciones.
instr-about = ¿Qué debe saber el asistente sobre usted?
instr-about-placeholder = Rol, idioma, contexto, preferencias…
instr-response = ¿Cómo debe responder el asistente?
instr-response-placeholder = Tono, nivel de detalle, formato…
instr-save = Guardar
instr-saving = Guardando…
instr-saved = Guardado.
instr-save-failed = No se pudo guardar: %e
instr-loading = Cargando…
instr-load-failed = No se pudo cargar: %e
instr-unavailable = Este servidor no expone instrucciones personalizadas.

# Settings → Persona identity + memory master switch (#3261)
# Same payload as the assistant shell: name, icon, photo, about, response, enabled.
persona-title = Identidad del asistente
persona-subtitle = El nombre y la cara que el asistente muestra en el encabezado de cada conversación nueva.
persona-name = Nombre del asistente
persona-name-placeholder = Ej.: Asistente de la Secretaría
persona-icon-label = Icono o foto
persona-icon-robot = Robot
persona-icon-spark = Destello
persona-icon-building = Edificio público
persona-icon-book = Libro
persona-icon-shield = Escudo
persona-icon-feather = Pluma
persona-icon-leaf = Hoja
persona-icon-compass = Brújula
persona-photo-hint = Una imagen PNG, JPEG o WebP de hasta 10 MB. La foto se recorta en cuadrado y se guarda en su perfil.
persona-photo-upload = Subir foto
persona-photo-change = Cambiar foto
persona-photo-invalid = Elija una imagen PNG, JPEG o WebP de hasta 10 MB.
persona-styles = Empiece por un estilo
persona-style-professional = Profesional
persona-style-friendly = Amable
persona-style-direct = Directo
persona-style-teaching = Didáctico
persona-style-technical = Técnico
persona-style-professional-text = Responda en español formal y objetivo, con viñetas cuando ayuden. Cite la fuente cuando use un documento.
persona-style-friendly-text = Sea cercano y cordial, con un tono conversacional y positivo, sin perder utilidad.
persona-style-direct-text = Vaya directo al grano. Respuestas cortas, sin rodeos y sin repetir la pregunta.
persona-style-teaching-text = Explique paso a paso, con ejemplos sencillos, como para alguien que está aprendiendo el tema.
persona-style-technical-text = Use términos técnicos con precisión y muestre el razonamiento cuando la respuesta dependa de un cálculo o de una norma.
memory-master-title = Usar memoria
memory-master-desc = Cuando está desactivada, el asistente no lee ni guarda memorias.
memory-master-off-note = La memoria está desactivada: las conversaciones nuevas empiezan sin hechos recordados y no se guarda nada nuevo. No se borró nada: los hechos de abajo siguen almacenados y vuelven cuando active la memoria de nuevo.
memory-master-saving = Guardando…
memory-master-saved-on = La memoria está activada: el asistente vuelve a leer y guardar memorias.
memory-master-saved-off = La memoria está desactivada: no se lee ni se guarda nada, los hechos almacenados se conservan.
memory-master-failed = No se pudo cambiar la configuración de memoria. Inténtelo de nuevo.
memory-syncing = Sincronizando…
memory-synced = Sincronizado
memory-sync-signed-out = Sin sesión iniciada
memory-empty = Aún no hay nada recordado. El asistente añade hechos mientras conversa; busque o filtre arriba.
memory-edit = Editar
memory-forget = Olvidar
memory-edit-value-aria = Editar el valor de la memoria
memory-scope-aria = Alcance de la memoria
memory-clear-confirm = ¿Olvidar todos los hechos recordados, en el servidor y en este navegador?
sc-subtitle = Pulse Shift + ? en cualquier parte del suite para abrir esta lista.
sc-group-general = General
sc-group-drive = Drive
sc-note = Los atajos se ignoran mientras escribe en un campo, para no interrumpir mensajes ni formularios.
ts-title = Tamaño del texto
ts-desc = Elija el tamaño del texto en todo el suite
ts-small = Pequeño
ts-default = Predeterminado
ts-large = Grande
ts-xlarge = Muy grande
# Settings → Appearance: chat background pattern
chatbg-title = Fondo del chat
chatbg-desc = Elige el patrón detrás de tus conversaciones
chatbg-none = Ninguno
chatbg-image = Papel
chatbg-dots = Puntos
chatbg-microdots = Micropuntos
chatbg-grid = Cuadrícula
chatbg-blueprint = Plano
chatbg-weave = Trama
chatbg-mosaic = Mosaico

# semantic i18n key (#2542)
settings-network-participation-desc = Controla si esta instalación participa en la red entre pares

# semantic i18n key (#2542)
settings-p2p-network = Red P2P

# semantic i18n key (#2542)
settings-network-mode-label = Modo de red

# semantic i18n key (#2542)
settings-network-mode-p2p = P2P (recomendado)
settings-network-p2p-description = El modo sin conexión mantiene todas las conexiones en <code>127.0.0.1</code> y los enlaces compartidos funcionan solo en su red local.<br />P2P habilita funciones futuras como el relé gratuito de enlaces compartidos y el descubrimiento de pares. Ningún dato sale de este equipo hasta que comparta algo explícitamente.
settings-network-p2p-restart-hint = Esta preferencia se guarda localmente y surte efecto al reiniciar la aplicación. El endpoint del relé es fijo (<code id="network-relay-host">peer.generalbots.org</code>); la resolución de pares y del sitio principal siempre lo usa, así que no se requiere configuración manual.

# semantic i18n key (#2542)
settings-role-viewer = Visualizador

# semantic i18n key (#2542)
settings-register-dns-hostname = Registrar nombre de host DNS

# semantic i18n key (#2542)
settings-dns-aaaa-ipv6 = AAAA (IPv6)

# semantic i18n key (#2542)
settings-dns-cname = CNAME

# semantic i18n key (#2542)
settings-create-token = Crear token

# semantic i18n key (#2542)
settings-system-preview-desc = Modo de vista previa e información de versión de esta implementación

# semantic i18n key (#2542)
settings-system-preview-surface-desc = Controla cuánta superficie se revela, no lo que está instalado.

# semantic i18n key (#2542)
settings-system-preview-toggle-desc = Muestra aplicaciones en vista previa y el árbol completo de configuración. Desactivado mantiene solo los ajustes esenciales de esta edición.

# semantic i18n key (#2542)
settings-component-versions = Versiones de componentes

# semantic i18n key (#2542)
settings-component-versions-desc = Versiones de BotServer, BotUI y servicios de esta instalación

# semantic i18n key (#2542)
settings-open-versions = Abrir versiones

# semantic i18n key (#2542)
settings-on-device-ai = IA en el dispositivo

# semantic i18n key (#2542)
settings-operating-system = Sistema operativo

# semantic i18n key (#2542)
settings-ledger = Libro mayor

# semantic i18n key (#2542)
settings-updates = Actualizaciones

# semantic i18n key (#2542)
settings-this-workspace = Este espacio de trabajo

# semantic i18n key (#2542)
settings-loading-identity = Cargando identidad…

# semantic i18n key (#2542)
settings-plan-placeholder = Plan: —

# semantic i18n key (#2542)
settings-preview-placeholder = Vista previa: —

# semantic i18n key (#2542)
settings-oda-subtitle = Modelos que se ejecutan en este equipo. Descarga un modelo compatible con el hardware y actívalo: el motor local lo carga enseguida. Aquí no se usan claves de API.

# semantic i18n key (#2542)
settings-oda-detecting-hardware = Detectando hardware…

# semantic i18n key (#2542)
settings-oda-recommended-for-machine = Recomendado para esta máquina

# semantic i18n key (#2542)
settings-oda-activate = Activar

# semantic i18n key (#2542)
settings-oda-models = Modelos

# semantic i18n key (#2542)
settings-oda-model = Modelo

# semantic i18n key (#2542)
settings-oda-params = Parámetros

# semantic i18n key (#2542)
settings-oda-quant = Cuant.

# semantic i18n key (#2542)
settings-oda-min-vram = VRAM mín.

# semantic i18n key (#2542)
settings-oda-loading-models = Cargando modelos…

# semantic i18n key (#2542)
settings-date-format-mm-dd-yyyy-us = MM/DD/AAAA (EE. UU.)

# semantic i18n key (#2542)
settings-date-format-dd-mm-yyyy-eu-br = DD/MM/AAAA (UE/BR)

# semantic i18n key (#2542)
settings-date-format-yyyy-mm-dd-iso = AAAA-MM-DD (ISO)

# semantic i18n key (#2542)
settings-timezone-america-new-york = Nueva York (GMT-5)

# semantic i18n key (#2542)
settings-timezone-america-los-angeles = Los Ángeles (GMT-8)

# semantic i18n key (#2542)
settings-timezone-europe-london = Londres (GMT+0)

# semantic i18n key (#2542)
settings-timezone-europe-paris = París (GMT+1)

# semantic i18n key (#2542)
settings-timezone-asia-tokyo = Tokio (GMT+9)

# semantic i18n key (#2542)
settings-desktop-wallpaper = Fondo de escritorio

# semantic i18n key (#2542)
settings-desktop-wallpaper-desc = Elige el fondo que se muestra en tu escritorio

# semantic i18n key (#2542)
settings-organizations-bots = Organizaciones y bots

# semantic i18n key (#2542)
settings-organizations-bots-desc = Administra tus organizaciones y la jerarquía de bots

# semantic i18n key (#2542)
settings-current-organization = Organización actual

# semantic i18n key (#2542)
settings-current-organization-desc = Selecciona la organización que deseas administrar

# semantic i18n key (#2542)
settings-loading-organizations = Cargando organizaciones...

# semantic i18n key (#2542)
settings-bot-tree = Árbol de bots

# semantic i18n key (#2542)
settings-bot-tree-desc = Bots que pertenecen a la organización seleccionada

# semantic i18n key (#2542)
settings-loading-bots = Cargando bots...

# semantic i18n key (#2542)
settings-storage-sync-desc = Administra tu configuración de almacenamiento y sincronización

# semantic i18n key (#2542)
settings-knowledge = Conocimiento

# semantic i18n key (#2542)
settings-drive-files-as-context = Usar todos los archivos de Drive como contexto de conocimiento

# semantic i18n key (#2542)
settings-drive-files-as-context-desc = Cuando está activado (predeterminado), los nombres de tus archivos recientes de Drive se envían en cada turno del chat para que el asistente pueda usarlos como contexto. Desactívalo para mantener Drive fuera del prompt.

# semantic i18n key (#2542)
settings-loading-storage-information = Cargando información de almacenamiento...

# semantic i18n key (#2542)
settings-connected-cloud-storage = Almacenamiento en la nube conectado

# semantic i18n key (#2542)
settings-loading-storage-connections = Cargando conexiones de almacenamiento...

# semantic i18n key (#2542)
settings-os-subtitle = Configuración y herramientas de bajo nivel del host para esta instalación del shell

# semantic i18n key (#2542)
settings-os-host-identity-desc = Identidad del host, kernel y zona horaria

# semantic i18n key (#2542)
settings-os-kernel = Kernel

# semantic i18n key (#2542)
settings-os-architecture = Arquitectura

# semantic i18n key (#2542)
settings-os-host-readonly-hint = El nombre de host y la zona horaria son de solo lectura en esta fase. Use la aplicación Terminal o las herramientas del host en la imagen de quiosco para cambiarlos.

# semantic i18n key (#2542)
settings-os-services-desc = Iniciar, detener y reiniciar servicios del host

# semantic i18n key (#2542)
settings-os-load-services-hint = Abra el panel para cargar los servicios.

# semantic i18n key (#2542)
settings-os-disk-usage-desc = Uso de disco de los sistemas de archivos montados

# semantic i18n key (#2542)
settings-os-load-storage-hint = Abra el panel para cargar el almacenamiento.

# semantic i18n key (#2542)
settings-os-log-files = Archivos de registro

# semantic i18n key (#2542)
settings-os-log-files-desc = Archivos que escribe esta instalación, con ubicación y tamaño

# semantic i18n key (#2542)
settings-os-load-log-files-hint = Abra el panel para cargar los archivos de registro.

# semantic i18n key (#2542)
settings-os-tail-log-desc = Mostrar las últimas 200 líneas de un registro de servicio

# semantic i18n key (#2542)
settings-os-reload = Recargar

# semantic i18n key (#2542)
settings-os-restart-service-title = Reiniciar servicio

# semantic i18n key (#2542)
settings-os-the-service = el servicio

# semantic i18n key (#2542)
settings-os-service-name = Nombre del servicio

# semantic i18n key (#2542)
settings-os-restart-action = Reiniciar

# semantic i18n key (#2542)
settings-os-restart-confirm-message = ¿Reiniciar <strong id="os-restart-service-name" data-i18n="settings-os-the-service">el servicio</strong>? Escriba el nombre del servicio para confirmar; el reinicio se registrará en el registro de auditoría.

# semantic i18n key (#2542)
settings-profile-directory-managed = Administrado por el directorio Zitadel

# semantic i18n key (#2542)
settings-profile-open-directory-profile = Abrir perfil del directorio

# semantic i18n key (#2542)
settings-profile-public-title = Perfil público

# semantic i18n key (#2542)
settings-profile-public-desc = Cómo apareces en tu página de inicio de General Bots

# semantic i18n key (#2542)
settings-profile-public-display-name = Nombre para mostrar público

# semantic i18n key (#2542)
settings-profile-public-url-label = La URL de tu perfil será

# semantic i18n key (#2542)
settings-profile-coming-soon = Próximamente

# semantic i18n key (#2542)
settings-profile-public-bio = Biografía pública

# semantic i18n key (#2542)
settings-profile-public-url-placeholder = tu-nombre.generalbots.org

# semantic i18n key (#2542)
settings-profile-language-region = Idioma y región

# semantic i18n key (#2542)
settings-profile-public-url-hint-html = La página estará disponible en <strong><span id="public-profile-url-hint" data-i18n="settings-profile-public-url-placeholder">tu-nombre.generalbots.org</span></strong> cuando se publique el relay del sitio principal de General Bots (#1867).

# semantic i18n key (#2542)
settings-security-directory-note = La identidad, las sesiones y 2FA residen en el directorio Zitadel

# semantic i18n key (#2542)
settings-security-open-directory-security = Abrir seguridad del directorio

# semantic i18n key (#2542)
settings-security-connected-devices = Dispositivos conectados

# semantic i18n key (#2542)
settings-security-connected-devices-desc = Dispositivos que han accedido a tu cuenta

# semantic i18n key (#2542)
settings-security-local-data = Datos locales

# semantic i18n key (#2542)
settings-security-local-data-desc = Esta instalación mantiene todo en este dispositivo.

# semantic i18n key (#2542)
settings-security-export-local-data = Exportar datos locales

# semantic i18n key (#2542)
settings-security-export-local-data-desc = Descargar los datos almacenados en este dispositivo

# semantic i18n key (#2542)
settings-security-clear-local-cache = Borrar caché local

# semantic i18n key (#2542)
settings-security-clear-local-cache-desc = Elimina la configuración y los borradores en caché almacenados en este perfil del navegador

# semantic i18n key (#2542)
settings-security-clear-cache-action = Borrar caché

# semantic i18n key (#2542)
settings-shared-links-subtitle = Elige cómo un enlace público de archivo llega a la persona a la que se lo envías

# semantic i18n key (#2542)
settings-shared-links-loopback-warning-title = Solo se puede acceder a este equipo en este momento.

# semantic i18n key (#2542)
settings-shared-links-loopback-warning-body-html = Un enlace de loopback copiado (<code>127.0.0.1</code>) se abre en el equipo del destinatario, no en el suyo. Use una dirección de red local, defina un dominio o espere la dirección gratuita de General Bots antes de compartir un enlace fuera de este equipo.

# semantic i18n key (#2542)
settings-shared-links-lan-title = Esta red

# semantic i18n key (#2542)
settings-shared-links-lan-desc = Cualquier persona en tu red Wi-Fi o cableada

# semantic i18n key (#2542)
settings-shared-links-on-this-computer = En este equipo

# semantic i18n key (#2542)
settings-shared-links-on-this-network = En esta red

# semantic i18n key (#2542)
settings-shared-links-lan-detail = Funciona para cualquier persona en la misma red. Nada sale de este equipo.

# semantic i18n key (#2542)
settings-shared-links-lan-config-title = Configuración

# semantic i18n key (#2542)
settings-shared-links-lan-config-body-html = Este nivel está activo por defecto: el servidor local escucha en todas las interfaces. Abra la dirección de red desde otro dispositivo de la misma red. Si el tráfico entre dispositivos está bloqueado, permita el puerto TCP de entrada <code id="shared-links-port">8080</code> en este equipo.

# semantic i18n key (#2542)
settings-shared-links-lan-config-local-html = Si el nombre <code>.local</code> no se resuelve, use la dirección IPv4 de este equipo (por ejemplo <code>http://192.168.1.20:8080</code>).

# semantic i18n key (#2542)
settings-shared-links-domain-title = Mi propio dominio

# semantic i18n key (#2542)
settings-shared-links-domain-desc = Un nombre que controlas, accesible desde internet

# semantic i18n key (#2542)
settings-shared-links-public-link = Enlace público

# semantic i18n key (#2542)
settings-shared-links-domain-not-configured = No configurado: los nuevos enlaces volverán a la dirección local anterior.

# semantic i18n key (#2542)
settings-shared-links-domain-config-title = Cómo configurar

# semantic i18n key (#2542)
settings-shared-links-domain-config-dns-html = Apunte un registro DNS (por ejemplo <code>files.example.com</code>) a la dirección pública de este equipo.

# semantic i18n key (#2542)
settings-shared-links-domain-config-url-html = Defina la URL base pública de esta instalación: <pre><code>PUBLIC_BASE_URL=https://files.example.com</code></pre> o, en el archivo de producto: <pre><code>public_base_url=https://files.example.com</code></pre>

# semantic i18n key (#2542)
settings-shared-links-domain-config-restart = Reinicie la aplicación de escritorio para que los nuevos enlaces compartidos se compongan con el dominio; los enlaces existentes conservan sus tokens.

# semantic i18n key (#2542)
settings-shared-links-domain-config-hint = El token del registrador permanece en la bóveda local y nunca se escribe en los registros. La actualización automática de DNS y los certificados TLS forman parte del trabajo del proveedor de dominios registrado en esta incidencia; hasta que eso llegue, mantenga el registro actualizado en su registrador.

# semantic i18n key (#2542)
settings-shared-links-free-title = Dirección gratuita de General Bots

# semantic i18n key (#2542)
settings-shared-links-free-desc = Un nombre proporcionado por General Bots, sin necesidad de dominio

# semantic i18n key (#2542)
settings-shared-links-free-unavailable-html = Aún no disponible. El escritorio funciona sin conexión, así que este nivel necesita una zona DNS gratuita y un relé para equipos que no pueden alcanzarse directamente. Se distribuye desactivado con el trabajo <code>botpublic</code> registrado en #1864.

# semantic i18n key (#2542)
settings-shared-links-free-what-title = Qué hará

# semantic i18n key (#2542)
settings-shared-links-free-what-body-html = La cuenta gratuita guardará un nombre, no sus archivos. Cuando un equipo no pueda alcanzarse directamente, el relé gestionado (<code id="shared-links-relay-host">peer.generalbots.org</code>) conserva solo una copia cifrada del archivo compartido y esa copia caduca. No se requiere configuración manual del relé.

# semantic i18n key (#2542)
settings-shared-links-peer-title = Interruptor maestro de pares

# semantic i18n key (#2542)
settings-shared-links-peer-desc-html = Detiene todo el tráfico P2P de esta instalación. El modo sin conexión mantiene todas las conexiones en <code>127.0.0.1</code>.

# semantic i18n key (#2542)
settings-shared-links-offline-default = Sin conexión (predeterminado)

# semantic i18n key (#2542)
settings-shared-links-p2p-opt-in = P2P (opcional)

# semantic i18n key (#2542)
settings-shared-links-relay-hint-html = El endpoint del relé es fijo (<code>peer.generalbots.org</code>). Cambiar esta configuración puede requerir reiniciar la aplicación para que surta efecto completo.

# semantic i18n key (#2542)
settings-shared-links-check-again = Comprobar de nuevo

# semantic i18n key (#2542)
settings-admin-bots-loading = Cargando bots...

# semantic i18n key (#2542)
settings-admin-domain-configuration = Configuración de dominio

# semantic i18n key (#2542)
settings-admin-audit-loading = Cargando registro de auditoría...

# semantic i18n key (#2542)
settings-updates-subtitle = Consulta la última versión en GitHub y ve a la descarga oficial

# semantic i18n key (#2542)
settings-updates-desktop-title = Actualizaciones de escritorio

# semantic i18n key (#2542)
settings-updates-desktop-checks-html = La aplicación consulta <code>github.com/generalbots/generalbots/releases/latest</code>. La instalación siempre es opcional.

# semantic i18n key (#2542)
settings-updates-check-startup = Buscar actualizaciones al iniciar

# semantic i18n key (#2542)
settings-updates-check-startup-desc = Se ejecuta como máximo una vez al día y solo muestra una notificación. Aun así puedes usar “Comprobar ahora” cuando esto esté desactivado.

# semantic i18n key (#2542)
settings-updates-current-version = Versión actual

# semantic i18n key (#2542)
settings-updates-never = Nunca

# semantic i18n key (#2542)
settings-updates-check-now = Comprobar ahora

# semantic i18n key (#2542)
settings-updates-view-release-notes = Ver notas de la versión

# semantic i18n key (#2542)
settings-updates-not-checked-yet = Aún no se ha comprobado.

# semantic i18n key (#2542)
settings-versions-subtitle = Versiones de componentes y disponibilidad de actualizaciones

# semantic i18n key (#2542)
settings-versions-loading = Cargando información de la versión...

# semantic i18n key (#2542)
settings-ledger-description = Cada acción del terminal y del navegador, con la decisión de consentimiento, el resultado y la ruta de la captura de pantalla.

# semantic i18n key (#2542)
settings-ledger-actions-title = Registro de acciones

# semantic i18n key (#2542)
settings-ledger-tab-terminal = Terminal

# semantic i18n key (#2542)
settings-ledger-tab-browser = Navegador

# semantic i18n key (#2542)
settings-ledger-tab-budgets = Presupuestos

# semantic i18n key (#2542)
settings-ledger-tab-ttft = TTFT

# semantic i18n key (#2542)
settings-integrations-subtitle = Conecta servicios externos y gestiona el acceso a la API

# semantic i18n key (#2542)
settings-open-integrations = Abrir integraciones

# semantic i18n key (#2542)
settings-personal-access-tokens = Tokens de acceso personal

# semantic i18n key (#2542)
settings-personal-tokens-desc = Tokens que genera para llamar a la API en su nombre (<code>gb_…</code>). Las claves de los proveedores de modelo están en la aplicación Integraciones.

# semantic i18n key (#2542)
settings-no-api-keys = Aún no se han creado claves de API

# semantic i18n key (#2542)
settings-webhooks-title = Webhooks

# semantic i18n key (#2542)
settings-no-webhooks = No hay webhooks configurados

# semantic i18n key (#2542)
settings-full-catalog = Catálogo completo

# semantic i18n key (#2542)
settings-loading-mcp-servers = Cargando servidores MCP

# semantic i18n key (#2542)
settings-agent-skills = Habilidades del agente

# semantic i18n key (#2542)
settings-import-skill = Importar habilidad

# semantic i18n key (#2542)
settings-loading-skills = Cargando habilidades

# semantic i18n key (#2542)
settings-ai-accounts-subtitle = Las suscripciones a los planes de Claude Code y ChatGPT son por usuario. Las credenciales permanecen en la VM de tu agente o en el almacén local; aquí solo se almacenan el estado y los metadatos de visualización.

# semantic i18n key (#2542)
settings-subscription-accounts = Cuentas de suscripción

# semantic i18n key (#2542)
settings-ai-accounts-desc = Conecta una cuenta y asígnala a un tipo de agente Vibe

# semantic i18n key (#2542)
settings-loading-ai-accounts = Cargando cuentas de IA…

# Per-agent model toggles and "use in chat" (#3260)
settings-ai-accounts-models-hint = Los agentes conectados listan los modelos que aparecen en el menú del chat.
settings-ai-models-title = Modelos en el menú del chat
settings-ai-models-tip = Activa los modelos de este agente que deben aparecer en el menú del chat.
settings-ai-models-count = { $on } de { $total } activos
settings-ai-models-agent-default = Predeterminado del agente
settings-ai-models-default-chip = Predeterminado
settings-ai-models-loading = Leyendo los modelos del agente…
settings-ai-models-empty = El agente no informó modelos.
settings-ai-models-read-failed = No se pudieron leer los modelos del agente:
settings-ai-models-saving = Guardando…
settings-ai-models-saved = Guardado.
settings-ai-models-save-failed = No se pudo guardar:
settings-ai-models-not-linked = Todavía no hay ninguna cuenta vinculada a este agente. Conéctala arriba y sus modelos aparecerán aquí.
settings-ai-models-off-hint = Un modelo desactivado sale del menú del chat; una conversación que aún lo tenga elegido se rechaza como desactivado y remite a este panel.
settings-ai-models-preview-title = Modelos que ofrece este agente
settings-ai-models-preview-tip = Conecta la cuenta de arriba para elegir cuáles de estos modelos aparecen en el menú del chat.
settings-ai-models-preview-hint = Solo lectura por ahora: el menú del chat solo lista modelos de un agente conectado. Estos son los modelos que ofrecerá cuando conectes la cuenta de arriba.
settings-ai-use-chat = Usar en el chat
settings-ai-use-chat-done = En uso en el chat: las conversaciones nuevas empiezan con este agente y el interruptor Agente se activa.
settings-ai-use-chat-failed = No se pudo establecer el modelo del chat:
settings-ai-use-for-vibe = Usar para Vibe
settings-ai-status-linked = Conectado
settings-ai-status-connecting = Conectando…
settings-ai-status-expired = Caducado
settings-ai-status-error = Error de conexión
settings-ai-status-off = No conectado
settings-ai-no-providers = No hay proveedores de cuentas de IA disponibles en esta versión.
settings-ai-unavailable = Cuentas de IA no disponibles:
settings-ai-none-connected = Todavía no hay ninguna cuenta de suscripción conectada.
settings-ai-connect-starting = Iniciando el inicio de sesión…
settings-ai-code-message = Código: { $code } — abre la URL e introduce este código en el navegador.
settings-ai-pair-code = Código de emparejamiento: { $code } — abre la extensión de navegador de General Bots → Free AI Router e ingrésalo.
settings-ai-code-placeholder = Pega el código de autorización
settings-ai-submit-code = Enviar código
settings-ai-no-active-bot = No hay un bot activo; abre un bot primero.
settings-ai-vibe-assigned = { $provider } asignado al slot Vibe { $agent } ({ $model }).
settings-ai-desc-claude = Ejecuta la CLI de Claude Code dentro de la VM de tu agente; la credencial nunca sale de ella.
settings-ai-desc-chatgpt = Usa tu plan ChatGPT mediante el bucle OAuth local; el token vive en Vault.
settings-ai-desc-codex = Flujo de suscripción de la CLI de Codex (configuración en curso).
settings-ai-desc-antigravity = Flujo de cuenta de Antigravity (configuración en curso).
settings-ai-desc-free = Usa proveedores de IA gratuitos mediante la extensión de navegador de General Bots; las credenciales permanecen en tu navegador.
settings-ai-desc-generic = Suscripción de cuenta de IA.
settings-ai-vibe-reasoning = Razonamiento
settings-ai-vibe-agentic = Agéntico
settings-ai-vibe-fast = Rápido

# semantic i18n key (#2542)
settings-vibe-subtitle = Asigna un proveedor de LLM a cada tipo de agente Vibe. Los proveedores se definen en Integraciones → Proveedores de modelos (BYOK) o en la tienda Cloud.

# semantic i18n key (#2542)
settings-agent-llm-providers = Proveedores de LLM del agente

# semantic i18n key (#2542)
settings-agent-llm-providers-desc = Cada tipo de agente dirige sus ejecuciones al proveedor seleccionado aquí para esta rama

# semantic i18n key (#2542)
settings-loading-agent-providers = Cargando proveedores del agente…

# semantic i18n key (#2542)
settings-privacy-subtitle = Administra tus datos y la configuración de privacidad

# semantic i18n key (#2542)
settings-privacy-preferences = Preferencias de privacidad

# semantic i18n key (#2542)
settings-profile-visibility = Visibilidad del perfil

# semantic i18n key (#2542)
settings-profile-visibility-desc = Quién puede ver tu perfil

# semantic i18n key (#2542)
settings-contacts-only = Solo contactos

# semantic i18n key (#2542)
settings-online-status = Estado en línea

# semantic i18n key (#2542)
settings-online-status-desc = Mostrar cuándo estás en línea

# semantic i18n key (#2542)
settings-read-receipts = Confirmaciones de lectura

# semantic i18n key (#2542)
settings-read-receipts-desc = Permite que otros sepan cuándo has leído los mensajes

# semantic i18n key (#2542)
settings-your-data = Tus datos

# semantic i18n key (#2542)
settings-export-data = Exportar datos

# semantic i18n key (#2542)
settings-export-data-desc = Descarga todos tus datos en un formato portátil

# semantic i18n key (#2542)
settings-delete-account-title = Eliminar permanentemente tu cuenta y todos los datos asociados

# semantic i18n key (#2542)
settings-delete-my-account = Eliminar mi cuenta

# semantic i18n key (#2542)
settings-memory-subtitle = Lo que el asistente recuerda sobre ti en las conversaciones

# semantic i18n key (#2542)
settings-remembered-facts = Hechos recordados

# semantic i18n key (#2542)
settings-memory-facts-desc = Estos hechos se envían con cada mensaje para que las respuestas sean coherentes entre conversaciones. Elimina lo que ya no quieras que el asistente use.

# semantic i18n key (#2542)
settings-memory-all-scopes = Todos los ámbitos

# semantic i18n key (#2542)
settings-memory-global-all-bots = Global (todos los bots)

# semantic i18n key (#2542)
settings-memory-bot-specific = Específico del bot

# semantic i18n key (#2542)
settings-default-scope = predeterminado

# semantic i18n key (#2542)
settings-manage-memories = Administrar recuerdos

# semantic i18n key (#2542)
settings-manage-memories-desc = Los recuerdos son creados por el asistente. Edítalos o elimínalos aquí.

# semantic i18n key (#2542)
settings-no-plan-info = Esta implementación no gestiona información de planes.

# semantic i18n key (#2542)
settings-manage-plan-on-cloud = Administrar plan en la nube

# semantic i18n key (#2542)
settings-add-method = Agregar método

# semantic i18n key (#2542)
settings-no-payment-method = No hay ningún método de pago registrado.

# semantic i18n key (#2542)
settings-add-method-on-cloud = Agregar método en la nube

# semantic i18n key (#2542)
settings-no-invoices = No hay facturas para esta cuenta.

# semantic i18n key (#2542)
settings-view-invoices-on-cloud = Ver facturas en la nube

# semantic i18n key (#2542)
settings-skills-placeholder =
    Pega un paquete SKILL.md:
    ---
    name: deploy-check
    description: Verifica un despliegue antes de anunciarlo
    ---
    1. …
settings-memory-search-placeholder = Buscar recuerdos…
settings-notification-recipient-placeholder = tu@ejemplo.com

# semantic i18n key (#2542)
settings-profile-placeholder-display-name = Juan Pérez
settings-profile-placeholder-username = juanperez
settings-profile-placeholder-email = juan@ejemplo.com
settings-profile-placeholder-public-display-name = Tu nombre
settings-profile-placeholder-public-bio = Una breve descripción visible en tu perfil público...
settings-profile-placeholder-phone = +34 600 000 000
settings-profile-placeholder-location = Ciudad, País
settings-profile-placeholder-website = https://ejemplo.com

# semantic i18n key (#2542)
settings-placeholder-dns-hostname = mibot.ejemplo.com
settings-placeholder-dns-target = 192.168.1.1 o destino.dominio.com
settings-placeholder-api-key-name = Clave de producción
settings-placeholder-api-key-scopes = user, admin
settings-placeholder-api-key-expiry = 90
settings-placeholder-webhook-url = https://ejemplo.com/hooks/gb
settings-placeholder-webhook-events = user.created, order.completed
os-update-channel = Channel
os-update-size = Download size
os-update-usb = Install from USB stick
os-update-slot = Active slot: {slot} · channel: {channel} · rollback: {rollback}
weba-title = Site Builder
weba-subtitle = Publish pages with forms to the XRM
weba-site-name = Site name
weba-slug = Slug
weba-create = Create site
weba-refresh = Refresh
weba-domain = Custom domain
weba-domain-save = Set domain
weba-campaign = Campaign link
weba-campaign-save = Create link
weba-publish = Publish
weba-unpublish = Unpublish
weba-preview = Preview
weba-domain-pending = Domain verification pending: 
weba-campaign-created = Campaign link: 
weba-created = Site created: 
weba-published = Site published.
weba-unpublished = Site unpublished.
weba-error = Could not load sites: 
weba-submissions-count = Envíos: 
weba-submissions-campaign = Campaña: 
theme-high-contrast = Alto contraste
theme-load-failed-title = Tema sin cambios
theme-load-failed-body = No se pudo cargar el tema "{ $theme }". Se mantuvo el tema anterior.
theme-updated = Tema actualizado

# Shell switching (assistant / windowed suite)
settings-shell-assistant = Modo asistente
settings-shell-assistant-desc = Vuelve al asistente centrado en el chat. Tus conversaciones siguen aquí.
settings-shell-assistant-open = Abrir asistente

# Settings → Usage & limits (.ftl keys added for the Settings port)
eng-short-local = Local
eng-short-free = Gratis
eng-short-own-key = Clave propia
eng-short-acp = Suscripción
eng-group-local = Modelos locales
eng-group-free = Modelo gratuito
eng-group-own-key = Claves propias
eng-group-acp = Suscripciones
eng-detail-acp = Agente por suscripción
settings-limits = Uso y límites
lim-title = Uso y límites
lim-subtitle = Cuánto puede usar cada motor.
lim-intro = Cada tipo de motor tiene un límite distinto: la cuota de la suscripción, el gasto de su clave, el límite del servicio gratuito o la capacidad de este equipo.
lim-engine-types = Tipos de motor
lim-refresh = Actualizar
lim-refresh-tip = Leer los límites de nuevo ahora
lim-updated = Actualizado a las
lim-refreshing = Actualizando…
lim-refresh-fail = No se pudieron actualizar ahora.
lim-loading = Cargando límites…
lim-unavailable = Este servidor no expone límites de uso.
lim-load-fail = No se pudieron cargar los límites: %e
lim-no-data = Este motor aún no ha informado límites.
lim-none-acp = El agente no ha informado la cuota del plan. Consulte la cuenta del agente.
lim-none-key = El proveedor no informa el gasto de la clave. Consulte el panel del proveedor.
lim-none-free = El servicio gratuito define el consumo permitido y no lo informa.
lim-none-local = El modelo local no tiene cuota de uso. El límite es la capacidad de este equipo.
lim-local-capacity-live = Espacios de generación: { $slots }; activos: { $active }; en espera: { $interactive } interactivos y { $agent } en segundo plano; espera media en cola: { $wait } ms.
lim-w-5h = Ventana de 5 horas
lim-w-weekly = Límite semanal
lim-w-daily = Límite diario
lim-w-requests = Solicitudes
lim-w-tokens = Tokens
lim-w-input = Tokens de entrada
lim-w-output = Tokens de salida
lim-w-plan = Cuota del plan
lim-within = Dentro del límite
lim-close = Cerca del límite
lim-full = Cuota agotada
lim-left = Quedan %n de %t
lim-remaining = Quedan %n
lim-limit = Límite %n
lim-renew = RENUEVA %s
lim-renews-midnight = RENUEVA A MEDIANOCHE
lim-renews-today = RENUEVA A LAS %s

# #3099 — learned skills (agent-authored badge, review, accept)
settings-skills-unavailable = Habilidades no disponibles
settings-skills-unavailable-hint = El servicio de fuentes no respondió.
settings-skills-load-failed = No se pudieron cargar las habilidades: { $error }
settings-skills-empty = Ninguna habilidad instalada
settings-skills-empty-hint = Pega un paquete SKILL.md arriba para enseñar a este bot un procedimiento reutilizable.
settings-skills-count = { $installed } habilidades instaladas, { $learned } aprendidas de ejecuciones
settings-skills-paste-first = Pega primero un documento SKILL.md
settings-skills-importing = Importando…
settings-skills-imported = { $name } importada
settings-skills-import-failed = Error de importación: { $error }
settings-skill-agent-authored = Escrita por el agente
settings-skill-run = Aprendida de la ejecución { $run }
settings-skill-version = Versión { $version }
settings-skill-review = Revisar
settings-skill-review-title = Revisar habilidad aprendida
settings-skill-draft = Documento de la habilidad aprendida
settings-skill-diff-summary = { $added } añadidas, { $removed } eliminadas
settings-skill-diff-truncated = … { $count } líneas más
settings-skill-accept = Aceptar cambios
settings-skill-accepted = { $name } aceptada como versión { $version }
settings-skill-accept-failed = No se pudo aceptar la revisión: { $error }
settings-skill-enabled = Activada
settings-skill-disabled = Desactivada
settings-skill-enable = Activar
settings-skill-disable = Desactivar
settings-skill-remove = Quitar
settings-skill-delete = Eliminar
settings-skill-remove-confirm = ¿Eliminar la habilidad { $name }? No se puede deshacer.
settings-skill-confirm-title = Confirmar
settings-skill-removed = Habilidad { $name } eliminada
settings-skill-remove-failed = No se pudo eliminar la habilidad: { $error }
settings-skill-update-failed = No se pudo actualizar la habilidad: { $error }
settings-skill-close = Cerrar

# Local inference engine card (#3087) — install, verify and reinstall the
# engine that runs on-device models, ported from the gblite shell.
settings-engine-title = Motor local
settings-engine-checking = Comprobando…
settings-engine-loading = Comprobando el motor local…
settings-engine-state-not-installed = No instalado
settings-engine-state-installing = Instalando
settings-engine-state-updating = Actualizando
settings-engine-state-running = En ejecución
settings-engine-state-stopped = Instalado, detenido
settings-engine-state-damaged = Archivos modificados
settings-engine-state-update = Actualización disponible
settings-engine-state-stalled = Sin progreso
settings-engine-state-failed = Error de instalación
settings-engine-needed = Se necesita para usar modelos en este equipo. Descarga de unos { $size } desde { $host }.
settings-engine-install = Instalar el motor local
settings-engine-reinstall = Reinstalar el motor local
settings-engine-update = Actualizar el motor local
settings-engine-verify = Verificar archivos
settings-engine-verifying = Verificando los archivos del motor…
settings-engine-verified = Los archivos del motor coinciden con la instalación.
settings-engine-verified-recorded = Los archivos del motor se registraron como referencia para futuras verificaciones.
settings-engine-build = Versión del motor: { $build }
settings-engine-update-hint = Hay una versión más nueva del motor ({ $build }). Los modelos recientes solo se abren con ella. Descarga de unos { $size } desde { $host }.
settings-engine-damaged-hint = Los archivos del motor cambiaron desde la instalación. Reinstálalo para usar modelos locales.
settings-engine-progress = { $stage } · { $elapsed }
settings-engine-stalled-hint = La instalación no terminó tras { $elapsed }. Puede seguir en segundo plano; recarga la página para comprobarlo.
settings-engine-started = La instalación comenzó. Continúa aunque salgas de esta página.
settings-engine-blocked-running = Ya hay una instalación en curso. Espera a que termine.
settings-engine-blocked-disk = Espacio en disco insuficiente: se necesitan al menos 500 MB.
settings-engine-blocked = La instalación no puede comenzar: { $reason }
settings-engine-start-failed = La instalación no pudo comenzar ({ $code }).
settings-engine-confirm = ¿Descargar unos { $size } desde { $host } e instalar el motor local? Los modelos de este equipo no funcionan sin él.
settings-engine-confirm-update = ¿Descargar unos { $size } desde { $host } y reemplazar el motor local? El modelo en uso se detiene durante el cambio. Si el nuevo motor falla, se restaura el anterior.
settings-engine-confirm-title = Motor local
settings-engine-fail-in-use = El motor en uso no pudo detenerse para el cambio. Cierra otros programas que usen el modelo local e inténtalo de nuevo.
settings-engine-fail-download = Falló la descarga del nuevo motor. El motor anterior sigue instalado.
settings-engine-fail-new = El nuevo motor no pudo iniciar el modelo en uso. Se restauró el motor anterior.
settings-engine-fail-install = No se pudo instalar el motor local. Comprueba la conexión a internet e inténtalo de nuevo.
settings-engine-fail-integrity = Los archivos del motor cambiaron desde la instalación, por lo que no se inició. Reinstala el motor local.
settings-engine-fail-generic = La instalación del motor falló.
settings-engine-fail-reason = Último intento: { $reason }
settings-engine-fail-not-installed = El motor local aún no está instalado.
settings-engine-fail-already = El motor local ya está instalado.
settings-engine-load-failed = No se pudo leer el estado del motor local: { $error }
settings-engine-stage-stopping = Deteniendo el motor en uso…
settings-engine-stage-downloading = Descargando e instalando el motor…
settings-engine-stage-starting = Iniciando el modelo con el nuevo motor…
settings-engine-stopped-hint = Instalado. Se inicia cuando eliges un modelo de este equipo.
settings-engine-running-hint = El motor está en ejecución.

# Starting the chosen local model from the engine card (#3087) — the
# failure sentence names the code a refused start answers with.
settings-engine-start = Iniciar el modelo local
settings-engine-start-again = Iniciar el modelo local de nuevo
settings-engine-starting = Iniciando el modelo local…
settings-engine-start-ok = El modelo local está en ejecución.
settings-engine-model-failed = El modelo local no pudo iniciarse.
settings-engine-start-too-old = El motor es más antiguo que este modelo. Actualiza el motor local y vuelve a iniciarlo.
settings-engine-start-memory = No hay memoria libre suficiente para este modelo. Elige uno más pequeño en esta página.
settings-engine-start-missing = Falta el archivo del modelo en este equipo. Descárgalo de nuevo e inícialo.
settings-engine-start-no-model = Elige primero un modelo de este equipo y vuelve a iniciarlo.
settings-engine-loaded = Modelo cargado: { $model }
settings-oda-activated = { $model } es el modelo de este equipo y está en ejecución.
settings-oda-activated-restart = { $model } es el modelo de este equipo. Reinicia la aplicación para usarlo.
settings-oda-activate-failed = No se pudo activar el modelo. { $reason }
settings-oda-confirm-switch = ¿Cambiar el modelo de este equipo? El motor se reinicia ahora con el modelo nuevo.
settings-sandbox-backends = Backends de comando disponibles
settings-sandbox-saving = Guardando el backend de la sesión…

# #3246 — Vibe limits: the branch policy record (cap / run timeout / price)
# and the per-project run limits the Settings → Vibe panel edits.
settings-vibe-limits-title = Límites de Vibe
settings-vibe-limits-desc = Cuántos proyectos mantiene una rama, cuánto puede durar una ejecución y el precio de un modelo ausente de la tabla de precios. Se guardan en el registro de la rama, no en el entorno.
settings-vibe-limits-cap = Proyectos por tipo
settings-vibe-limits-cap-desc = Cuántos proyectos de un mismo tipo puede mantener esta rama.
settings-vibe-limits-timeout = Tiempo límite de ejecución (segundos)
settings-vibe-limits-timeout-desc = Límite estricto de una ejecución del agente.
settings-vibe-limits-price = Precio por 1M de tokens
settings-vibe-limits-price-desc = Se usa para un modelo sin precio en la tabla.
settings-vibe-limits-range-cap = entre 1 y 100
settings-vibe-limits-range-timeout = entre 30 y 86400 segundos (24 horas)
settings-vibe-limits-range-price = cero o más
settings-vibe-limits-ceiling = Permitido: { $range }
settings-vibe-limits-number = Introduce un número para { $field }.
settings-vibe-limits-out-of-range = { $field } debe ser { $range }.
settings-vibe-limits-save = Guardar límites de la rama
settings-vibe-limits-saving = Guardando…
settings-vibe-limits-saved = Límites de la rama guardados.
settings-vibe-limits-save-fail = No se pudieron guardar los límites: { $error }
settings-vibe-limits-admin-only = Solo un administrador de la organización puede cambiar los límites de la rama.
settings-vibe-limits-forbidden = No tienes permiso para ver ni cambiar estos límites.
settings-vibe-limits-loading = Cargando límites de Vibe…
settings-vibe-limits-load-fail = No se pudieron cargar los límites de Vibe: { $error }
settings-vibe-limits-no-branch = Aún no hay ningún proyecto Vibe, así que los límites de la rama muestran los valores del código. Crea un proyecto para editarlos.
settings-vibe-limits-project-title = Límites del proyecto
settings-vibe-limits-project-desc = Ajustes por proyecto para tiempo límite y precio. El límite de proyectos pertenece a la rama.
settings-vibe-limits-project = Proyecto
settings-vibe-limits-project-none = Aún no hay proyectos
settings-vibe-limits-project-save = Guardar límites del proyecto
settings-vibe-limits-project-saved = Límites del proyecto guardados.

# Assistant › Account and password surface (#3293).
# The assistant settings pages paint Portuguese/English text; the shell maps
# the English value back to one of these keys (A.settingsKeyFor, in
# botui/ui/suite/assistant/modules/01_state.js) so the surface reads in all
# ten locales. Keep the English value identical to the string in
# 09d_settings_profile.js: the index matches by exact text.
settings-account-title = Cuenta
settings-account-subtitle = ¿Quién está usando el asistente?
settings-account-appearance = Cómo apareces en el chat
settings-account-name-placeholder = ¿Cómo quieres que te llamemos?
settings-account-avatar-colour = Color del avatar
settings-account-preview = Vista previa
settings-account-preview-message = Resume esta carta en tres puntos.
settings-account-name = Nombre
settings-account-email = Correo
settings-account-access = Acceso
settings-account-created = Creado en el primer arranque de este equipo
settings-account-save-fail = No se pudo guardar tu perfil.
settings-account-role-user = Usuario
settings-account-swatch-graphite = Grafito
settings-account-swatch-accent = Acento
settings-password-change = Cambiar contraseña
settings-password-current = Contraseña actual
settings-password-new = Nueva contraseña
settings-password-confirm = Confirma la nueva contraseña
settings-password-hint = Al menos 8 caracteres, con una letra mayúscula, una minúscula, un número y un símbolo. Las demás sesiones se cerrarán.
settings-password-show = Mostrar contraseñas
settings-password-changed = Contraseña cambiada. Usa la nueva la próxima vez que entres.
settings-password-changed-mailboxes = Contraseña actualizada para el inicio de sesión y { $count } buzón(es).
settings-password-error-too-short = La nueva contraseña necesita al menos 8 caracteres.
settings-password-error-too-long = La nueva contraseña puede tener como máximo 128 caracteres.
settings-password-error-needs-lowercase = La nueva contraseña necesita una letra minúscula.
settings-password-error-needs-uppercase = La nueva contraseña necesita una letra mayúscula.
settings-password-error-needs-digit = La nueva contraseña necesita un número.
settings-password-error-needs-symbol = La nueva contraseña necesita un símbolo, como ! o #.
settings-password-error-unchanged = La nueva contraseña debe ser distinta de la actual.
settings-password-error-current-wrong = La contraseña actual no es correcta.
settings-password-error-refused = El directorio rechazó esta contraseña. Elige otra.
settings-password-error-directory-unavailable = El servicio de contraseñas no está disponible ahora. Inténtalo de nuevo en un momento.
settings-password-error-not-saved = No se pudo guardar la nueva contraseña.
settings-password-error-mismatch = La nueva contraseña y su confirmación no coinciden.
settings-password-error-generic = No se pudo cambiar la contraseña. Inténtalo de nuevo.

# #3363 — suite audit: explicit empty/denied/unavailable states and mobile recovery.
settings-profile-saved = Perfil actualizado

# Hardcoded UI strings moved to the catalogue (#i18n gate)
settings-theme-default = default
error-save-failed = No se pudieron guardar los cambios.
settings-ai-pair-qr-alt = Código QR de emparejamiento
settings-ai-pair-open = Abrir página de emparejamiento
settings-ai-pair-expires = El código expira en { $minutes } minutos.
settings-pair-device-title = Emparejar un dispositivo
settings-pair-device-desc = Genera un código QR o un código corto para iniciar sesión en otro dispositivo sin escribir tu contraseña.
settings-pair-device-action-title = Iniciar sesión en otro dispositivo
settings-pair-device-action-desc = Abre la página de inicio de sesión en ese dispositivo y escanea el código QR o introduce el código de abajo.
settings-pair-device-start = Generar código
settings-pair-device-regenerate = Generar código nuevo
settings-pair-device-code-label = Código de emparejamiento
settings-pair-device-open = Abrir página de emparejamiento
settings-pair-device-expires = El código expira en { $minutes } minutos.
settings-pair-device-expired = Este código expiró. Genera uno nuevo.
settings-pair-device-inactive = Este código ya no está activo. Comprueba el otro dispositivo.
settings-pair-device-claimed = Dispositivo emparejado. El otro dispositivo ya inició sesión.
settings-pair-device-error = No se pudo generar un código de emparejamiento: { $error }
settings-pair-device-unavailable = El emparejamiento no está disponible ahora.
settings-pair-device-qr-alt = Código QR para emparejar un dispositivo
settings-pair-device-cancel = Cancelar solicitud
settings-pair-device-approved = Solicitud aprobada. Esperando al otro dispositivo.
settings-pair-device-denied = Solicitud de emparejamiento denegada.
settings-pair-device-cancelled = Solicitud de emparejamiento cancelada.
settings-pair-device-request-device = Dispositivo solicitante: { $device }
settings-pair-device-purpose = Propósito: { $purpose }

# Settings MVP: app permissions, directory policy, account preferences (#4773)
settings-app-permissions-title = Permisos de apps
settings-app-permissions-subtitle = Apps en las que el asistente puede actuar sin preguntar de nuevo. Revoca un permiso para exigir aprobación la próxima vez.
settings-app-permissions-list-title = Permisos concedidos
settings-app-permissions-hint = Revocar elimina el permiso guardado; la próxima acción volverá a pedir consentimiento.
settings-app-permissions-loading = Cargando permisos de apps…
settings-app-permissions-scope-always = Siempre
settings-app-permissions-scope-run = Esta ejecución
settings-app-permissions-scope-workspace = Este espacio de trabajo
settings-app-permissions-scope-conversation = Esta conversación
settings-app-permissions-revoked-status = Revocado
settings-app-permissions-active = Activo
settings-app-permissions-expired = Caducado
settings-app-permissions-no-expiry = Sin vencimiento
settings-app-permissions-expires = Vence el {date}
settings-app-permissions-empty = No hay permisos de apps guardados para tu cuenta.
settings-app-permissions-scope = Ámbito
settings-app-permissions-revoke = Revocar
settings-app-permissions-denied = No tienes permiso para ver los permisos de apps.
settings-app-permissions-sign-in = Vuelve a iniciar sesión para gestionar los permisos de apps.
settings-app-permissions-error = Los permisos de apps no están disponibles ahora. Inténtalo de nuevo.
settings-app-permissions-revoking = Revocando permiso…
settings-app-permissions-revoked = Permiso revocado. La próxima acción volverá a pedir consentimiento.
settings-app-permissions-not-found = Ese permiso ya no existe.
settings-app-permissions-revoke-failed = No se pudo revocar el permiso. Inténtalo de nuevo.
settings-directory-policy-title = Política del directorio
settings-directory-policy-subtitle = Reglas de contraseña aplicadas por el directorio de identidades y política de MFA vigente.
settings-directory-policy-open-directory = Abrir consola del directorio
settings-directory-policy-password-title = Política de contraseñas
settings-directory-policy-password-desc = Guardar envía estas reglas al directorio de identidades y las usa la próxima vez que se establezca una contraseña.
settings-directory-policy-min-length = Longitud mínima
settings-directory-policy-max-length = Longitud máxima
settings-directory-policy-require-lowercase = Exigir letras minúsculas
settings-directory-policy-require-uppercase = Exigir letras mayúsculas
settings-directory-policy-require-digit = Exigir un número
settings-directory-policy-require-symbol = Exigir un símbolo
settings-directory-policy-max-length-note = El directorio no tiene campo de longitud máxima; el máximo lo aplica General Bots al establecer una contraseña.
settings-directory-policy-save = Guardar política de contraseñas
settings-directory-policy-mfa-title = Autenticación multifactor
settings-directory-policy-mfa-desc = Política de MFA efectiva leída de la política de inicio de sesión del directorio.
settings-directory-policy-loading = Cargando política del directorio…
settings-directory-policy-mfa-note = La MFA es de solo lectura aquí a propósito: imponerla antes de que las cuentas registren un factor puede bloquearlas. Cámbiala en la consola del directorio.
settings-directory-policy-unavailable = La política de MFA del directorio no está disponible.
settings-directory-policy-yes = Sí
settings-directory-policy-no = No
settings-directory-policy-unknown = Desconocido
settings-directory-policy-mfa-force = MFA obligatorio
settings-directory-policy-mfa-second = Segundos factores
settings-directory-policy-mfa-multi = Múltiples factores
settings-directory-policy-source-directory = Política del directorio
settings-directory-policy-source-local = Valores predeterminados locales (directorio no disponible)
settings-directory-policy-source-unavailable = No disponible
settings-directory-policy-denied = Se requiere acceso de administrador para la política del directorio.
settings-directory-policy-sign-in = Vuelve a iniciar sesión para ver la política del directorio.
settings-directory-policy-load-failed = No se pudo cargar la política del directorio.
settings-directory-policy-invalid-min = La longitud mínima debe ser al menos 8.
settings-directory-policy-invalid-max = La longitud máxima debe estar entre el mínimo y 128.
settings-directory-policy-invalid-classes = Exige al menos una clase de caracteres.
settings-directory-policy-saving = Guardando política de contraseñas…
settings-directory-policy-saved = Política de contraseñas guardada.
settings-directory-policy-invalid = El directorio rechazó estas reglas. Comprueba los valores e inténtalo de nuevo.
settings-directory-policy-save-failed = No se pudo guardar la política de contraseñas. Inténtalo de nuevo.
settings-preferences-saved = Guardado en tu cuenta.
settings-preferences-save-failed = No se pudieron guardar tus preferencias. Inténtalo de nuevo.
settings-preferences-load-failed = No se pudieron cargar las preferencias guardadas; se mantienen las opciones de este navegador.

# #4638 — paired device revocation in Settings → Security.
settings-pair-device-list-title = Dispositivos emparejados
settings-pair-device-list-empty = No hay dispositivos emparejados.
settings-pair-device-unknown = Dispositivo desconocido
settings-pair-device-purpose-login = Inicio de sesión en el navegador
settings-pair-device-purpose-free-ai = Enrutador de IA gratuito
settings-pair-device-last-seen = Visto por última vez: { $time }
settings-pair-device-revoke = Revocar
settings-pair-device-revoked = Dispositivo revocado.
settings-pair-device-load-failed = No se pudieron cargar los dispositivos emparejados.
