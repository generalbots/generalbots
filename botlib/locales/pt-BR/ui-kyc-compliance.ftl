# =============================================================================
# General Bots — pt-BR — KYC & compliance review (#3080)
#
# One catalogue for the XRM contact KYC panel and the KYC app decision gate:
# risk score and its reasons, the reviewable documents, the explicit
# confirmation a decision needs, and the score column of Compliance Checks.
# =============================================================================

# -----------------------------------------------------------------------------
# Risk score and reasons
# -----------------------------------------------------------------------------

xrm-kyc-heading = KYC e conformidade
xrm-kyc-risk-score = Pontuação de risco
xrm-kyc-risk-low = Baixo
xrm-kyc-risk-medium = Médio
xrm-kyc-risk-high = Alto
xrm-kyc-reasons = Motivos
xrm-kyc-no-reasons = Nenhum sinal de risco
xrm-kyc-reason-missing-legal-name = Nome legal ausente
xrm-kyc-reason-missing-tax-id = Documento fiscal ausente
xrm-kyc-reason-no-documents = Nenhum documento de identidade registrado
xrm-kyc-reason-pending-documents = Documentos aguardando verificação
xrm-kyc-reason-under-review = Caso em análise
xrm-kyc-reason-previous-rejection = Um caso anterior foi rejeitado
xrm-kyc-reason-stored-score = A avaliação armazenada elevou a pontuação
xrm-kyc-reason-stored-risk-score = A avaliação armazenada elevou a pontuação
xrm-kyc-reason-unknown = Sinal de risco

# -----------------------------------------------------------------------------
# Customer facts and documents
# -----------------------------------------------------------------------------
xrm-kyc-legal-name = Nome legal
xrm-kyc-tax-id = Documento fiscal
xrm-kyc-documents = Documentos
xrm-kyc-no-documents = Nenhum documento de identidade registrado
xrm-kyc-cases = Verificações
xrm-kyc-empty = Ainda não há caso de KYC para este contato
xrm-kyc-request = Solicitar verificação de identidade
xrm-kyc-request-document = Referência do documento (opcional)
xrm-kyc-attach-image = Anexar imagem do documento
xrm-kyc-upload-hint = A imagem é armazenada no Drive do bot e vinculada a este contato.
xrm-kyc-open-document = Abrir arquivo
xrm-kyc-open-failed = Não foi possível abrir o arquivo.
xrm-kyc-upload-failed = Não foi possível enviar a imagem.
xrm-kyc-reviewer-unknown = Revisor

# -----------------------------------------------------------------------------
# Decision and confirmation gate
# -----------------------------------------------------------------------------
xrm-kyc-approve = Aprovar
xrm-kyc-reject = Rejeitar
xrm-kyc-decided-by = Decidido por
xrm-kyc-decision-history = Histórico de decisões
xrm-kyc-confirmation-note = Uma decisão exige confirmação explícita e é registrada na trilha de auditoria.
xrm-kyc-confirm-approve = Aprovar este caso de KYC? A decisão é registrada na linha do tempo do cliente.
xrm-kyc-reason-prompt = Motivo da rejeição deste caso de KYC:
xrm-kyc-reason-required = Uma rejeição precisa de um motivo.
xrm-kyc-approved = Usuário aprovado
xrm-kyc-rejected = Usuário rejeitado
xrm-kyc-request-failed = Não foi possível solicitar a verificação.
xrm-kyc-decision-failed = Não foi possível registrar a decisão.
xrm-kyc-loading = Carregando dados de KYC…
xrm-kyc-unavailable = Dados de KYC indisponíveis

# -----------------------------------------------------------------------------
# Compliance Checks score column
# -----------------------------------------------------------------------------
compliance-col-score = Pontuação
xrm-kyc-history = Histórico de decisões
xrm-kyc-history-empty = Nenhuma decisão registrada para este caso.

# -----------------------------------------------------------------------------
# KYC MVP flows: create case, review documents, signatures and certificates (#4749)
# -----------------------------------------------------------------------------
kyc-mvp-total = Total
kyc-mvp-new-verification = Nova verificação
kyc-mvp-create-verification-title = Nova solicitação de verificação
kyc-mvp-legal-name = Nome legal
kyc-mvp-tax-id = CPF/CNPJ
kyc-mvp-email = E-mail
kyc-mvp-workflow-name = Nome do fluxo
kyc-mvp-document-type = Tipo de documento
kyc-mvp-document-number = Número do documento
kyc-mvp-document-name = Nome do documento
kyc-mvp-document-expiry = Validade
kyc-mvp-document-image = Caminho da evidência
kyc-mvp-document-status = Estado do documento
kyc-mvp-doc-none = Ainda sem documento
kyc-mvp-doc-passport = Passaporte
kyc-mvp-doc-national-id = RG
kyc-mvp-doc-drivers-license = CNH
kyc-mvp-doc-proof-of-address = Comprovante de endereço
kyc-mvp-doc-selfie = Selfie
kyc-mvp-doc-business-registration = Registro empresarial
kyc-mvp-doc-tax-id = Documento fiscal
kyc-mvp-doc-other = Outro
kyc-mvp-doc-contract = Contrato
kyc-mvp-doc-status-pending = Pendente
kyc-mvp-doc-status-verified = Verificado
kyc-mvp-doc-status-missing = Ausente
kyc-mvp-doc-status-expired = Expirado
kyc-mvp-create = Criar
kyc-mvp-legal-name-required = O nome legal é obrigatório.
kyc-mvp-required-fields = Nome legal e número do documento são obrigatórios ao anexar um documento.
kyc-mvp-created = Solicitação de verificação criada.
kyc-mvp-create-failed = Não foi possível criar a solicitação de verificação.
kyc-mvp-add-document = Adicionar documento
kyc-mvp-add-document-title = Adicionar documento de verificação
kyc-mvp-document-number-required = O número do documento é obrigatório.
kyc-mvp-document-added = Documento adicionado.
kyc-mvp-document-failed = Não foi possível adicionar o documento.
kyc-mvp-flag = Sinalizar
kyc-mvp-flag-prompt = Motivo para sinalizar este caso:
kyc-mvp-flag-reason-required = Uma sinalização precisa de motivo.
kyc-mvp-flagged = Caso sinalizado para revisão.
kyc-mvp-flag-failed = Não foi possível sinalizar o caso.
kyc-mvp-flagged-badge = Sinalizado
kyc-mvp-flag-reason = Motivo da sinalização
kyc-mvp-liveness-score = Pontuação de liveness
kyc-mvp-no-documents = Nenhum documento registrado
kyc-mvp-expires = Expira
kyc-mvp-open-evidence = Abrir evidência
kyc-mvp-new-signature = Nova solicitação de assinatura
kyc-mvp-create-signature-title = Nova solicitação de assinatura
kyc-mvp-signer-name = Nome do signatário
kyc-mvp-signer-email = E-mail do signatário
kyc-mvp-signer-required = O nome do signatário é obrigatório.
kyc-mvp-signature-created = Solicitação de assinatura criada.
kyc-mvp-signature-create-failed = Não foi possível criar a solicitação de assinatura.
kyc-mvp-sign = Assinar
kyc-mvp-status-pending = Pendente
kyc-mvp-status-signed = Assinado
kyc-mvp-status-declined = Recusado
kyc-mvp-status-valid = Válido
kyc-mvp-status-revoked = Revogado
kyc-mvp-status-expired = Expirado
kyc-mvp-status-rejected = Rejeitado
kyc-mvp-status-failed = Falhou
kyc-mvp-status-active = Ativo
kyc-mvp-issue-certificate = Emitir certificado
kyc-mvp-issue-certificate-title = Emitir certificado
kyc-mvp-subject = Titular
kyc-mvp-issuer = Emissor
kyc-mvp-serial = Série
kyc-mvp-issued = Emitido
kyc-mvp-valid-until = Válido até
kyc-mvp-validity-days = Validade (dias)
kyc-mvp-days-30 = 30 dias
kyc-mvp-days-90 = 90 dias
kyc-mvp-days-180 = 180 dias
kyc-mvp-days-365 = 365 dias
kyc-mvp-subject-required = O titular é obrigatório.
kyc-mvp-certificate-issued = Certificado emitido.
kyc-mvp-certificate-failed = Não foi possível emitir o certificado.
kyc-mvp-verify = Verificar
kyc-mvp-verify-valid = O certificado é válido.
kyc-mvp-verify-invalid = O certificado não é válido: {reason}
kyc-mvp-verify-failed = Não foi possível verificar o certificado.
kyc-mvp-revoke = Revogar
kyc-mvp-revoke-confirm = Revogar este certificado? Ele não poderá mais ser verificado como válido.
kyc-mvp-revoked = Certificado revogado.
kyc-mvp-revoke-failed = Não foi possível revogar o certificado.
kyc-mvp-certificate-renewed = Certificado renovado.
kyc-mvp-certificate-renew-failed = Não foi possível renovar o certificado.
kyc-mvp-reason-expired = expirado
kyc-mvp-reason-revoked = revogado
kyc-mvp-reason-invalid = inválido
