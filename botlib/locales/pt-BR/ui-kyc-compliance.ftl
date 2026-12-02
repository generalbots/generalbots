# =============================================================================
# General Bots — pt-BR — KYC & compliance review (#3080)
#
# One catalogue for the CRM contact KYC panel and the KYC app decision gate:
# risk score and its reasons, the reviewable documents, the explicit
# confirmation a decision needs, and the score column of Compliance Checks.
# =============================================================================

# -----------------------------------------------------------------------------
# Risk score and reasons
# -----------------------------------------------------------------------------

crm-kyc-heading = KYC e conformidade
crm-kyc-risk-score = Pontuação de risco
crm-kyc-risk-low = Baixo
crm-kyc-risk-medium = Médio
crm-kyc-risk-high = Alto
crm-kyc-reasons = Motivos
crm-kyc-no-reasons = Nenhum sinal de risco
crm-kyc-reason-missing-legal-name = Nome legal ausente
crm-kyc-reason-missing-tax-id = Documento fiscal ausente
crm-kyc-reason-no-documents = Nenhum documento de identidade registrado
crm-kyc-reason-pending-documents = Documentos aguardando verificação
crm-kyc-reason-under-review = Caso em análise
crm-kyc-reason-previous-rejection = Um caso anterior foi rejeitado
crm-kyc-reason-stored-score = A avaliação armazenada elevou a pontuação
crm-kyc-reason-unknown = Sinal de risco

# -----------------------------------------------------------------------------
# Customer facts and documents
# -----------------------------------------------------------------------------
crm-kyc-legal-name = Nome legal
crm-kyc-tax-id = Documento fiscal
crm-kyc-documents = Documentos
crm-kyc-no-documents = Nenhum documento de identidade registrado
crm-kyc-cases = Verificações
crm-kyc-empty = Ainda não há caso de KYC para este contato
crm-kyc-request = Solicitar verificação de identidade
crm-kyc-request-document = Referência do documento (opcional)
crm-kyc-attach-image = Anexar imagem do documento
crm-kyc-upload-hint = A imagem é armazenada no Drive do bot e vinculada a este contato.
crm-kyc-open-document = Abrir arquivo
crm-kyc-open-failed = Não foi possível abrir o arquivo.
crm-kyc-upload-failed = Não foi possível enviar a imagem.
crm-kyc-reviewer-unknown = Revisor

# -----------------------------------------------------------------------------
# Decision and confirmation gate
# -----------------------------------------------------------------------------
crm-kyc-approve = Aprovar
crm-kyc-reject = Rejeitar
crm-kyc-decided-by = Decidido por
crm-kyc-decision-history = Histórico de decisões
crm-kyc-confirmation-note = Uma decisão exige confirmação explícita e é registrada na trilha de auditoria.
crm-kyc-confirm-approve = Aprovar este caso de KYC? A decisão é registrada na linha do tempo do cliente.
crm-kyc-reason-prompt = Motivo da rejeição deste caso de KYC:
crm-kyc-reason-required = Uma rejeição precisa de um motivo.
crm-kyc-approved = Usuário aprovado
crm-kyc-rejected = Usuário rejeitado
crm-kyc-request-failed = Não foi possível solicitar a verificação.
crm-kyc-decision-failed = Não foi possível registrar a decisão.
crm-kyc-loading = Carregando dados de KYC…
crm-kyc-unavailable = Dados de KYC indisponíveis

# -----------------------------------------------------------------------------
# Compliance Checks score column
# -----------------------------------------------------------------------------
compliance-col-score = Pontuação
