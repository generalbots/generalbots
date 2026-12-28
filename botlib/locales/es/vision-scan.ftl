# #4001 — Vision: reabrir una exploración de varias páginas por ID de trabajo

vision-scan-heading = Escanear documento
vision-scan-subtitle = Reabre una exploración de varias páginas por ID de trabajo sin volver a subirla.
vision-scan-choose = Escanear documento
vision-scan-new = Nueva exploración…
vision-scan-new-hint = Vuelve a subir el archivo e inicia un nuevo trabajo en el servidor.
vision-scan-hint = PDF, PNG, JPEG, GIF, WEBP o TIFF de hasta 32 MB. Las exploraciones de varias páginas se ejecutan en el servidor; reabre una por ID de trabajo sin volver a subirla.
vision-scan-reopen-label = Reabrir un trabajo por ID
vision-scan-reopen-placeholder = Pega un ID de trabajo
vision-scan-reopen = Reabrir
vision-scan-retry-status = Reintentar estado
vision-scan-recent-heading = Trabajos de documentos recientes
vision-scan-status-queued = En cola
vision-scan-status-running = Escaneando páginas
vision-scan-status-completed = Exploración completada
vision-scan-complete-with-failures = Completada con páginas fallidas
vision-scan-status-failed = Exploración fallida
vision-scan-status-expired = Ya no está disponible
vision-scan-status-read-failed = Estado no disponible
vision-scan-status-unknown = No registrado
vision-scan-status-waiting = Esperando el trabajo
vision-scan-status-submitting = Enviando…
vision-scan-status-submit-failed = Envío fallido
vision-scan-status-submit-unknown = Envío no confirmado
vision-scan-status-invalid-id = ID de trabajo no válido
vision-scan-page-status-completed = Capa de texto
vision-scan-page-status-ocr-completed = OCR
vision-scan-page-status-failed = Fallida
vision-scan-output-text = Texto
vision-scan-output-markdown = Markdown
vision-scan-output-json = JSON
vision-scan-pages = {reported} de {total} páginas
vision-scan-pages-heading = Páginas
vision-scan-page = Página {page}
vision-scan-page-blocks = {count} bloque(s)
vision-scan-failed-pages = Páginas fallidas: {pages}
vision-scan-total-pages = {count} página(s)
vision-scan-failed-count = {count} fallidas
vision-scan-no-outputs = Todavía no se devolvió texto, Markdown ni JSON para este trabajo.
vision-scan-copy = Copiar
vision-scan-copied = Copiado al portapapeles
vision-scan-copy-failed = No se pudo copiar la salida
vision-scan-job-id = Trabajo {id}
vision-scan-untitled = Documento
vision-scan-partial = Algunas páginas fallaron. Las salidas siguientes cubren solo las páginas que se completaron; este documento no está completo.
vision-scan-expired = El trabajo {id} ya no está disponible.
vision-scan-expired-hint = El servidor mantiene en memoria un número limitado de trabajos de documentos y los descarta al reiniciar o cuando la cola se llena. Nada se reprocesó automáticamente; elige Nueva exploración para volver a subir el documento.
vision-scan-read-failed = No se pudo leer el estado del trabajo. No se hizo un nuevo envío.
vision-scan-waiting-hint = El envío aún se está confirmando. Esta página sigue consultando la lista de trabajos sin volver a subir el archivo.
vision-scan-submit-unknown-hint = La red se cortó antes de que el servidor confirmara el trabajo. Puede que siga en ejecución; Reintentar estado consulta los trabajos recientes sin volver a subir.
vision-scan-recent-failed = No se pudieron cargar los trabajos de documentos recientes.
vision-scan-empty = No hay exploraciones de documentos registradas.
vision-scan-file-type = Elige un PDF o una imagen (PNG, JPEG, GIF, WEBP, TIFF).
vision-scan-file-size = Archivo demasiado grande (máx. 32 MB).
vision-scan-file-read-failed = No se pudo leer el archivo.
vision-scan-reading = Leyendo el archivo…
vision-scan-invalid-id = ID de trabajo no válido

# CI i18n remediation
vision-tab-barcodes = Read codes

# #4788 — Vision MVP: explicit unsupported modes and honest permission/error states
vision-mode-notice-unsupported = El reconocimiento de este modo aún no está disponible en este servidor. Sube una imagen para registrar evidencia verificable y un resultado no compatible explícito.
vision-analysis-sign-in = Inicia sesión para analizar imágenes.
vision-analysis-forbidden = No tienes permiso para analizar imágenes.
vision-analysis-invalid-image = El servidor no pudo leer este archivo como una imagen compatible.
vision-analysis-rate-limited = Demasiadas solicitudes. Espera un momento e inténtalo de nuevo.
vision-history-sign-in = Inicia sesión para ver tu historial de análisis.
vision-history-forbidden = No tienes permiso para ver este historial de análisis.
vision-review-sign-in = Inicia sesión para reabrir este análisis.
vision-review-forbidden = No tienes permiso para reabrir este análisis.
vision-review-not-found = Este análisis ya no está disponible.
vision-review-load-failed = No se pudo reabrir este análisis. Revisa tu conexión e inténtalo de nuevo.

# Barcode list labels (#4788)
vision-barcode-list-label = Códigos detectados
vision-barcode-empty = No se encontró ningún código de barras en la imagen
