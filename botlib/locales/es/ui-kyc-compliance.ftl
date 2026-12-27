# =============================================================================
# General Bots — es — KYC & compliance review (#3080)
#
# One catalogue for the XRM contact KYC panel and the KYC app decision gate:
# risk score and its reasons, the reviewable documents, the explicit
# confirmation a decision needs, and the score column of Compliance Checks.
# =============================================================================

# -----------------------------------------------------------------------------
# Risk score and reasons
# -----------------------------------------------------------------------------

xrm-kyc-heading = KYC y cumplimiento
xrm-kyc-risk-score = Puntuación de riesgo
xrm-kyc-risk-low = Bajo
xrm-kyc-risk-medium = Medio
xrm-kyc-risk-high = Alto
xrm-kyc-reasons = Motivos
xrm-kyc-no-reasons = Sin señales de riesgo
xrm-kyc-reason-missing-legal-name = Falta el nombre legal
xrm-kyc-reason-missing-tax-id = Falta la identificación fiscal
xrm-kyc-reason-no-documents = No hay documento de identidad registrado
xrm-kyc-reason-pending-documents = Documentos pendientes de verificación
xrm-kyc-reason-under-review = Caso en revisión
xrm-kyc-reason-previous-rejection = Un caso anterior fue rechazado
xrm-kyc-reason-stored-score = La evaluación almacenada elevó la puntuación
xrm-kyc-reason-stored-risk-score = La evaluación almacenada elevó la puntuación
xrm-kyc-reason-unknown = Señal de riesgo

# -----------------------------------------------------------------------------
# Customer facts and documents
# -----------------------------------------------------------------------------
xrm-kyc-legal-name = Nombre legal
xrm-kyc-tax-id = Identificación fiscal
xrm-kyc-documents = Documentos
xrm-kyc-no-documents = No hay documento de identidad registrado
xrm-kyc-cases = Verificaciones
xrm-kyc-empty = Todavía no hay un caso KYC para este contacto
xrm-kyc-request = Solicitar verificación de identidad
xrm-kyc-request-document = Referencia del documento (opcional)
xrm-kyc-attach-image = Adjuntar imagen del documento
xrm-kyc-upload-hint = La imagen se guarda en el Drive del bot y se vincula a este contacto.
xrm-kyc-open-document = Abrir archivo
xrm-kyc-open-failed = No se pudo abrir el archivo.
xrm-kyc-upload-failed = No se pudo subir la imagen.
xrm-kyc-reviewer-unknown = Revisor

# -----------------------------------------------------------------------------
# Decision and confirmation gate
# -----------------------------------------------------------------------------
xrm-kyc-approve = Aprobar
xrm-kyc-reject = Rechazar
xrm-kyc-decided-by = Decidido por
xrm-kyc-decision-history = Historial de decisiones
xrm-kyc-confirmation-note = Una decisión exige confirmación explícita y se registra en la auditoría.
xrm-kyc-confirm-approve = ¿Aprobar este caso KYC? La decisión se registra en la línea de tiempo del cliente.
xrm-kyc-reason-prompt = Motivo para rechazar este caso KYC:
xrm-kyc-reason-required = Un rechazo necesita un motivo.
xrm-kyc-approved = Usuario aprobado
xrm-kyc-rejected = Usuario rechazado
xrm-kyc-request-failed = No se pudo solicitar la verificación.
xrm-kyc-decision-failed = No se pudo registrar la decisión.
xrm-kyc-loading = Cargando datos de KYC…
xrm-kyc-unavailable = Datos de KYC no disponibles

# -----------------------------------------------------------------------------
# Compliance Checks score column
# -----------------------------------------------------------------------------
compliance-col-score = Puntuación
xrm-kyc-history = Historial de decisiones
xrm-kyc-history-empty = No hay decisiones registradas para este caso.

# -----------------------------------------------------------------------------
# KYC MVP flows: create case, review documents, signatures and certificates (#4749)
# -----------------------------------------------------------------------------
kyc-mvp-total = Total
kyc-mvp-new-verification = Nueva verificación
kyc-mvp-create-verification-title = Nueva solicitud de verificación
kyc-mvp-legal-name = Nombre legal
kyc-mvp-tax-id = Identificación fiscal
kyc-mvp-email = Correo
kyc-mvp-workflow-name = Nombre del flujo
kyc-mvp-document-type = Tipo de documento
kyc-mvp-document-number = Número de documento
kyc-mvp-document-name = Nombre del documento
kyc-mvp-document-expiry = Fecha de caducidad
kyc-mvp-document-image = Ruta de evidencia
kyc-mvp-document-status = Estado del documento
kyc-mvp-doc-none = Aún sin documento
kyc-mvp-doc-passport = Pasaporte
kyc-mvp-doc-national-id = Documento nacional
kyc-mvp-doc-drivers-license = Permiso de conducir
kyc-mvp-doc-proof-of-address = Comprobante de domicilio
kyc-mvp-doc-selfie = Selfi
kyc-mvp-doc-business-registration = Registro mercantil
kyc-mvp-doc-tax-id = Documento fiscal
kyc-mvp-doc-other = Otro
kyc-mvp-doc-contract = Contrato
kyc-mvp-doc-status-pending = Pendiente
kyc-mvp-doc-status-verified = Verificado
kyc-mvp-doc-status-missing = Faltante
kyc-mvp-doc-status-expired = Caducado
kyc-mvp-create = Crear
kyc-mvp-legal-name-required = El nombre legal es obligatorio.
kyc-mvp-required-fields = Nombre legal y número de documento son obligatorios al adjuntar un documento.
kyc-mvp-created = Solicitud de verificación creada.
kyc-mvp-create-failed = No se pudo crear la solicitud de verificación.
kyc-mvp-add-document = Añadir documento
kyc-mvp-add-document-title = Añadir documento de verificación
kyc-mvp-document-number-required = El número de documento es obligatorio.
kyc-mvp-document-added = Documento añadido.
kyc-mvp-document-failed = No se pudo añadir el documento.
kyc-mvp-flag = Marcar
kyc-mvp-flag-prompt = Motivo para marcar este caso:
kyc-mvp-flag-reason-required = Una marca necesita un motivo.
kyc-mvp-flagged = Caso marcado para revisión.
kyc-mvp-flag-failed = No se pudo marcar el caso.
kyc-mvp-flagged-badge = Marcado
kyc-mvp-flag-reason = Motivo de la marca
kyc-mvp-liveness-score = Puntuación de liveness
kyc-mvp-no-documents = No hay documentos
kyc-mvp-expires = Caduca
kyc-mvp-open-evidence = Abrir evidencia
kyc-mvp-new-signature = Nueva solicitud de firma
kyc-mvp-create-signature-title = Nueva solicitud de firma
kyc-mvp-signer-name = Nombre del firmante
kyc-mvp-signer-email = Correo del firmante
kyc-mvp-signer-required = El nombre del firmante es obligatorio.
kyc-mvp-signature-created = Solicitud de firma creada.
kyc-mvp-signature-create-failed = No se pudo crear la solicitud de firma.
kyc-mvp-sign = Firmar
kyc-mvp-status-pending = Pendiente
kyc-mvp-status-signed = Firmado
kyc-mvp-status-declined = Rechazado
kyc-mvp-status-valid = Válido
kyc-mvp-status-revoked = Revocado
kyc-mvp-status-expired = Caducado
kyc-mvp-status-rejected = Rechazado
kyc-mvp-status-failed = Fallido
kyc-mvp-status-active = Activo
kyc-mvp-issue-certificate = Emitir certificado
kyc-mvp-issue-certificate-title = Emitir certificado
kyc-mvp-subject = Titular
kyc-mvp-issuer = Emisor
kyc-mvp-serial = Serie
kyc-mvp-issued = Emitido
kyc-mvp-valid-until = Válido hasta
kyc-mvp-validity-days = Validez (días)
kyc-mvp-days-30 = 30 días
kyc-mvp-days-90 = 90 días
kyc-mvp-days-180 = 180 días
kyc-mvp-days-365 = 365 días
kyc-mvp-subject-required = El titular es obligatorio.
kyc-mvp-certificate-issued = Certificado emitido.
kyc-mvp-certificate-failed = No se pudo emitir el certificado.
kyc-mvp-verify = Verificar
kyc-mvp-verify-valid = El certificado es válido.
kyc-mvp-verify-invalid = El certificado no es válido: {reason}
kyc-mvp-verify-failed = No se pudo verificar el certificado.
kyc-mvp-revoke = Revocar
kyc-mvp-revoke-confirm = ¿Revocar este certificado? Ya no podrá verificarse como válido.
kyc-mvp-revoked = Certificado revocado.
kyc-mvp-revoke-failed = No se pudo revocar el certificado.
kyc-mvp-certificate-renewed = Certificado renovado.
kyc-mvp-certificate-renew-failed = No se pudo renovar el certificado.
kyc-mvp-reason-expired = caducado
kyc-mvp-reason-revoked = revocado
kyc-mvp-reason-invalid = inválido
