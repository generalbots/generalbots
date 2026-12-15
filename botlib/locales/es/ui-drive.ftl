# =============================================================================
# General Bots — es — Drive and files
#
# Split from ui.ftl (#2087). English is the source of truth: author keys in
# botlib/locales/en/ and never define the same key in two files.
# =============================================================================

# -----------------------------------------------------------------------------
# Drive / Files
# -----------------------------------------------------------------------------
drive-title = Archivos
drive-upload = Subir
drive-new-folder = Nueva Carpeta
drive-empty = Sin archivos aún. ¡Sube algo!
drive-search = Buscar archivos...
drive-sort-name = Nombre
drive-sort-date = Fecha
drive-sort-size = Tamaño
drive-sort-type = Tipo
drive-view-grid = Vista de Cuadrícula
drive-view-list = Vista de Lista
drive-selected = { $count ->
    [one] { $count } item selected
   *[other] { $count } items selected
}
drive-file-size = { $size ->
    [bytes] { $value } B
    [kb] { $value } KB
    [mb] { $value } MB
    [gb] { $value } GB
   *[other] { $value } bytes
}
drive-drop-files = Arrastra archivos aquí para subir

# Drive translations
drive-my-drive = mi unidad
drive-shared = compartido conmigo
drive-recent = Reciente
drive-starred = Destacado
drive-trash = basura
drive-loading-storage = Cargando almacenamiento...
drive-storage-used = { $used } de { $total } usados
drive-empty-folder = Esta carpeta está vacía

# Drive → Use in chat (#2568)
drive-use-in-chat = Usar en el chat
drive-use-in-chat-preparing = Preparando %n…
drive-use-in-chat-attached = Archivo adjuntado a la conversación: %n
drive-use-in-chat-failed = No se pudo adjuntar el archivo a la conversación.
drive-use-in-chat-timeout = Abra el chat para adjuntar el archivo.
# Recepción de elementos compartidos (destino de compartir PWA)
drive-share-intake-title = Guardar archivos compartidos en Drive
drive-share-intake-intro = Revisa los elementos compartidos a continuación y guárdalos en tu Drive. Es posible que debas iniciar sesión antes de guardar.
drive-share-intake-heading = Elementos compartidos
drive-share-intake-loading = Cargando elementos compartidos…
drive-share-intake-auth-hint = Si falla el guardado, inicia sesión en General Bots e inténtalo de nuevo. Los archivos compartidos se almacenan temporalmente en este navegador hasta que se guarden o se eliminen.
drive-share-intake-save = Guardar en Drive
drive-share-intake-open-drive = Abrir Drive
drive-share-intake-no-shared = No se encontraron archivos compartidos. Aún puedes abrir Drive y subirlos manualmente.
drive-share-intake-no-files = No se compartieron archivos.
drive-share-intake-text-shown = Texto/enlace compartido mostrado arriba.
drive-share-intake-unavailable = no disponible
drive-share-intake-read-error = No se pudieron leer los elementos compartidos.
drive-share-intake-read-failed = No se pudieron leer los archivos compartidos. Abre Drive para subirlos manualmente.
drive-share-intake-sign-in-required = Debes iniciar sesión para guardar archivos en Drive.
drive-share-intake-uploading = Subiendo
drive-share-intake-saved = Archivos guardados en Drive.
drive-share-intake-saved-partial = Algunos archivos no se pudieron guardar. Puedes volver a intentarlo.

# semantic i18n key (#2542)
drive-my-files = Mis archivos
drive-root-tab = Raíz

# semantic i18n key (#2542)
drive-loading-files = Cargando archivos...

# semantic i18n key (#2542)
drive-drop-hint = Suelta archivos o carpetas aquí para subirlos

# semantic i18n key (#2542)
drive-search-all-placeholder = Buscar en todos los archivos…
drive-search-all-aria-label = Buscar en todos los archivos por nombre y contenido

# -----------------------------------------------------------------------------
# #2328 — loading / empty / error state copy
# -----------------------------------------------------------------------------
drive-starred-empty-title = Ningún archivo destacado
drive-starred-empty-desc = Destaca cualquier archivo, o usa su menú ⋮, para tenerlo a un clic.
drive-shared-empty-title = Ningún archivo compartido
drive-shared-empty-desc = Los archivos compartidos contigo aparecen aquí. Comparte uno tuyo para iniciar una revisión.
drive-list-error-title = No se pudo cargar esta lista
drive-list-error-desc = Drive no respondió a tiempo. Comprueba tu conexión e inténtalo de nuevo.
drive-file-too-big = exceeds the 75 MB per-file Drive limit
drive-upload-summary-failed = {done} uploaded, {failed} failed
drive-upload-not-completed = Upload not completed
drive-upload-target-fixed = La carga continúa en { $path }. Cambiar de carpeta no cambia el destino.
drive-close = Close

# Shared folder grant (#3033, #3100)
drive-recipient-email = Correo del destinatario
drive-permission = Permiso
drive-shared-with = Compartido con { $recipient } como { $role }.

# Shared folder grant roles (#3033, #3100)
drive-can-edit = Puede editar
drive-can-view = Puede ver

# Attach from Drive in the composer (#3290)
assistant-attach-from-drive = Adjuntar desde Drive
drive-picker-title = Adjuntar desde Drive
drive-picker-search = Buscar en esta carpeta
drive-picker-loading = Cargando…
drive-picker-empty = Esta carpeta está vacía.
drive-picker-no-match = Ningún archivo coincide con la búsqueda.
drive-picker-list-error = No se pudo listar Drive
drive-picker-attaching = Adjuntando
drive-picker-attach-error = No se pudo adjuntar
drive-picker-folder = carpeta
drive-picker-too-big = Archivo demasiado grande (límite de 50 MB por archivo)
drive-picker-no-target = El cuadro de mensaje no está disponible.

# #3291 — inline version history and share links in the Drive views
drive-versions-failed = No se pudo cargar el historial de versiones.
drive-versions-restore-failed = No se pudo restaurar esta versión.
drive-version-restored = Versión restaurada
drive-link-copied = Enlace copiado al portapapeles
drive-copy-failed = No se pudo copiar el enlace al portapapeles.
drive-link-failed = No se pudo crear el enlace para compartir.
drive-share-link-title = Enlace para compartir

# #3730 — next bounded page of immediate children
drive-load-more = Cargar más

# #3718 — derived Office artifact classification
artifact-classification-downgrade = Etiqueta mostrada; la marca de agua completa se aplica a la vista previa y a la exportación.
artifact-classification-missing = El documento de origen no tiene clasificación; la vista previa no está disponible.
artifact-classification-expired = Esta vista previa alojada ha caducado. Vuelva a abrir el documento de origen para obtener una nueva.
artifact-classification-level-public = Público
artifact-classification-level-internal = Interno
artifact-classification-level-confidential = Confidencial
artifact-classification-level-restricted = Restringido
artifact-classification-unknown = La clasificación de origen no se reconoce; el artefacto no se produjo.
artifact-classification-view-denied = No tiene permiso para ver este documento.
artifact-classification-expiry-missing = Una exportación temporal necesita una política de caducidad antes de generarse.
artifact-classification-label-missing = Falta la etiqueta de clasificación de origen; el artefacto no se produjo.
artifact-classification-label-missing-alt = Pida al propietario del documento que establezca la etiqueta de clasificación y vuelva a intentarlo.
artifact-classification-search-excerpt = Un extracto de búsqueda eliminaría la etiqueta y la marca de agua obligatorias.
artifact-classification-search-excerpt-alt = Abra la vista previa etiquetada en lugar de indexar un extracto.
artifact-classification-reshare-policy = La política de origen no permite volver a compartir este derivado.
artifact-classification-reshare-audience = La política de origen no registra una audiencia aprobada para este derivado.
artifact-classification-print-denied = Imprimir es un permiso independiente de ver o exportar.
artifact-classification-download-denied = Una copia duradera requiere permiso explícito de descarga.
artifact-classification-export-denied = Exportar es un permiso independiente de ver, imprimir o volver a compartir.
artifact-classification-export-policy = La política de clasificación de origen no autoriza la exportación.
artifact-classification-export-policy-alt = Pida al propietario del documento una copia aprobada para exportación.
