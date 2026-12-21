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
