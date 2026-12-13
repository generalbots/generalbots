# Assistant shell — chrome, chat, consent, Drive and Sources (#3293)
#
# Spanish. The shell rewrites `.` to `-` before reading the catalogue
# (modules/01_state.js, A.t), so these ids are the dashed form of the
# `assistant.x` / `settings.x` keys the modules call.

# ─── Sidebar, chat header, composer

assistant-new-chat = Nuevo chat
assistant-search = Buscar…
assistant-drive = Drive
assistant-settings = Configuración
assistant-placeholder = ¿Cómo puedo ayudarte?
assistant-good-morning = Buenos días
assistant-good-afternoon = Buenas tardes
assistant-good-evening = Buenas noches
assistant-today = Hoy
assistant-yesterday = Ayer
assistant-earlier = Anterior
assistant-untitled = Sin título
assistant-user = Usuario
assistant-copy = Copiar
assistant-copied = Copiado
assistant-wrap = Ajustar línea
assistant-code-lang = Código
assistant-text-lang = Texto
assistant-nowrap = Sin ajuste
assistant-rename = Renombrar
assistant-delete = Eliminar
assistant-delete-confirm = ¿Eliminar esta conversación?
assistant-connected = Conectado
assistant-connecting = Conectando…
assistant-disconnected = Desconectado
assistant-on-this-computer = en este equipo
assistant-on-your-network = en tu red
assistant-external = externo
assistant-send = Enviar
assistant-stop = Detener la generación
assistant-attach = Adjuntar archivo
assistant-sign-out = Cerrar sesión
assistant-drive-error = No se pudo cargar Drive.
assistant-reasoning = Razonamiento
assistant-thinking = Pensando…
assistant-thought-for = Pensado durante
assistant-reconnecting = Reconectando…
assistant-reconnected = Conexión restablecida
assistant-scroll-bottom = Ir al final
assistant-sources = Fuentes
assistant-details = Detalles
assistant-tool-unavailable = Herramienta no disponible en esta edición
assistant-save-send = Guardar y enviar
assistant-wait-response = Espera a que termine la respuesta
assistant-cancel = Cancelar
assistant-confirm-continue = Continuar
assistant-export = Exportar
assistant-export-md = Exportar Markdown
assistant-export-error = No se pudo exportar la conversación
assistant-print = Imprimir / PDF

# ─── Errors

assistant-error-generic = Se produjo un error. Inténtalo de nuevo.
assistant-error-model-unreachable = No se pudo contactar con el modelo de lenguaje.
assistant-error-model-auth = Se rechazaron las credenciales del modelo.
assistant-error-model-rate-limited = El modelo está limitando las solicitudes. Espera un momento.
assistant-error-model-error = El modelo devolvió un error.
assistant-error-timeout = La solicitud ha caducado.
assistant-error-context-exceeded = Esta conversación es más larga de lo que el modelo puede leer de una vez. Inicia una conversación nueva o envía un archivo más pequeño.
assistant-open-model-settings = Abrir los ajustes del modelo
assistant-retry = Reintentar
assistant-load-error = No se pudo cargar esta conversación.

# ─── Consent and the Virtual Machine permission cards

assistant-consent-title = Solicitud de permiso
assistant-consent-allow = Permitir una vez
assistant-consent-deny = Denegar
assistant-consent-granted = Permitido
assistant-consent-denied = Denegado
assistant-consent-failed = No se pudo registrar la decisión
assistant-consent-expired = Esta solicitud ha caducado.
assistant-consent-forbidden = Esta decisión no se pudo registrar aquí.
assistant-consent-open-row = Solicitud abierta
assistant-vm-agent-chat = Asistente
assistant-vm-wants-file-read = { $agent } quiere leer un archivo en la máquina virtual
assistant-vm-wants-file-write = { $agent } quiere modificar un archivo en la máquina virtual
assistant-vm-wants-file-delete = { $agent } quiere eliminar un archivo en la máquina virtual
assistant-vm-wants-browser = { $agent } quiere acceder a internet desde la máquina virtual
assistant-vm-wants-network = { $agent } quiere instalar paquetes de internet en la máquina virtual
assistant-vm-wants-drive-save = { $agent } quiere guardar archivos de la máquina virtual en tu Drive
assistant-vm-wants-external-save = { $agent } quiere enviar archivos de la máquina virtual a una unidad externa ({ $provider })
assistant-vm-repair = Versión corregida del programa
assistant-vm-background = Se ejecuta en segundo plano
assistant-vm-language = Idioma:
assistant-vm-packages = Instalaciones desde internet:
assistant-vm-from = De:
assistant-vm-protected = Esta solicitud afecta a las credenciales del agente: solo se puede permitir una vez.
assistant-vm-allow-once = Permitir una vez
assistant-vm-allow-conversation = Permitir en esta conversación
assistant-vm-allow-all = Permitir todo
assistant-vm-deny = Denegar
assistant-vm-allowed-once = Permitido una vez
assistant-vm-allowed-conversation = Permitido en esta conversación
assistant-vm-allowed-all = Permiso total en esta conversación
assistant-vm-chip = Permiso total: { $agent }
assistant-vm-revoke = Revocar
assistant-vm-revoked = Permiso total revocado
assistant-vm-agent-chat-subject = El asistente
assistant-vm-agent-subject = { $name }
assistant-vm-send-head = Confirmación
assistant-vm-send-confirm = Enviar ahora cancela la solicitud de permiso abierta. ¿Enviar de todos modos?
assistant-vm-send-go = Enviar
assistant-vm-send-back = Volver a la solicitud
assistant-vm-kicker = Necesita tu permiso
assistant-vm-where = Dónde:
assistant-vm-where-vm = Máquina virtual
assistant-vm-dest = Destino:
assistant-vm-where-drive = tu Drive
assistant-vm-where-external = unidad externa ({ $provider })
assistant-vm-all-note = Permitir todo: cada acción de este agente en esta conversación, solo dentro de la máquina virtual.
assistant-vm-outside-note = Sale de la máquina virtual: «Permitir todo» no cubre esta acción.
assistant-vm-denied = Denegado por ti: no se ejecutó nada
assistant-vm-shown-typing = { $title }. Pulsa Alt+P para responder.
assistant-vm-still-open = La solicitud de permiso sigue abierta.
assistant-vm-esc-open = Hay una solicitud de permiso abierta. Elige una opción; «Denegar» no ejecuta nada.
assistant-vm-waiting-row = Esperando tu permiso
assistant-vm-all-scope = solo dentro de la máquina virtual

# ─── Settings chrome

settings-back = Volver a la conversación
settings-model = Modelo
settings-agent-runtime = Modo Agente
settings-current-model = Modelo actual
settings-bg-opacity = Opacidad
settings-bg-scale = Escala
settings-frost = Capa de escarcha (desenfoque)
settings-slider-reset = Predeterminado
settings-retry = Reintentar
settings-text-small = Pequeño
settings-text-default = Predeterminado
settings-text-large = Grande
settings-text-xlarge = Muy grande
settings-preview-windowed = Suite con ventanas
settings-preview-windowed-title = Suite con ventanas (vista previa)
settings-preview-windowed-desc = Abre el gestor de ventanas clásico de la suite con el Chat en una ventana y todas las aplicaciones disponibles. El asistente sigue siendo tu opción predeterminada.
settings-preview-windowed-open = Abrir la suite con ventanas
assistant-agent-label = Agente
assistant-agent-on-tip = Agente activado: el asistente puede ejecutar comandos en este equipo
assistant-agent-off-tip = Agente desactivado: el asistente responde solo con texto
assistant-agent-unavailable = El modo Agente no está disponible en este equipo. Consulta lo necesario en Configuración › Modelo › Agente de suscripción.

# ─── Drive

drive-name = Nombre
drive-size = Tamaño
drive-modified = Modificado
drive-root = Drive
drive-loading = Cargando...
drive-empty-title = Aún no hay archivos
drive-empty-desc = Sube archivos con el botón de arriba o arrástralos aquí.
drive-empty-search-title = Nada encontrado
drive-empty-search-desc = Ningún archivo con «{ $query }» en el nombre.
drive-empty-inbox-desc = Los archivos que adjuntes en una conversación aparecen aquí.
drive-empty-desc-long = Sube archivos con el botón de arriba o arrástralos aquí. Después úsalos en una conversación.
drive-empty-limit = PDF · WORD · EXCEL · IMÁGENES · HASTA
drive-error-title = Error al cargar
drive-error-desc = Comprueba la conexión e inténtalo de nuevo.
drive-uploading = Subiendo...
drive-upload-done = Subida completada
drive-replaced = reemplazado
drive-upload-failed = falló
drive-upload-failed-title = Subida no completada
drive-search-empty = No se encontraron resultados
drive-folder-prompt = Nombre de la nueva carpeta:
drive-folder-error = No se pudo crear la carpeta
drive-folder-exists = Ya existe un elemento con ese nombre
drive-delete-confirm = Eliminar
drive-rename-exists = Ya existe un elemento con ese nombre
drive-rename-error = Error al renombrar
drive-download-error = Error en la descarga
drive-preview-error = Error en la vista previa
drive-fetching = Cargando archivo...
drive-attached = Archivo adjuntado a la conversación
drive-chat-attachments = Adjuntos del chat
drive-conversation-files = Archivos de la conversación
drive-storage-unavailable = El almacenamiento no está disponible en este momento.
drive-version-history = Historial de versiones
drive-share-link = Copiar enlace para compartir
drive-copy-link = Copiar enlace
drive-versions-loading = Cargando versiones...
drive-versions-empty = No hay versiones anteriores registradas. Las versiones se guardan automáticamente al sobrescribir un archivo.
drive-versions-restore = Restaurar
drive-versions-restored = Versión restaurada
drive-versions-denied = No tienes permiso para ver el historial de este archivo.
drive-versions-restore-denied = No tienes permiso para restaurar esta versión.
drive-link-creating = Creando enlace...
drive-link-denied = No tienes permiso para compartir este archivo.
attach-pdf-no-preview = La vista previa de PDF no está disponible en este navegador.
attach-pasted-text = texto-pegado
attach-unavailable = Contenido no disponible
panel-close = Cerrar panel
suggestion-remove = Quitar sugerencia
key-models-empty = El proveedor no devolvió ningún modelo.
key-models-no-match = No hay ningún modelo con ese nombre.

# ─── Sources (MCP servers and Agent Skills)

settings-sources = Fuentes
settings-sources-heading = Servidores y habilidades
settings-sources-desc = Lo que este asistente puede usar en cada conversación: servidores MCP que añaden herramientas y habilidades del agente que añaden procedimientos.
settings-sources-mcp-title = Servidores MCP
settings-sources-mcp-hint = Servidores que el agente puede usar mediante el Model Context Protocol; cada uno añade herramientas y recursos de interfaz.
settings-sources-loading-mcp = Cargando servidores MCP…
settings-sources-mcp-empty = No hay servidores MCP registrados
settings-sources-mcp-empty-hint = Añade un servidor MCP en la aplicación Fuentes para dar más herramientas al agente.
settings-sources-mcp-count = %n configurados
settings-sources-active = Activo
settings-sources-inactive = Desactivado
settings-sources-enable = Activar
settings-sources-disable = Desactivar
settings-sources-tool-single = %n herramienta
settings-sources-tool-count = %n herramientas
settings-sources-skills-title = Habilidades del agente
settings-sources-skills-hint = Pega un paquete SKILL.md para enseñar a este bot un procedimiento reutilizable.
settings-sources-skills-placeholder = Pega un documento SKILL.md
settings-sources-skills-import = Importar habilidad
settings-sources-loading-skills = Cargando habilidades…
settings-sources-skills-empty = No hay habilidades instaladas
settings-sources-skills-empty-hint = Importa arriba el primer documento SKILL.md.
settings-sources-skills-count = %n instaladas
settings-sources-agent = Del agente
settings-sources-importing = Importando…
settings-sources-imported = %n importados
settings-sources-import-failed = Error al importar: %n
settings-sources-paste-first = Pega primero un documento SKILL.md
settings-sources-toggled = %n actualizados
settings-sources-toggle-failed = Error al actualizar: %n
settings-sources-remove = Quitar
settings-sources-removed = %n eliminados
settings-sources-remove-failed = Error al eliminar: %n
settings-sources-remove-confirm = ¿Eliminar la habilidad %n? No se puede deshacer.
settings-sources-unavailable = Fuentes no disponibles
settings-sources-unavailable-hint = El servicio de fuentes no respondió.
settings-sources-load-failed = No se pudo cargar: %n

# ─── Machine, patterns and file kinds

assistant-loading = Cargando…
file-kind-archive = Archivo comprimido
file-kind-data-json = Datos (JSON)
file-kind-presentation-pptx = Presentación (PPTX)
file-kind-spreadsheet-ods = Hoja de cálculo (ODS)
file-kind-spreadsheet-xlsx = Hoja de cálculo (XLSX)
file-kind-text = Texto
file-kind-text-document-odt = Documento de texto (ODT)
machine-configure = Configurar agentes
machine-disk-used = Disco usado
machine-image = Imagen
machine-no-accounts = No hay ningún agente de suscripción conectado.
machine-no-activity = No hay operaciones en esta sesión.
machine-no-snaps = No hay puntos de restauración.
machine-snap-count = Puntos de restauración
machine-snaps-off = Puntos de restauración no disponibles.
memory-delete = Eliminar
pattern-none = Ninguno
quota-no-usage-30-days = Sin uso en los últimos 30 días.
shell-sidebar = Barra lateral
stay-on-local-model = Mantener el modelo local
vm-reason-file-not-found = Archivo no encontrado en Drive
vm-reason-too-large = Archivo por encima del límite de 100 MB
vm-verb-drive-save = Guardar en Drive
vm-verb-external-save = Enviar a una unidad externa
vm-verb-file = Archivo

# ─── Login recovery and file naming (carried over from the original file)

login-recovery-save = Guardar e iniciar sesión
login-recovery-saving = Guardando…
login-recovery-back = Volver al inicio de sesión
download-failed = Error al descargar
no-file-named = Ningún archivo con “{$q}” en su nombre.

# ─── Shared keys with a shell-specific wording

assistant-shell-conversations = Conversaciones
assistant-shell-machine = Máquina virtual
assistant-shell-close = Cerrar
assistant-drive-close = Cerrar
assistant-drive-folders = Carpetas

# Composer (#3293)
assistant-engine = Engine
assistant-enter-sends = Enter envía · Shift+Enter añade una línea
assistant-use-drive-file = Usar un archivo de Drive

# #3363 — suite audit: explicit empty/denied/unavailable states and mobile recovery.
assistant-auth-retry = Reconectando con tu espacio de trabajo. Reintento automático: revisa la conexión.

# #3363 — suite audit: explicit empty/denied/unavailable states and mobile recovery.
assistant-title = Asistente
