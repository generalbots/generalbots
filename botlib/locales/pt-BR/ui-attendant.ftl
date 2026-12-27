# =============================================================================
# General Bots — pt-BR — Attendant (support queue)
#
# Split from ui.ftl (#2087). English is the source of truth: author keys in
# botlib/locales/en/ and never define the same key in two files.
# =============================================================================

# =============================================================================
# TELAS DE ATENDENTE / XRM
# =============================================================================
# -----------------------------------------------------------------------------
# Estado XRM Desabilitado
# -----------------------------------------------------------------------------
attendant-xrm-disabled = Recursos de XRM Não Habilitados
attendant-xrm-disabled-desc = O Console do Atendente requer que os recursos de XRM estejam habilitados para este bot. Isso permite que agentes humanos recebam e respondam conversas transferidas do bot.
attendant-xrm-enable-instruction = Para habilitar os recursos de XRM, adicione esta linha ao
attendant-xrm-config-file = config.csv do seu bot
attendant-xrm-create-attendant = Depois crie um arquivo
attendant-xrm-attendant-file = attendant.csv
attendant-xrm-configure-team = para configurar sua equipe

# -----------------------------------------------------------------------------
# Barra Lateral da Fila
# -----------------------------------------------------------------------------
attendant-title = Console do Atendente
attendant-status-online = Online
attendant-status-busy = Ocupado
attendant-status-away = Ausente
attendant-status-offline = Offline
attendant-status-ready = Online - Pronto para conversas
attendant-status-busy-msg = Ocupado - Atendendo conversas
attendant-status-away-msg = Ausente - Volto em breve
attendant-status-offline-msg = Offline - Não disponível

# -----------------------------------------------------------------------------
# Estatísticas da Fila
# -----------------------------------------------------------------------------
attendant-waiting = Aguardando
attendant-active = Ativas
attendant-resolved = Resolvidas
attendant-mine = Minhas

# -----------------------------------------------------------------------------
# Filtros da Fila
# -----------------------------------------------------------------------------
attendant-filter-all = Todas
attendant-filter-waiting = Aguardando
attendant-filter-mine = Minhas
attendant-filter-priority = Prioridade

# -----------------------------------------------------------------------------
# Lista de Conversas
# -----------------------------------------------------------------------------
attendant-no-conversations = Nenhuma conversa na fila
attendant-new-conversations-appear = Novas conversas aparecerão aqui
attendant-unread = Não lida
attendant-typing = digitando...
attendant-select-conversation = Selecione uma conversa
attendant-select-conversation-desc = Escolha uma conversa da fila para começar a responder

# -----------------------------------------------------------------------------
# Tags de Canal
# -----------------------------------------------------------------------------
attendant-channel-whatsapp = WhatsApp
attendant-channel-teams = Teams
attendant-channel-instagram = Instagram
attendant-channel-web = Web
attendant-channel-telegram = Telegram
attendant-channel-email = E-mail

# -----------------------------------------------------------------------------
# Tags de Prioridade
# -----------------------------------------------------------------------------
attendant-priority-urgent = Urgente
attendant-priority-high = Alta
attendant-priority-normal = Normal

# -----------------------------------------------------------------------------
# Área de Chat
# -----------------------------------------------------------------------------
attendant-message-placeholder = Digite sua mensagem...
attendant-send = Enviar
attendant-attach-file = Anexar arquivo
attendant-insert-emoji = Inserir emoji
attendant-quick-responses = Respostas Rápidas
attendant-transfer = Transferir
attendant-resolve = Resolver
attendant-more-actions = Mais Ações

# -----------------------------------------------------------------------------
# Respostas Rápidas
# -----------------------------------------------------------------------------
attendant-quick-greeting = Olá! Como posso ajudá-lo hoje?
attendant-quick-thanks = Obrigado pela sua paciência.
attendant-quick-checking = Deixe-me verificar isso para você.
attendant-quick-moment = Um momento, por favor.

# -----------------------------------------------------------------------------
# Modal de Transferência
# -----------------------------------------------------------------------------
attendant-transfer-title = Transferir Conversa
attendant-transfer-to = Transferir para
attendant-transfer-reason = Motivo (opcional)
attendant-transfer-reason-placeholder = Por que você está transferindo esta conversa?
attendant-transfer-cancel = Cancelar
attendant-transfer-confirm = Transferir

# -----------------------------------------------------------------------------
# Barra Lateral de Insights de IA
# -----------------------------------------------------------------------------
attendant-ai-insights = Insights de IA
attendant-ai-summary = Resumo da Conversa
attendant-ai-tips = Dicas
attendant-ai-sentiment = Sentimento do Cliente
attendant-sentiment-positive = Positivo
attendant-sentiment-neutral = Neutro
attendant-sentiment-negative = Negativo
attendant-smart-replies = Respostas Inteligentes
attendant-confidence = Confiança
attendant-source = Fonte

# -----------------------------------------------------------------------------
# Detalhes do Cliente
# -----------------------------------------------------------------------------
attendant-customer-details = Detalhes do Cliente
attendant-customer-name = Nome
attendant-customer-email = E-mail
attendant-customer-phone = Telefone
attendant-customer-location = Localização
attendant-customer-tags = Tags

# -----------------------------------------------------------------------------
# Histórico de Conversas
# -----------------------------------------------------------------------------
attendant-history = Histórico
attendant-history-resolved = Resolvida
attendant-history-transferred = Transferida
attendant-history-abandoned = Abandonada
attendant-view-history = Ver Histórico Completo

# -----------------------------------------------------------------------------
# Mensagens Toast
# -----------------------------------------------------------------------------
attendant-toast-transferred = Conversa transferida com sucesso
attendant-toast-resolved = Conversa marcada como resolvida
attendant-toast-assigned = Conversa atribuída a você
attendant-toast-error = Ocorreu um erro
attendant-toast-connection-lost = Conexão perdida. Reconectando...
attendant-toast-connection-restored = Conexão restaurada

# semantic i18n key (#2542)
handoff-title = Transferência do chatbot e análises

# semantic i18n key (#2542)
handoff-tab-queue = Fila de transferência

# semantic i18n key (#2542)
handoff-tab-agents = Agentes

# semantic i18n key (#2542)
handoff-tab-channels = Canais

# semantic i18n key (#2542)
handoff-tab-csat = CSAT

# semantic i18n key (#2542)
handoff-tab-transcripts = Transcrições

# semantic i18n key (#2542)
handoff-tab-sla = Monitor de SLA

# semantic i18n key (#2542)
handoff-transfer-title = Transferir conversa

# semantic i18n key (#2542)
handoff-transfer-reason-skill = Incompatibilidade de habilidades

# semantic i18n key (#2542)
handoff-transfer-reason-workload = Balanceamento de carga

# semantic i18n key (#2542)
handoff-transfer-reason-escalation = Escalonamento do cliente

# semantic i18n key (#2542)
handoff-transfer-reason-vip = Atendimento VIP

# semantic i18n key (#2542)
handoff-placeholder-search-conversations = Pesquisar conversas...
handoff-placeholder-search-transcripts = Pesquisar transcrições por palavra-chave ou agente...
handoff-placeholder-transfer-note = Contexto opcional para o agente receptor

# semantic i18n key (#2542)
attendant-placeholder-transfer-reason = ex.: Problema técnico, precisa de especialista

# -----------------------------------------------------------------------------
# AI insights placeholder while the model answers
# -----------------------------------------------------------------------------
attendant-insights-analyzing = Analisando...

# #3363 — suite audit: explicit empty/denied/unavailable states and mobile recovery.
attendant-open-queue = Abrir fila de conversas

# #3438 — Handoff console: queue → claim → resolve → transcript.
handoff-auth-required = Inicie sessão para abrir o Handoff
handoff-queue-error = Não foi possível carregar a fila: {error}
handoff-summary-pending = Transferências pendentes
handoff-summary-total = Total na fila
handoff-summary-avg-wait = Espera média
handoff-summary-longest = Maior espera
handoff-queue-empty-title = Nenhum handoff aberto
handoff-queue-empty-desc = Quando um cliente pede uma pessoa no chat (TRANSFER TO HUMAN) ou um agente escalona a conversa, ela aparece aqui.
handoff-claimed-by = Atribuído a {agent}
handoff-unassigned = Não atribuído
handoff-unknown-customer = Cliente desconhecido
handoff-no-topic = Nenhum assunto registrado
handoff-wait = Espera
handoff-priority = Prioridade
handoff-claim = Assumir
handoff-open = Abrir
handoff-resolve = Resolver
handoff-claimed = Conversa assumida
handoff-claim-failed = Falha ao assumir: {error}
handoff-no-conversation = Nenhuma conversa selecionada
handoff-select-agent = Selecionar agente…
handoff-transferred = Conversa atribuída
handoff-transferred-context = {conversation} transferida para {agent}.
handoff-transfer-failed = Falha na transferência: {error}
handoff-conversation = Conversa
handoff-conversation-error = Não foi possível carregar a conversa: {error}
handoff-no-session = Este handoff não tem uma sessão de chat vinculada.
handoff-thread-empty = Ainda não há mensagens armazenadas para esta conversa.
handoff-customer = Cliente
handoff-agent = Agente
handoff-reply-sent = Resposta armazenada na conversa
handoff-reply-failed = Falha ao responder: {error}
handoff-rating-none = Sem avaliação
handoff-resolved-transcript = Resolvido — transcrição {id} armazenada
handoff-resolved = Conversa resolvida
handoff-resolve-failed = Falha ao resolver: {error}
handoff-agents-empty = Ainda não há agentes neste workspace.
handoff-agents-error = Agentes indisponíveis: {error}
handoff-join-agent = Entrar como agente
handoff-you = você
handoff-agent-joined = Agora você é um agente
handoff-agent-join-failed = Não foi possível criar a vaga de agente: {error}
handoff-agent-name = Nome do agente:
handoff-agent-email = E-mail do agente:
handoff-agent-skills = Competências (separadas por vírgula):
handoff-agent-create-failed = Não foi possível criar o agente: {error}
handoff-sla-error = SLA indisponível: {error}
handoff-sla-no-data = Nenhuma conversa resolvida
handoff-sla-first-response = Primeira resposta < 30s
handoff-sla-resolution = Resolução < 4h
handoff-sla-csat = CSAT > 4,0
handoff-sla-target = Meta {target}%
handoff-sla-first-response-short = Primeira resposta
handoff-sla-breached = Violado
handoff-sla-no-breaches = Nenhuma violação de SLA ativa
handoff-transcripts-error = Transcrições indisponíveis: {error}
handoff-transcripts-empty = Nenhuma transcrição. Resolva uma conversa para armazenar uma.
handoff-transcript = Transcrição
handoff-transcript-empty = Nenhum snapshot de mensagens foi armazenado para esta transcrição.
handoff-transcript-notes = Notas de resolução
handoff-transcript-error = Transcrição indisponível: {error}
handoff-deflection-empty = Sem dados de deflexão
handoff-deflection-error = Dados de deflexão indisponíveis
handoff-analytics-error = Análises indisponíveis: {error}
handoff-analytics-empty = Nenhuma conversa resolvida — as análises aparecem após a primeira transcrição.
handoff-analytics-transfers = Transferências (armazenadas)
handoff-analytics-periods = {count} dias com atividade
handoff-analytics-avg-wait = Espera média antes de um agente
handoff-analytics-avg-handle = Tempo médio de atendimento
handoff-analytics-satisfaction = Satisfação
handoff-channels-error = Canais indisponíveis: {error}
handoff-channels-empty = Nenhum canal. Um canal aparece quando chega um handoff do chat.
handoff-channel-active = Ativo
handoff-channel-waiting = Aguardando
handoff-channel-agents = Agentes
handoff-channel-kind = Tipo
handoff-channel-source = Origem
handoff-channel-derived = da fila
handoff-channel-configured = configurado
handoff-csat-error = CSAT indisponível: {error}
handoff-csat-overall = Nota geral
handoff-csat-count = {count} avaliações
handoff-csat-positive = Nota 4 ou 5
handoff-csat-helpfulness = Utilidade
handoff-csat-responses = Respostas
handoff-csat-collected = Coletadas na resolução
handoff-csat-recent = Avaliações recentes
handoff-csat-empty = Ainda sem avaliações
handoff-csat-no-comment = Sem comentário
handoff-analytics-day-detail = espera {wait} · atendimento {handle}
handoff-all-channels = Todos os canais
handoff-channel-webchat = Webchat
handoff-channel-whatsapp = WhatsApp
handoff-channel-telegram = Telegram
handoff-channel-email = E-mail
handoff-refresh = Atualizar
handoff-stat-active = Conversas ativas
handoff-stat-queue = Na fila
handoff-stat-agents = Agentes disponíveis
handoff-stat-wait = Espera média (s)
handoff-stat-csat = Nota CSAT
handoff-agents-invite = + Convidar agente
handoff-agents-export = Exportar CSV
handoff-col-agent = Agente
handoff-col-status = Status
handoff-col-active-chats = Chats ativos
handoff-col-handled-today = Atendidas hoje
handoff-col-avg-handling = Tempo médio de atendimento
handoff-col-csat = CSAT
handoff-col-skills = Competências
handoff-col-actions = Ações
handoff-deflection-title = Principais motivos de deflexão
handoff-col-reason = Motivo
handoff-col-count = Quantidade
handoff-col-trend = Tendência
handoff-recent-csat = Respostas CSAT recentes
handoff-col-date = Data
handoff-col-customer = Cliente
handoff-col-channel = Canal
handoff-col-rating = Avaliação
handoff-col-comment = Comentário
handoff-col-duration = Duração
handoff-col-messages = Mensagens
handoff-col-outcome = Resultado
handoff-sla-breaches-title = Violações de SLA ativas
handoff-col-conversation = Conversa
handoff-col-stage = Etapa
handoff-col-elapsed = Decorrido
handoff-col-sla = SLA
handoff-target-agent = Agente de destino
handoff-transfer-reason = Motivo da transferência
handoff-internal-note = Nota interna
handoff-reply-placeholder = Escreva uma resposta ao cliente…
handoff-reply-send = Enviar resposta
handoff-resolve-title = Resolver conversa
handoff-outcome = Resultado
handoff-outcome-resolved = Resolvida
handoff-outcome-transferred = Transferida
handoff-outcome-abandoned = Abandonada
handoff-csat-rating = Avaliação do cliente
handoff-notes = Notas de resolução
handoff-notes-placeholder = O que foi feito por este cliente?

# --- #3427 attendant join, queue and connection states ---
attendant-queue-loading = Carregando conversas…
attendant-queue-empty = Nenhuma conversa aguardando
attendant-filter-empty = Nenhuma conversa corresponde a este filtro.
attendant-filter-queue = Filtrar conversas
attendant-join-title = Entrar como atendente
attendant-join-desc = Registre esta conta conectada para receber conversas transferidas pelo bot.
attendant-join = Entrar como atendente
attendant-joining = Entrando…
attendant-join-failed = Não foi possível entrar como atendente.
attendant-join-first = Entre como atendente antes de assumir uma conversa.
attendant-join-rejoin = Sua sessão anterior terminou. Entre novamente para receber conversas.
attendant-not-joined = Não registrado
attendant-status-not-joined = Entre para receber conversas
attendant-status-waiting = Aguardando
attendant-status-queued = Na fila
attendant-status-assigned = Atribuída
attendant-status-active = Ativa
attendant-status-resolved = Resolvida
attendant-anonymous = Anônimo
attendant-you = Você
attendant-claim = Assumir
attendant-claim-next = Assumir próximo
attendant-claim-next-title = Assumir a próxima conversa da fila (N)
attendant-claim-next-hint = Próximo da fila · pressione N
attendant-claim-next-empty = Não há conversas aguardando. A fila está vazia.
attendant-claim-next-taken = Outro atendente assumiu essa conversa. A fila foi atualizada.
attendant-claim-next-denied = Entre como atendente antes de assumir a próxima conversa.
attendant-claim-next-unavailable = A fila está indisponível no momento. Tente novamente.
attendant-claim-next-success = {name} assumido · posição {position} na fila
attendant-claim-next-in-progress = Assumindo a próxima conversa…
attendant-retry = Tentar novamente
attendant-connection-offline = Offline
attendant-connection-live = Ao vivo
attendant-connection-polling = Atualização periódica
attendant-sign-in-required = Entre para usar o console de atendimento.
attendant-forbidden = Você não tem permissão para usar o console de atendimento.
attendant-server-error = O serviço de atendimento está indisponível. Tente novamente.
attendant-http-error = Falha na solicitação ({status})
attendant-history-empty = Nenhuma conversa anterior.
attendant-no-messages = Ainda não há mensagens.
attendant-intent-empty = Aguardando mensagens…
attendant-intent-general = Solicitação geral
attendant-summary-empty = Nenhuma conversa selecionada
attendant-ai-intent = Intenção detectada
attendant-transfer-no-agents = Nenhum outro atendente está online.
attendant-select-attendant = Selecione um atendente primeiro.
attendant-select-first = Selecione uma conversa primeiro.
attendant-toast-joined = Você está online como atendente.
attendant-toast-message-sent = Mensagem enviada
attendant-toast-message-accepted = Mensagem aceita para entrega
attendant-toast-new-conversation = Nova conversa na fila
attendant-toast-new-message = Nova mensagem de {name}
attendant-toast-transfer-in = Uma conversa foi transferida para você
attendant-just-now = Agora mesmo
attendant-reply-greeting = Olá! Como posso ajudar hoje?
attendant-reply-help = Será um prazer ajudar. Vou verificar.
attendant-reply-anything = Posso ajudar em mais alguma coisa?
attendant-polish = Aperfeiçoar mensagem com IA
attendant-polish-disabled = O aperfeiçoamento de mensagens está desativado.
attendant-polish-done = Mensagem aperfeiçoada.
attendant-polish-empty = Digite uma mensagem primeiro.
attendant-quick-anything = Posso ajudar em mais alguma coisa?
attendant-status-abandoned = Abandonada

# --- #4727 attendant MVP: fixture, canned responses, tags and wrap-up ---
attendant-fixture-load = Carregar dados de exemplo
attendant-fixture-ready = Os dados de exemplo do atendente estão prontos.
attendant-fixture-forbidden = É necessário acesso de administrador para carregar os dados de exemplo.
attendant-fixture-failed = Não foi possível carregar os dados de exemplo: {error}
attendant-canned-load-failed = Não foi possível carregar as respostas prontas.
attendant-tags-edit = Editar etiquetas da conversa
attendant-tags-title = Etiquetas da conversa
attendant-tags-empty = Nenhuma etiqueta aplicada
attendant-tags-none-available = Nenhuma etiqueta disponível
attendant-tags-save = Salvar etiquetas
attendant-tags-saved = Etiquetas salvas
attendant-tags-load-failed = Não foi possível carregar as etiquetas.
attendant-wrap-up-title = Finalizar conversa
attendant-wrap-up-code = Código de finalização
attendant-wrap-up-code-none = Sem código de finalização
attendant-wrap-up-no-codes = Nenhum código de finalização disponível
attendant-wrap-up-notes = Notas de finalização
attendant-wrap-up-notes-placeholder = Adicione notas de resolução para o registro
attendant-wrap-up-follow-up = Requer acompanhamento
attendant-wrap-up-follow-up-date = Data de acompanhamento
attendant-wrap-up-confirm = Encerrar e finalizar
attendant-wrap-up-codes-load-failed = Não foi possível carregar os códigos de finalização.
attendant-wrap-up-failed = Não foi possível finalizar a conversa: {error}
attendant-toast-wrap-up-done = Conversa finalizada
