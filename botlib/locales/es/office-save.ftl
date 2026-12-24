# =============================================================================
# General Bots — es — Resultado de guardar/exportar en la suite ofimática (#3270)
# Se conservan los marcadores ({path}, {count}, {reason}, {code}, {fidelity}).
# =============================================================================

office-save-title-saved = Guardado
office-save-title-degraded = Guardado con una advertencia
office-save-title-failed = Error al guardar
office-save-title-exported = Exportado
office-save-title-export-degraded = Exportado con una advertencia

office-save-target-in-place = Guardado en el propio archivo: {path}
office-save-target-copy = Guardado como copia: {path} (el archivo abierto no se ha modificado)
office-save-target-model-only = Guardado solo en General Bots — este elemento no tiene archivo en Drive que actualizar.
office-save-target-unknown = El servidor no indicó qué archivo se escribió.
office-save-export-file = Archivo: {path}

office-save-fidelity-preserved = Fidelidad: preservada — se mantuvo el paquete original
office-save-fidelity-regenerated = Fidelidad: regenerada — reconstruido desde el modelo del editor
office-save-fidelity-regenerated-theme = Fidelidad: regenerada — reconstruido, tema original conservado
office-save-fidelity-in-place = Fidelidad: en el propio archivo — se modificó el archivo abierto
office-save-fidelity-html = Fidelidad: copia HTML — sin paquete de Office
office-save-fidelity-model-only = Fidelidad: solo el modelo del editor
office-save-fidelity-not-written = Fidelidad: no escrito en Drive
office-save-fidelity-unknown = Fidelidad: {fidelity}

office-save-reason = Motivo: {reason}
office-save-reason-structural-change = cambió la estructura de las diapositivas
office-save-reason-text-patch-failed = no se pudo aplicar el cambio al paquete original
office-save-reason-source-unreadable = no se pudo leer el paquete original
office-save-reason-no-source-package = no se conservó ningún paquete original
office-save-reason-write-failed = no se pudo escribir el archivo en Drive
office-save-reason-export-failed = no se pudo generar la exportación
office-save-reason-bucket-not-writable = el bucket de origen no permite escritura
office-save-reason-no-snapshot = no se conservó ningún libro de origen
office-save-reason-non-ooxml-source = el archivo de origen no es un paquete OOXML

office-save-cells-preserved = Celdas mantenidas idénticas: {count}
office-save-cells-reemitted = Celdas reemitidas: {count}

office-save-warning-degraded = Puede perderse parte del formato del origen.
office-save-warning-not-written = El contenido del editor se guardó, pero el archivo de Drive no se actualizó.
office-save-warning-html-only = El archivo de Office abierto no se actualizó; solo cambió la copia de General Bots.
office-save-warning-rich-text-flattened = El texto enriquecido se convirtió en texto simple.
office-save-warning-formula-structure-lost = Se perdió la estructura compartida/matriz de la fórmula.
office-save-warning-worksheet-not-patched = Una parte de la hoja no se modificó; sus celdas pueden no coincidir con el editor.
# #3301 — a refused write-back: the untouched file, the reason and the
# change that could not be preserved.
office-save-target-untouched = El archivo abierto no se modificó: {path}
office-save-reason-doc-save-fidelity-refused = no se pudo reescribir el archivo sin perder el formato
office-save-reason-package-not-refreshed = no se pudo actualizar el paquete de Word almacenado
office-save-reason-not-representable = Docs solo puede reescribir archivos .docx y .html
office-save-reason-regenerate-failed = no se pudo reconstruir el documento a partir del texto
office-save-patch-not-preserved = Cambios que no se pudieron conservar:
office-save-patch-paragraph-count-drift = El archivo tiene {source} párrafo(s) y el editor tiene {model}: emparejarlos por posición corrompería el archivo.
office-save-patch-unpatchable-paragraph = El párrafo {paragraph} no tiene texto que se pueda reescribir sin destruir su formato.
office-save-patch-package-unreadable = No se pudo leer el paquete almacenado ({detail}).
office-save-patch-table-style-change = La tabla {table} cambió su estilo o formato, que no se puede escribir de vuelta de forma segura.
office-save-patch-table-structure-change = La tabla {table} cambió sus filas, columnas, combinaciones o celdas (incluidas filas vacías), que no se puede escribir de vuelta de forma segura.
office-save-patch-docx-source-read-failed = No se pudo leer el paquete de Word almacenado ({detail}).
office-save-patch-docx-source-missing = Falta el paquete de Word almacenado ({detail}).
office-save-patch-docx-preservation-conflict = El cambio separaría contenido protegido, así que el paquete de Word almacenado no se modificó ({detail}).
office-save-rebuild-copy-action = Guardar una copia reconstruida
office-save-rebuild-copy-detail = El archivo de Drive abierto se reconstruirá a partir del texto del editor; el formato de tabla no admitido no se conservará.
office-save-warning-unknown = Advertencia: {code}
office-save-more-warnings = y {count} advertencia(s) más

office-save-dismiss = Cerrar el aviso de guardado
office-save-no-report = El servidor no informó el resultado del guardado.

office-save-classification-export = Clasificación: {label}
office-save-classification-downgrade = Clasificación: {label} — la marca de agua no se aplicó a esta exportación.
office-save-reason-source-conflict = el archivo abierto cambió en Drive desde que se abrió
