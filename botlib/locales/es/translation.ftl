# =============================================================================
# General Bots — es — espacio de traducción (#3096)
#
# English is the source of truth: botlib/locales/en/translation.ftl owns the
# keys; this file only translates them, never invents one.
# =============================================================================

# -----------------------------------------------------------------------------
# Estructura
# -----------------------------------------------------------------------------
translation-title = Traducción
translation-subtitle = Traduce un documento, revisa cada segmento y aprueba una versión.
translation-refresh = Actualizar
translation-new-draft = Nuevo borrador
translation-review = Revisión
translation-drafts = Borradores
translation-drafts-empty = Todavía no hay borradores.
translation-segments = Segmentos
translation-segments-empty = Este borrador no tiene segmentos.
translation-segments-count = Segmentos: { $count }
translation-review-empty = Empieza un borrador o elige uno de la lista.
translation-versions = Versiones
translation-versions-empty = Todavía no hay ninguna versión aprobada.
translation-export-empty = Todavía no hay nada que exportar.

# -----------------------------------------------------------------------------
# Panel de composición
# -----------------------------------------------------------------------------
translation-field-title = Título
translation-field-title-placeholder = Borrador sin título
translation-field-source = Texto de origen
translation-field-source-placeholder = Pega el texto que quieres traducir
translation-field-source-language = Idioma de origen
translation-field-target-language = Idioma de destino
translation-field-strategy = Estrategia
translation-field-mode = Modo
translation-field-glossaries = Glosarios
translation-field-glossary-name = Nombre del glosario
translation-field-glossary-terms = Términos
translation-field-glossary-terms-placeholder = Un término por línea: origen = destino
translation-mode-fast = Rápido
translation-mode-faithful = Fiel
translation-mode-hint = Rápido traduce en una pasada. Fiel aplica el glosario en cada segmento.
translation-glossary-new = Añadir terminología
translation-glossary-none = Todavía no hay glosarios.
translation-glossary-required = El modo fiel necesita un glosario o al menos un término.
translation-glossary-skipped = Líneas omitidas: { $count }
translation-source-lang-auto = Detectar automáticamente

# -----------------------------------------------------------------------------
# Acciones
# -----------------------------------------------------------------------------
translation-action-detect = Detectar idioma
translation-action-start = Crear borrador
translation-action-translate = Traducir
translation-action-cancel = Cancelar la ejecución
translation-action-approve = Aprobar versión
translation-action-save = Guardar
translation-action-restore = Restaurar
translation-action-create-glossary = Guardar glosario
translation-action-export-csv = Exportar CSV
translation-action-export-text = Exportar texto

# -----------------------------------------------------------------------------
# Revisión
# -----------------------------------------------------------------------------
translation-col-position = Posición
translation-col-source = Origen
translation-col-target = Destino
translation-col-status = Estado
translation-detected = Detectado: { $language } ({ $confidence }%)
translation-detected-none = Idioma aún no detectado.
translation-approve-note = Nota de aprobación
translation-approve-note-placeholder = Qué cambió, para el historial
translation-meta-pair = De { $source } a { $target }
translation-meta-version = Versión { $version }
translation-meta-cost = Coste: { $cost } { $unit }
translation-unit-usd = USD

# -----------------------------------------------------------------------------
# Presupuesto
# -----------------------------------------------------------------------------
translation-budget-unlimited = Presupuesto: ilimitado
translation-budget-left = Presupuesto restante: { $amount }
translation-budget-reached = Presupuesto agotado

# -----------------------------------------------------------------------------
# Estados de segmento y de ejecución
# -----------------------------------------------------------------------------
translation-status-pending = Pendiente
translation-status-translated = Traducido
translation-status-edited = Editado
translation-status-draft = Borrador
translation-status-approved = Aprobado
translation-run-queued = En cola
translation-run-running = En ejecución
translation-run-done = Completado
translation-run-failed = Falló
translation-run-cancelled = Cancelado

# -----------------------------------------------------------------------------
# Avisos y rechazos
# -----------------------------------------------------------------------------
translation-notice-started = Borrador creado.
translation-notice-translating = Traduciendo. Cada segmento aparece en cuanto está listo.
translation-notice-translated = Traducción completada.
translation-notice-approved = Versión aprobada.
translation-notice-restored = Versión restaurada.
translation-notice-saved = Segmento guardado.
translation-notice-glossary = Glosario guardado.
translation-empty-source = Pega primero un texto para traducir.
translation-empty-glossary = No se pudo leer ningún par de términos en ese texto.
translation-error-generic = El espacio de trabajo no pudo completar esa solicitud.
translation-error-access-denied = No tienes acceso a este espacio de trabajo de traducción.
translation-error-no-provider = Este bot no tiene ningún proveedor de traducción configurado.
translation-error-budget = El presupuesto de traducción de esta ejecución está agotado.
translation-error-nothing-pending = Todos los segmentos de este borrador ya están traducidos.

# -----------------------------------------------------------------------------
# Revisión de glosario (#3544)
# -----------------------------------------------------------------------------
translation-glossary-differences = Diferencias de glosario
translation-glossary-difference = { $source } debe ser { $target }
translation-action-resolve = Aplicar término
translation-notice-resolved = Término del glosario aplicado.
translation-error-difference = Esa diferencia de glosario ya no se aplica.

# ---------------------------------------------------------------------------
# #3533-#3547 utility app interaction improvements
# ---------------------------------------------------------------------------
translation-next-unreviewed = Siguiente sin revisar
translation-direction = { $source } → { $target }
translation-estimate-done = No hay operaciones de pago pendientes.
translation-estimate-usage = Uso estimado: ~{ $tokens } tokens para { $count } segmento(s)
translation-review-complete = Revisión completada. No quedan segmentos sin revisar.
translation-review-wrap = Fin de la revisión. Vuelta al primer segmento sin revisar.
