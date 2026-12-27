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
# #4690/#4691/#4693 — Sheets typed refusal reasons, next steps and localized failure.
office-save-reason-write-denied = el archivo abierto es de solo lectura o esta cuenta no puede sobrescribirlo
office-save-reason-derived-reference = el libro no pudo reescribirse de forma segura porque una fórmula modificada llega a una referencia derivada o no rastreable (nombre definido, tabla estructurada, rango de derrame/matriz, ciclo, libro externo o hoja faltante)
office-save-reason-untraceable-reference = un nombre definido o una referencia de tabla estructurada no se puede rastrear sin conexión
office-save-reason-link-revoke-failed = no se pudieron revocar los enlaces compartidos del archivo antes de la actualización
office-save-reason-storage-unavailable = el almacenamiento del libro no está disponible temporalmente
office-save-reason-access-denied = esta cuenta no tiene permiso para esta acción
office-save-reason-not-found = no se encontró el libro
office-save-reason-preview-incomplete = el libro sigue siendo una vista previa de la primera ventana y no está cargado por completo
office-save-reason-resource-limit = la solicitud supera un límite de memoria, tamaño o rango de la hoja de cálculo
office-save-reason-server-busy = el servidor está ocupado con otra exportación de Office
office-save-reason-destination-exists = el destino de la copia ya existe
office-save-reason-destination-mismatch = el destino de la copia no es la ruta hermana canónica
office-save-reason-destination-unsafe = el destino de la copia no es una ruta hermana segura
office-save-reason-copy-unavailable = Guardar una copia no está disponible para este estado del libro
office-save-reason-copy-invalid = la copia generada no era un libro OOXML válido
office-save-reason-worksheet-protected = la hoja o el rango está protegido contra este cambio
office-save-reason-calculation-not-checked = no se comprobó la frescura del cálculo para el libro persistido
office-save-failure-keeps-edits = El archivo de Drive no se actualizó; tus cambios siguen en el modelo de trabajo.
office-save-next-step = Siguiente paso: {step}
office-save-next-step-write-denied = Usa Guardar una copia para escribir el libro hermano o pide permiso de edición al propietario.
office-save-next-step-derived-reference = Elimina o simplifica la fórmula o referencia afectada y vuelve a intentarlo; tus cambios siguen en el modelo de trabajo.
office-save-next-step-link-revoke-failed = Vuelve a guardar; si sigue fallando, pide a un administrador que revise los enlaces para compartir del archivo.
office-save-next-step-source-conflict = Recarga el último archivo de Drive o usa Guardar una copia antes de volver a guardar; tus cambios siguen en el modelo de trabajo.
office-save-next-step-write-failed = Espera el reintento automático o vuelve a guardar cuando se restablezca la conexión; tus cambios siguen en el modelo de trabajo.
office-save-next-step-storage-unavailable = Vuelve a intentarlo cuando se restablezca la conexión; tus cambios siguen en el modelo de trabajo.
office-save-next-step-access-denied = Pide permiso de edición al propietario del libro o inicia sesión con la cuenta correcta y vuelve a intentarlo.
office-save-next-step-not-found = Recarga la lista de libros o vuelve a guardar el libro antes de reintentar.
office-save-next-step-preview-incomplete = Espera a que termine de cargarse el libro completo y vuelve a guardar.
office-save-next-step-resource-limit = Reduce el tamaño del libro, el número de celdas o el rango solicitado y vuelve a intentarlo.
office-save-next-step-server-busy = Espera unos segundos y vuelve a intentarlo; tus cambios siguen en el modelo de trabajo.
office-save-next-step-destination-exists = Elige otro destino o elimina el archivo existente y vuelve a intentarlo.
office-save-next-step-destination-mismatch = Usa el destino hermano canónico .gbsheet.xlsx que ofrece el estado de guardado.
office-save-next-step-destination-unsafe = Usa el destino hermano canónico .gbsheet.xlsx que ofrece el estado de guardado.
office-save-next-step-copy-unavailable = Vuelve a guardar el libro y usa la acción de copia que se ofrece tras una negativa de solo lectura.
office-save-next-step-copy-invalid = Vuelve a intentar la copia; si sigue fallando, simplifica el libro o contacta con soporte.
office-save-next-step-worksheet-protected = Desbloquea la hoja o el rango protegido en la cuenta del propietario y vuelve a intentarlo.
office-save-next-step-generic = Revisa el error, recarga la última versión si es necesario y vuelve a intentarlo; tus cambios siguen en el modelo de trabajo.
# #4721 Q05 — localized release-gate refusal reasons and explicit next steps.
office-save-reason-release-rollback = el nuevo escritor Rust de Office está detenido por el interruptor de reversión de la versión
office-save-reason-release-config-invalid = la configuración de versión de Office no es válida y las nuevas escrituras Rust fallan de forma cerrada
office-save-reason-release-feature-disabled = el interruptor de función de Rust Office para esta operación no está activado
office-save-reason-release-tenant-not-opted-in = este espacio de trabajo no está inscrito en el nuevo escritor Rust de Office
office-save-reason-release-shadow-read-only = el modo sombra compara la salida en solo lectura y no puede guardar cambios
office-save-reason-release-capability-unavailable = esta nueva escritura Rust de Office no está disponible para el formato u operación seleccionados
office-save-reason-mpp-native-write-disabled = la escritura nativa de Microsoft Project (.mpp) está desactivada
office-save-next-step-release-rollback = Tu edición se conservó. Usa la ruta de guardado existente o pide a un administrador que vuelva a activar el nuevo escritor; no se reintenta automáticamente.
office-save-next-step-release-config-invalid = Tu edición se conservó. Pide a un administrador que corrija la configuración de versión; no se usó el nuevo escritor.
office-save-next-step-release-feature-disabled = Tu edición se conservó. Usa la ruta de guardado existente o pide a un administrador que active la función para espacios de trabajo de prueba.
office-save-next-step-release-tenant-not-opted-in = Tu edición se conservó. Usa la ruta de guardado existente o pide a un administrador que inscriba este espacio de prueba.
office-save-next-step-release-shadow-read-only = Tu edición se conservó. Usa la ruta de guardado existente; el modo sombra nunca escribe.
office-save-next-step-release-capability-unavailable = Tu edición se conservó. Usa la ruta de guardado existente; el nuevo escritor rechazado no se reintenta automáticamente.
office-save-next-step-mpp-native-write-disabled = Exporta Microsoft Project XML en su lugar; tu edición se conservó y no se escribió ningún archivo .mpp.
office-save-reason-block-patch-invalid = la edición compacta por bloques no coincide con la revisión guardada del documento
office-save-next-step-block-patch-invalid = Vuelve a cargar la revisión más reciente y reintenta tu edición; tus cambios locales permanecen en el editor.
office-save-reason-timing-change = cambió la temporización de animaciones y transiciones
