# =============================================================================
# General Bots — es — KYC & compliance review (#3080)
#
# One catalogue for the CRM contact KYC panel and the KYC app decision gate:
# risk score and its reasons, the reviewable documents, the explicit
# confirmation a decision needs, and the score column of Compliance Checks.
# =============================================================================

# -----------------------------------------------------------------------------
# Risk score and reasons
# -----------------------------------------------------------------------------

crm-kyc-heading = KYC y cumplimiento
crm-kyc-risk-score = Puntuación de riesgo
crm-kyc-risk-low = Bajo
crm-kyc-risk-medium = Medio
crm-kyc-risk-high = Alto
crm-kyc-reasons = Motivos
crm-kyc-no-reasons = Sin señales de riesgo
crm-kyc-reason-missing-legal-name = Falta el nombre legal
crm-kyc-reason-missing-tax-id = Falta la identificación fiscal
crm-kyc-reason-no-documents = No hay documento de identidad registrado
crm-kyc-reason-pending-documents = Documentos pendientes de verificación
crm-kyc-reason-under-review = Caso en revisión
crm-kyc-reason-previous-rejection = Un caso anterior fue rechazado
crm-kyc-reason-stored-score = La evaluación almacenada elevó la puntuación
crm-kyc-reason-unknown = Señal de riesgo

# -----------------------------------------------------------------------------
# Customer facts and documents
# -----------------------------------------------------------------------------
crm-kyc-legal-name = Nombre legal
crm-kyc-tax-id = Identificación fiscal
crm-kyc-documents = Documentos
crm-kyc-no-documents = No hay documento de identidad registrado
crm-kyc-cases = Verificaciones
crm-kyc-empty = Todavía no hay un caso KYC para este contacto
crm-kyc-request = Solicitar verificación de identidad
crm-kyc-request-document = Referencia del documento (opcional)
crm-kyc-attach-image = Adjuntar imagen del documento
crm-kyc-upload-hint = La imagen se guarda en el Drive del bot y se vincula a este contacto.
crm-kyc-open-document = Abrir archivo
crm-kyc-open-failed = No se pudo abrir el archivo.
crm-kyc-upload-failed = No se pudo subir la imagen.
crm-kyc-reviewer-unknown = Revisor

# -----------------------------------------------------------------------------
# Decision and confirmation gate
# -----------------------------------------------------------------------------
crm-kyc-approve = Aprobar
crm-kyc-reject = Rechazar
crm-kyc-decided-by = Decidido por
crm-kyc-decision-history = Historial de decisiones
crm-kyc-confirmation-note = Una decisión exige confirmación explícita y se registra en la auditoría.
crm-kyc-confirm-approve = ¿Aprobar este caso KYC? La decisión se registra en la línea de tiempo del cliente.
crm-kyc-reason-prompt = Motivo para rechazar este caso KYC:
crm-kyc-reason-required = Un rechazo necesita un motivo.
crm-kyc-approved = Usuario aprobado
crm-kyc-rejected = Usuario rechazado
crm-kyc-request-failed = No se pudo solicitar la verificación.
crm-kyc-decision-failed = No se pudo registrar la decisión.
crm-kyc-loading = Cargando datos de KYC…
crm-kyc-unavailable = Datos de KYC no disponibles

# -----------------------------------------------------------------------------
# Compliance Checks score column
# -----------------------------------------------------------------------------
compliance-col-score = Puntuación
