# =============================================================================
# General Bots — pt-BR — Office and business apps
#
# Split from ui.ftl (#2087). English is the source of truth: author keys in
# botlib/locales/en/ and never define the same key in two files.
# =============================================================================

# VDI (remote desktop)
vdi-title = Desktop Virtual
vdi-new-connection = Nova Conexão
vdi-connection-name = Nome da Conexão
vdi-host = Host
vdi-port = Porta
vdi-protocol = Protocolo
vdi-rdp-password = Senha RDP
vdi-rdp-domain = Domínio RDP (opcional)
vdi-save-connect = Salvar e Conectar
vdi-cancel = Cancelar
vdi-connect = Conectar
vdi-delete = Excluir
vdi-no-connections = Nenhuma conexão ainda
vdi-create-first = Crie uma nova conexão para começar
vdi-connecting = Conectando...
vdi-connected = Conectado
vdi-disconnected = Desconectado
vdi-error = Erro
vdi-clipboard-sent = Área de transferência enviada
vdi-ctrl-alt-del-sent = Ctrl+Alt+Del enviado
vdi-rdp = RDP
vdi-vnc = VNC
attendant-attach = Anexar arquivo
attendant-emoji = Emoji
attendant-uploading = Enviando...
attendant-attach-error = Falha no envio
attendant-emoji-search = Buscar emoji...
meet-record-title = Gravar Reunião
meet-recordings = Gravações
meet-recordings-empty = Nenhuma gravação ainda
meet-recording-join-first = Entre em uma reunião para gravar
meet-recording-started = Gravação iniciada
meet-recording-saved = Gravação salva
meet-recording-capture-unavailable = Este navegador não consegue capturar o áudio da reunião
meet-recording-failed = Falha na gravação: { $error }
meet-recording-state-recording = Gravando
meet-recording-state-processing = Processando
meet-recording-state-ready = Pronta
meet-recording-state-failed = Falhou
meet-recording-item = Gravação da reunião
meet-recording-transcribe = Transcrever
meet-recording-transcribing = Transcrevendo…
meet-recording-transcript-empty = Nenhuma fala foi reconhecida nesta gravação
meet-recording-transcribe-failed = Falha na transcrição: { $error }
meet-recording-no-ready = Pare uma gravação antes de transcrever
meet-recording-load-failed = Não foi possível carregar as gravações
meet-recording-open-failed = Permita pop-ups para reproduzir a gravação
meet-recording-delete-confirm = Excluir esta gravação?
meet-recording-deleted = Gravação excluída

# -----------------------------------------------------------------------------
# Billing & ERP
# -----------------------------------------------------------------------------
billing-account = Conta *
billing-col-account = Conta
billing-col-actions = Ações
billing-col-amount = Valor
billing-col-date = Data
billing-col-invoice = Fatura
billing-col-method = Método
billing-col-opportunity = Oportunidade
billing-col-payment-id = ID do Pagamento
billing-col-quote-number = Orçamento nº
billing-col-status = Status
billing-col-valid-until = Válido até
billing-contact = Contato
billing-create-send = Criar e Enviar
billing-currency = Moeda
billing-details = Detalhes da Fatura
billing-discount-fixed = Valor Fixo
billing-discount-none = Sem Desconto
billing-discount-percent = Percentual (%)
billing-discount-type = Tipo de Desconto
billing-discount-value = Valor do Desconto
billing-invoice-amount = Valor da Fatura
billing-invoice-date = Data da Fatura *
billing-invoice-details = Detalhes da Fatura
billing-item-description = Descrição
billing-item-price = Preço
billing-item-qty = Qtd
billing-item-total = Total
billing-method-all = Todos os Métodos
billing-method-bank = Transferência Bancária
billing-method-boleto = Boleto
billing-method-card = Cartão de Crédito
billing-method-cash = Dinheiro
billing-method-check = Cheque
billing-method-other = Outro
billing-method-pix = PIX
billing-opportunity = Oportunidade
billing-payment-date = Data do Pagamento *
billing-payment-details = Detalhes do Pagamento
billing-payment-method = Forma de Pagamento *
billing-quote-accepted = Aceito
billing-quote-all = Todos os Orçamentos
billing-quote-date = Data do Orçamento *
billing-quote-details = Detalhes do Orçamento
billing-quote-draft = Rascunho
billing-quote-expired = Expirado
billing-quote-name = Nome do Orçamento
billing-quote-rejected = Rejeitado
billing-quote-sent = Enviado
billing-record = Registrar Pagamento
billing-reference = Número de Referência
billing-save-draft = Salvar como Rascunho
billing-search-placeholder = Pesquisar faturas, orçamentos...
billing-select-account = Selecione a conta...
billing-select-contact = Selecione o contato...
billing-select-invoice = Selecione a fatura...
billing-select-method = Selecione o método...
billing-select-opportunity = Selecione a oportunidade...
billing-terms = Termos e Condições
billing-terms-immediate = Pagamento Imediato
billing-terms-net15 = 15 dias
billing-terms-net30 = 30 dias
billing-terms-net45 = 45 dias
billing-terms-net60 = 60 dias
billing-valid-until = Válido até *
erp-gl = Razão
erp-inventory = Estoque
erp-procurement = Compras
player-sign-in-drive-media = Entre para ver sua mídia do Drive.
player-sign-in-recent-media = Entre para ver a mídia recente.
player-load-drive-media-error = Não foi possível carregar sua mídia do Drive.
player-load-recent-media-error = Não foi possível carregar a mídia recente.
player-filter-video = Filtrar vídeos
player-filter-audio = Filtrar áudio
player-filter-document = Filtrar documentos
player-filter-image = Filtrar imagens
player-fullscreen = Tela cheia
player-toggle-playlist = Alternar painel de playlist

# semantic i18n key (#2542)
vdi-placeholder-quick-connect = host:porta (ex.: 10.0.0.1:5900)
vdi-placeholder-host = 10.0.0.1
# semantic i18n key (#2542)
billing-quote-name-placeholder = ex.: Proposta de licença de software do 1º trimestre
billing-item-description-placeholder = Descrição do produto ou serviço
billing-terms-placeholder = Condições de pagamento, entrega, etc.

# --- #2921 missing keys added to every locale catalogue ---
billing-filter-all = Todos
billing-filter-draft = Rascunho
billing-filter-sent = Enviado
billing-filter-paid = Pago
billing-filter-overdue = Vencido
billing-filter-cancelled = Cancelado
billing-period-all = Todos os períodos
billing-period-month = Mês
billing-period-quarter = Trimestre
billing-period-year = Ano
billing-export = Exportar
billing-col-number = Número
billing-col-due = Data de vencimento

# #3362 — audit fixes
vdi-connections-denied = Você não tem acesso a estas conexões.
vdi-connections-error = Não foi possível carregar as conexões ({status}).
vdi-connections-retry = Tentar novamente
player-remove-failed = Não foi possível remover o item: {error}
player-reorder-failed = Não foi possível salvar a nova ordem: {error}
