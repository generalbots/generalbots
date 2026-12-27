# =============================================================================
# General Bots — pt-BR — Admin, monitoring and system apps
#
# Split from ui.ftl (#2087). English is the source of truth: author keys in
# botlib/locales/en/ and never define the same key in two files.
# =============================================================================

# -----------------------------------------------------------------------------
# Painel Admin (chaves UI adicionais)
# -----------------------------------------------------------------------------
admin-panel-title = Painel Admin

# =============================================================================
# TELAS DE MONITORAMENTO
# =============================================================================
# -----------------------------------------------------------------------------
# Painel de Monitoramento
# -----------------------------------------------------------------------------
monitoring-title = Painel de Monitoramento
monitoring-toggle-view = Alternar Visualização
monitoring-last-updated = Última Atualização
monitoring-live-view = Visualização ao Vivo
monitoring-grid-view = Visualização em Grade

# -----------------------------------------------------------------------------
# Painéis de Monitoramento
# -----------------------------------------------------------------------------
monitoring-sessions = Sessões
monitoring-messages = Mensagens
monitoring-resources = Recursos
monitoring-services = Serviços
monitoring-active-bots = Bots Ativos
monitoring-loading = Carregando...

# -----------------------------------------------------------------------------
# Status do Serviço
# -----------------------------------------------------------------------------
monitoring-status-running = Em Execução
monitoring-status-warning = Alerta
monitoring-status-stopped = Parado
monitoring-status-healthy = Saudável
monitoring-status-degraded = Degradado
monitoring-status-down = Fora do Ar

# -----------------------------------------------------------------------------
# Métricas de Recursos
# -----------------------------------------------------------------------------
monitoring-cpu = CPU
monitoring-memory = Memória
monitoring-disk = Disco
monitoring-network = Rede
monitoring-requests-per-sec = Requisições/seg
monitoring-active-connections = Conexões Ativas
monitoring-uptime = Tempo Ativo

# -----------------------------------------------------------------------------
# Logs
# -----------------------------------------------------------------------------
monitoring-logs-title = Logs do Sistema
monitoring-logs-filter = Filtrar Logs
monitoring-logs-level = Nível de Log
monitoring-logs-all = Todos os Níveis
monitoring-logs-debug = Debug
monitoring-logs-info = Info
monitoring-logs-warning = Aviso
monitoring-logs-error = Erro
monitoring-logs-critical = Crítico
monitoring-logs-search = Buscar logs...
monitoring-logs-no-results = Nenhum log encontrado

# -----------------------------------------------------------------------------
# Saúde
# -----------------------------------------------------------------------------
monitoring-health-title = Saúde do Sistema
monitoring-health-status = Status de Saúde
monitoring-health-services = Saúde dos Serviços
monitoring-health-database = Banco de Dados
monitoring-health-cache = Cache
monitoring-health-queue = Fila de Mensagens
monitoring-health-storage = Armazenamento
monitoring-health-external = Serviços Externos

# -----------------------------------------------------------------------------
# Métricas
# -----------------------------------------------------------------------------
monitoring-metrics-title = Métricas de Desempenho
monitoring-metrics-response-time = Tempo de Resposta
monitoring-metrics-throughput = Taxa de Transferência
monitoring-metrics-error-rate = Taxa de Erros
monitoring-metrics-latency = Latência

# -----------------------------------------------------------------------------
# Alertas
# -----------------------------------------------------------------------------
monitoring-alerts-title = Alertas do Sistema
monitoring-alerts-active = Alertas Ativos
monitoring-alerts-resolved = Resolvidos
monitoring-alerts-all = Todos os Alertas
monitoring-alert-severity = Severidade
monitoring-alert-critical = Crítico
monitoring-alert-high = Alto
monitoring-alert-medium = Médio
monitoring-alert-low = Baixo
monitoring-alert-info = Info
monitoring-alert-acknowledge = Reconhecer
monitoring-alert-resolve = Resolver
monitoring-no-alerts = Nenhum alerta ativo

# -----------------------------------------------------------------------------
# Security Module
# -----------------------------------------------------------------------------
security-tab-compliance = Relatório de Conformidade API
security-tab-protection = Proteção
security-export-report = Exportar Relatório
security-run-scan = Executar Verificação
security-critical = Crítico
security-critical-desc = Ação imediata necessária
security-high = Alto
security-high-desc = Risco de segurança
security-medium = Médio
security-medium-desc = Deve ser resolvido
security-low = Baixo
security-low-desc = Melhores práticas
security-info = Info
security-info-desc = Informativo
security-filter-severity = Severidade:
security-filter-all-severities = Todas as Severidades
security-filter-type = Tipo:
security-filter-all-types = Todos os Tipos
security-type-password = Senha em Config
security-type-hardcoded = Segredos Hardcoded
security-type-deprecated = Palavras-Chave Obsoletas
security-type-fragile = Código Frágil
security-type-config = Problemas de Configuração
security-results = Problemas de Conformidade
security-col-severity = Severidade
security-col-issue = Tipo de Problema
security-col-location = Localização
security-col-details = Descrição
security-col-action = Ação

# -----------------------------------------------------------------------------
# Learn Module
# -----------------------------------------------------------------------------
learn-title = Aprender
learn-my-progress = Meu Progresso
learn-completed = Concluídos
learn-in-progress = Em Progresso
learn-certificates = Certificados
learn-time-spent = Tempo Investido
learn-categories = Categorias
learn-all-courses = Todos os Cursos
learn-mandatory = Obrigatório
learn-compliance = Conformidade
learn-security = Segurança
learn-skills = Habilidades
learn-onboarding = Integração
learn-difficulty = Dificuldade
learn-my-certificates = Meus Certificados
learn-view-all = Ver Tudo

# -----------------------------------------------------------------------------
# Workspace Module
# -----------------------------------------------------------------------------
workspace-title = Espaço de Trabalho
workspace-search-pages = Buscar páginas...
workspace-recent = Recentes
workspace-favorites = Favoritos
workspace-home-pinned-apps = Aplicativos fixados
workspace-pages = Páginas
workspace-templates = Modelos
workspace-trash = Lixeira
workspace-settings = Configurações

# -----------------------------------------------------------------------------
# Player Module
# -----------------------------------------------------------------------------
player-title = Reprodutor de Mídia
player-no-file = Nenhum arquivo selecionado
player-search = Buscar arquivos...
player-recent = Recentes
player-files = Arquivos

# -----------------------------------------------------------------------------
# Goals Module
# -----------------------------------------------------------------------------
goals-title = Metas e OKRs
goals-dashboard = Painel
goals-objectives = Objetivos
goals-alignment = Alinhamento
goals-ai-suggestions = Sugestões da IA
goals-enter-objective-title = Digite o título do objetivo:
goals-edit-objective-title = Editar título do objetivo:
goals-delete-objective-confirm = Excluir este objetivo? Isso não pode ser desfeito.
goals-enter-key-result-title = Digite o título do resultado-chave:
goals-enter-target-value = Digite o valor alvo:

# semantic i18n key (#2542)
admin-ops-dashboard-title = Painel de operações

# semantic i18n key (#2542)
admin-ops-dashboard-subtitle = Métricas do sistema em tempo real, rastreamento distribuído e monitoramento de desempenho

# semantic i18n key (#2542)
admin-ops-auto-refresh-on = Atualização automática: ATIVADA

# semantic i18n key (#2542)
admin-ops-avg-response = Resposta média

# semantic i18n key (#2542)
admin-ops-requests-min = Requisições/min

# semantic i18n key (#2542)
admin-ops-disk-io = E/S de disco

# semantic i18n key (#2542)
admin-ops-iops-read-write = IOPS (leitura/gravação)

# semantic i18n key (#2542)
admin-ops-in-95-out-50 = Entrada: 95 / Saída: 50

# semantic i18n key (#2542)
admin-ops-stable = Estável

# semantic i18n key (#2542)
admin-ops-request-metrics = Métricas de requisições

# semantic i18n key (#2542)
admin-ops-errors-label = Erros

# semantic i18n key (#2542)
admin-ops-distributed-tracing = Rastreamento distribuído

# semantic i18n key (#2542)
admin-ops-all-traces = Todos os rastros

# semantic i18n key (#2542)
admin-ops-errors-only = Apenas erros

# semantic i18n key (#2542)
admin-ops-api-requests = Requisições de API

# semantic i18n key (#2542)
admin-ops-post-api-chat-message = POST /api/chat/message

# semantic i18n key (#2542)
admin-ops-trace-a1b2c3d4e5f6 = trace_a1b2c3d4e5f6

# semantic i18n key (#2542)
admin-ops-get-api-kb-search = GET /api/kb/search

# semantic i18n key (#2542)
admin-ops-trace-b2c3d4e5f6g7 = trace_b2c3d4e5f6g7

# semantic i18n key (#2542)
admin-ops-post-api-billing-checkout = POST /api/billing/checkout

# semantic i18n key (#2542)
admin-ops-trace-c3d4e5f6g7h8 = trace_c3d4e5f6g7h8

# semantic i18n key (#2542)
admin-ops-get-api-user-profile = GET /api/user/profile

# semantic i18n key (#2542)
admin-ops-trace-d4e5f6g7h8i9 = trace_d4e5f6g7h8i9

# semantic i18n key (#2542)
admin-ops-api-gateway = Gateway de API

# semantic i18n key (#2542)
admin-ops-primary-2-replicas = Primário + 2 réplicas

# semantic i18n key (#2542)
admin-ops-qdrant-vector-db = Qdrant (BD vetorial)

# semantic i18n key (#2542)
admin-ops-redis-cache = Cache Redis

# semantic i18n key (#2542)
admin-ops-cluster-mode-3-shards = Modo cluster | 3 shards

# semantic i18n key (#2542)
admin-ops-llm-service = Serviço de LLM

# semantic i18n key (#2542)
admin-ops-openai-gpt-4-high-latency = OpenAI GPT-4 | Alta latência

# semantic i18n key (#2542)
admin-ops-object-storage = Armazenamento de objetos

# semantic i18n key (#2542)
admin-ops-s3-compatible = Compatível com S3

# semantic i18n key (#2542)
admin-ops-error-tracking = Rastreamento de erros

# semantic i18n key (#2542)
admin-ops-view-all-errors = Ver todos os erros

# semantic i18n key (#2542)
admin-ops-warnings = Avisos

# semantic i18n key (#2542)
admin-ops-payment-processing-failed-stripe-timeout = Falha no processamento do pagamento: tempo limite da API do Stripe

# semantic i18n key (#2542)
admin-ops-billing-checkout-rs-145 = billing/checkout.rs:145

# semantic i18n key (#2542)
admin-ops-rate-limit-approaching-openai = Limite de taxa se aproximando para a API da OpenAI

# semantic i18n key (#2542)
admin-ops-llm-openai-rs-89 = llm/openai.rs:89

# semantic i18n key (#2542)
admin-ops-core-analytics-rs-234 = core/analytics.rs:234

# semantic i18n key (#2542)
admin-ops-cache-miss-rate-above-threshold = Taxa de cache miss acima do limite

# semantic i18n key (#2542)
admin-ops-cache-redis-rs-67 = cache/redis.rs:67

# semantic i18n key (#2542)
admin-ops-endpoint-performance = Desempenho dos endpoints

# semantic i18n key (#2542)
admin-ops-by-requests = Por requisições

# semantic i18n key (#2542)
admin-ops-by-latency = Por latência

# semantic i18n key (#2542)
admin-ops-by-error-rate = Por taxa de erro

# semantic i18n key (#2542)
admin-ops-post = POST

# semantic i18n key (#2542)
admin-ops-api-chat-message = /api/chat/message

# semantic i18n key (#2542)
admin-ops-req-min = req/min

# semantic i18n key (#2542)
admin-ops-errors-metric = erros

# semantic i18n key (#2542)
admin-ops-api-kb-search = /api/kb/search

# semantic i18n key (#2542)
admin-roles-title = Gerenciamento de funções

# semantic i18n key (#2542)
admin-roles-subtitle = Configure funções e atribua permissões para controlar o acesso em toda a suíte

# semantic i18n key (#2542)
admin-roles-sidebar-title = Funções

# semantic i18n key (#2542)
admin-roles-system-filter = Funções do sistema

# semantic i18n key (#2542)
admin-roles-custom-filter = Funções personalizadas

# semantic i18n key (#2542)
admin-roles-select-title = Selecione uma função

# semantic i18n key (#2542)
admin-roles-select-hint = Escolha uma função na lista para ver e gerenciar suas permissões

# semantic i18n key (#2542)
admin-roles-name-label = Nome da função

# semantic i18n key (#2542)
admin-roles-name-badge-placeholder = role_name

# semantic i18n key (#2542)
admin-roles-description-placeholder = A descrição da função aparece aqui

# semantic i18n key (#2542)
admin-roles-permissions-label = Permissões

# semantic i18n key (#2542)
admin-roles-assigned-users-tab = Usuários atribuídos

# semantic i18n key (#2542)
admin-roles-assigned-groups-tab = Grupos atribuídos

# semantic i18n key (#2542)
admin-roles-permission-assignment = Atribuição de permissões

# semantic i18n key (#2542)
admin-roles-permission-assignment-help = Use a lista dupla para atribuir permissões a esta função

# semantic i18n key (#2542)
admin-roles-available-permissions = Permissões disponíveis

# semantic i18n key (#2542)
admin-roles-category-documents = Documentos

# semantic i18n key (#2542)
admin-roles-category-spreadsheets = Planilhas

# semantic i18n key (#2542)
admin-roles-category-presentations = Apresentações

# semantic i18n key (#2542)
admin-roles-category-meetings = Reuniões

# semantic i18n key (#2542)
admin-roles-category-ai-bots = IA e bots

# semantic i18n key (#2542)
admin-roles-category-automation = Automação

# semantic i18n key (#2542)
admin-roles-assigned-permissions = Permissões atribuídas

# semantic i18n key (#2542)
admin-roles-no-permissions-assigned = Nenhuma permissão atribuída

# semantic i18n key (#2542)
admin-roles-reset-to-default = Redefinir para o padrão

# semantic i18n key (#2542)
admin-roles-users-with-role = Usuários com esta função

# semantic i18n key (#2542)
admin-roles-groups-with-role = Grupos com esta função

# semantic i18n key (#2542)
admin-roles-change-history = Histórico de alterações de função

# semantic i18n key (#2542)
admin-roles-create-new-role = Criar nova função

# semantic i18n key (#2542)
admin-roles-name-help = Minúsculas, sem espaços (use sublinhados)

# semantic i18n key (#2542)
admin-roles-copy-permissions-from = Copiar permissões de

# semantic i18n key (#2542)
admin-roles-start-with-no-permissions = Começar sem permissões

# semantic i18n key (#2542)
admin-roles-standard-user = Usuário padrão

# semantic i18n key (#2542)
admin-roles-power-user = Usuário avançado

# semantic i18n key (#2542)
admin-roles-viewer = Visualizador

# semantic i18n key (#2542)
admin-roles-guest-user = Usuário convidado

# semantic i18n key (#2542)
admin-roles-create-role-btn = Criar função

# semantic i18n key (#2542)
admin-roles-delete-role-title = Excluir função

# semantic i18n key (#2542)
admin-roles-delete-warning = Isso removerá a função de todos os usuários e grupos. Esta ação não pode ser desfeita.

# semantic i18n key (#2542)
admin-roles-assign-to-users = Atribuir função a usuários

# semantic i18n key (#2542)
admin-roles-search-users-label = Buscar usuários

# semantic i18n key (#2542)
admin-roles-type-to-search-users = Digite para buscar usuários

# semantic i18n key (#2542)
admin-roles-expiration-optional = Expiração (opcional)

# semantic i18n key (#2542)
admin-roles-expiration-help = Deixe em branco para atribuição permanente

# semantic i18n key (#2542)
admin-roles-assign-to-groups = Atribuir função a grupos

# semantic i18n key (#2542)
admin-roles-search-groups-label = Buscar grupos

# semantic i18n key (#2542)
admin-roles-type-to-search-groups = Digite para buscar grupos

# semantic i18n key (#2542)
admin-roles-assign-role-btn = Atribuir função

# semantic i18n key (#2542)
admin-onboarding-step-welcome = Bem-vindo

# semantic i18n key (#2542)
admin-onboarding-step-welcome-desc = Conte-nos sobre você

# semantic i18n key (#2542)
admin-onboarding-step-org-desc = Crie seu espaço de trabalho

# semantic i18n key (#2542)
admin-onboarding-step-plan = Escolher plano

# semantic i18n key (#2542)
admin-onboarding-step-plan-desc = Selecione sua assinatura

# semantic i18n key (#2542)
admin-onboarding-step-payment-desc = Adicionar forma de pagamento

# semantic i18n key (#2542)
admin-onboarding-step-start = Começar

# semantic i18n key (#2542)
admin-onboarding-step-start-desc = Crie seu primeiro bot

# semantic i18n key (#2542)
admin-onboarding-view-guide = Ver guia

# semantic i18n key (#2542)
admin-onboarding-welcome-title = Bem-vindo ao General Bots!

# semantic i18n key (#2542)
admin-onboarding-welcome-subtitle = Vamos configurar tudo em poucos minutos. Primeiro, conte-nos um pouco sobre você.

# semantic i18n key (#2542)
admin-onboarding-full-name = Nome completo

# semantic i18n key (#2542)
admin-onboarding-your-role = Seu cargo

# semantic i18n key (#2542)
admin-onboarding-role-placeholder = Selecione seu cargo...

# semantic i18n key (#2542)
admin-onboarding-role-developer = Desenvolvedor / Engenheiro

# semantic i18n key (#2542)
admin-onboarding-role-product-manager = Gerente de produto

# semantic i18n key (#2542)
admin-onboarding-role-customer-support = Suporte ao cliente

# semantic i18n key (#2542)
admin-onboarding-role-executive = Executivo / Fundador

# semantic i18n key (#2542)
admin-onboarding-use-case-label = O que você quer construir?

# semantic i18n key (#2542)
admin-onboarding-use-case-placeholder = Selecione o caso de uso principal...

# semantic i18n key (#2542)
admin-onboarding-usecase-support-bot = Bot de suporte ao cliente

# semantic i18n key (#2542)
admin-onboarding-usecase-sales-assistant = Assistente de vendas

# semantic i18n key (#2542)
admin-onboarding-usecase-internal-kb = Base de conhecimento interna

# semantic i18n key (#2542)
admin-onboarding-usecase-lead-generation = Geração de leads

# semantic i18n key (#2542)
admin-onboarding-usecase-employee-onboarding = Integração de funcionários

# semantic i18n key (#2542)
admin-onboarding-usecase-ecommerce = Assistente de e-commerce

# semantic i18n key (#2542)
admin-onboarding-usecase-other = Outra coisa

# semantic i18n key (#2542)
admin-onboarding-hear-about-label = Como você conheceu a gente?

# semantic i18n key (#2542)
admin-onboarding-source-search = Mecanismo de busca

# semantic i18n key (#2542)
admin-onboarding-source-social = Redes sociais

# semantic i18n key (#2542)
admin-onboarding-source-friend = Amigo / Colega

# semantic i18n key (#2542)
admin-onboarding-create-org-title = Crie sua organização

# semantic i18n key (#2542)
admin-onboarding-create-org-subtitle = Sua organização é onde você gerenciará bots, membros da equipe e bases de conhecimento.

# semantic i18n key (#2542)
admin-onboarding-org-name = Nome da organização

# semantic i18n key (#2542)
admin-onboarding-org-name-hint = Isso ficará visível para os membros da sua equipe

# semantic i18n key (#2542)
admin-onboarding-org-url = URL da organização

# semantic i18n key (#2542)
admin-onboarding-org-url-prefix = app.generalbots.com/

# semantic i18n key (#2542)
admin-onboarding-org-url-hint = Apenas letras minúsculas, números e hífens

# semantic i18n key (#2542)
admin-onboarding-team-size = Tamanho da equipe

# semantic i18n key (#2542)
admin-onboarding-team-size-placeholder = Quantas pessoas usarão isso?

# semantic i18n key (#2542)
admin-onboarding-team-just-me = Só eu

# semantic i18n key (#2542)
admin-onboarding-industry-placeholder = Selecione seu setor (opcional)

# semantic i18n key (#2542)
admin-onboarding-industry-technology = Tecnologia

# semantic i18n key (#2542)
admin-onboarding-industry-healthcare = Saúde

# semantic i18n key (#2542)
admin-onboarding-industry-finance = Finanças / Bancos

# semantic i18n key (#2542)
admin-onboarding-industry-retail = Varejo / E-commerce

# semantic i18n key (#2542)
admin-onboarding-industry-education = Educação

# semantic i18n key (#2542)
admin-onboarding-industry-manufacturing = Manufatura

# semantic i18n key (#2542)
admin-onboarding-industry-consulting = Consultoria / Serviços

# semantic i18n key (#2542)
admin-onboarding-industry-government = Governo

# semantic i18n key (#2542)
admin-onboarding-industry-nonprofit = Sem fins lucrativos

# semantic i18n key (#2542)
admin-onboarding-choose-plan-title = Escolha seu plano

# semantic i18n key (#2542)
admin-onboarding-choose-plan-subtitle = Selecione o plano que melhor atende às suas necessidades. Você pode fazer upgrade ou downgrade a qualquer momento.

# semantic i18n key (#2542)
admin-onboarding-plan-free = Gratuito

# semantic i18n key (#2542)
admin-onboarding-plan-free-desc = Para indivíduos e pequenos projetos

# semantic i18n key (#2542)
admin-onboarding-per-month = /mês

# semantic i18n key (#2542)
admin-onboarding-select-free = Selecionar gratuito

# semantic i18n key (#2542)
admin-onboarding-most-popular = Mais popular

# semantic i18n key (#2542)
admin-onboarding-plan-pro-desc = Para equipes em crescimento

# semantic i18n key (#2542)
admin-onboarding-select-pro = Selecionar Pro

# semantic i18n key (#2542)
admin-dashboard-organization-title = Painel da organização

# semantic i18n key (#2542)
admin-dashboard-organization-subtitle = Visão geral da atividade, membros e integridade do sistema da sua organização

# semantic i18n key (#2542)
admin-dashboard-team-members = Membros da equipe

# semantic i18n key (#2542)
admin-dashboard-system-uptime = Tempo de atividade do sistema

# semantic i18n key (#2542)
admin-dashboard-api-server = Servidor de API

# semantic i18n key (#2542)
admin-dashboard-operational = Operacional

# semantic i18n key (#2542)
admin-dashboard-latency-45ms = Latência: 45ms

# semantic i18n key (#2542)
admin-dashboard-requests-1-2k-min = Requisições: 1,2 mil/min

# semantic i18n key (#2542)
admin-dashboard-connections-45-100 = Conexões: 45/100

# semantic i18n key (#2542)
admin-dashboard-query-time-12ms = Tempo de consulta: 12ms

# semantic i18n key (#2542)
admin-dashboard-vector-database = Banco de dados vetorial

# semantic i18n key (#2542)
admin-dashboard-vectors-2-4m = Vetores: 2,4M

# semantic i18n key (#2542)
admin-dashboard-search-8ms = Busca: 8ms

# semantic i18n key (#2542)
admin-dashboard-tokens-125k-min = Tokens: 125 mil/min

# semantic i18n key (#2542)
admin-dashboard-latency-850ms = Latência: 850ms

# semantic i18n key (#2542)
admin-dashboard-high-usage = Uso alto

# semantic i18n key (#2542)
admin-dashboard-used-34-5gb = Usado: 34,5 GB

# semantic i18n key (#2542)
admin-dashboard-iops-2-1k = IOPS: 2,1 mil

# semantic i18n key (#2542)
admin-dashboard-members-filter = Membros

# semantic i18n key (#2542)
admin-dashboard-customer-support-bot = Bot de suporte ao cliente

# semantic i18n key (#2542)
admin-dashboard-security-alert = Alerta de segurança:

# semantic i18n key (#2542)
admin-dashboard-customer-feedback-survey = Pesquisa de feedback do cliente

# semantic i18n key (#2542)
admin-dashboard-sales-assistant = Assistente de vendas

# semantic i18n key (#2542)
admin-dashboard-load-more-activity = Carregar mais atividades

# semantic i18n key (#2542)
admin-dashboard-john-smith = John Smith

# semantic i18n key (#2542)
admin-dashboard-role-distribution = Distribuição de funções

# semantic i18n key (#2542)
admin-dashboard-manage-roles = Gerenciar funções

# semantic i18n key (#2542)
admin-dashboard-bot-status = Status dos bots

# semantic i18n key (#2542)
admin-dashboard-manage-bots = Gerenciar bots

# semantic i18n key (#2542)
admin-dashboard-handles-customer-inquiries = Atende consultas de clientes

# semantic i18n key (#2542)
admin-dashboard-product-recommendations = Recomendações de produtos

# semantic i18n key (#2542)
admin-dashboard-hr-assistant = Assistente de RH

# semantic i18n key (#2542)
admin-dashboard-employee-questions = Perguntas de funcionários

# semantic i18n key (#2542)
admin-dashboard-it-helpdesk = Suporte de TI

# semantic i18n key (#2542)
admin-dashboard-technical-support = Suporte técnico

# semantic i18n key (#2542)
admin-dashboard-pending-invitations = Convites pendentes

# semantic i18n key (#2542)
admin-dashboard-loading-invitations = Carregando convites…

# semantic i18n key (#2542)
admin-dashboard-invite-member = Convidar membro

# semantic i18n key (#2542)
admin-dashboard-bulk-invite = Convite em massa

# semantic i18n key (#2542)
admin-dashboard-emails-label = E-mails (um por linha, separados por vírgula ou ponto e vírgula)

# semantic i18n key (#2542)
admin-dashboard-manage-users = Gerenciar usuários

# semantic i18n key (#2542)
admin-dashboard-roles-permissions = Funções e permissões

# semantic i18n key (#2542)
workspace-placeholder-untitled = Sem título

# semantic i18n key (#2542)
admin-dashboard-placeholder-invite-email = colega@exemplo.com
admin-dashboard-placeholder-bulk-emails = a@exemplo.com
b@exemplo.com

# semantic i18n key (#2542)
admin-roles-placeholder-search = Pesquisar funções...
admin-roles-placeholder-filter-available = Filtrar disponíveis...
admin-roles-placeholder-filter-assigned = Filtrar atribuídas...
admin-roles-placeholder-name-example = ex.: content_editor
admin-roles-placeholder-display-name-example = ex.: Editor de conteúdo
admin-roles-placeholder-description = Descreva para que serve esta função...
admin-roles-placeholder-search-users = Digite para pesquisar usuários...
admin-roles-placeholder-search-groups = Digite para pesquisar grupos...

# semantic i18n key (#2542)
admin-onboarding-placeholder-full-name = João Silva
admin-onboarding-placeholder-org-name = Empresa Exemplo
admin-onboarding-placeholder-org-slug = exemplo
admin-onboarding-team-2-5 = 2-5 pessoas
admin-onboarding-team-6-20 = 6-20 pessoas
admin-onboarding-team-21-50 = 21-50 pessoas
admin-onboarding-team-51-plus = 50+ pessoas
# semantic i18n key (#2542)
admin-ops-configure-alerts = Configurar alertas
admin-ops-trace-search-placeholder = Buscar ID de rastreamento...
admin-ops-traces-slow = Lento (>500ms)

# -----------------------------------------------------------------------------
# #2328 — loading / empty / error state copy
# -----------------------------------------------------------------------------
workspace-state-empty-recent-title = Nada aberto ainda
workspace-state-empty-recent-desc = As páginas que você abre aparecem aqui, para continuar de onde parou.
workspace-state-empty-favorites-title = Ainda não há favoritos
workspace-state-empty-favorites-desc = Marque uma página como favorita para mantê-la no topo da barra lateral.
workspace-state-empty-pages-title = Ainda não há páginas
workspace-state-empty-pages-desc = As páginas são as notas e documentos deste espaço. Crie a primeira.

# -----------------------------------------------------------------------------
# #2604 — Protection panel (status comes from /api/security/protection)
# -----------------------------------------------------------------------------
protection-title = Proteção
protection-subtitle = Ferramentas de segurança reportadas pelo servidor — nunca um estado "ativado" fixo.
protection-scanner-status = Estado do verificador
protection-loading = Carregando estado do verificador…
protection-unknown = desconhecido
protection-days-old = {days} dias
protection-unknown-tool = ferramenta desconhecida
protection-active = Ativo
protection-not-scanning = SEM VERIFICAÇÃO — nenhum verificador ativo
protection-version = Versão
protection-signature-age = Idade das assinaturas
protection-last-scan = Última verificação
protection-never = nunca
protection-run-scan = Executar verificação
protection-opt-out = Envios NÃO são verificados: importações sem verificação estão permitidas.
protection-no-scanner = Nenhum verificador registrado.
protection-quarantine = Quarentena
protection-tool = Ferramenta
protection-list = Listar arquivos em quarentena
protection-quarantine-empty = Nenhum arquivo em quarentena.
protection-restore = Restaurar
protection-action-failed = A ação falhou.
protection-load-error = O estado do verificador não está disponível.
protection-clamav = ClamAV
protection-lmd = LMD
protection-quarantined-count = {count} em quarentena

# semantic i18n keys (UI audit)
workspace-saved = Salvo
workspace-opened = Aberto
workspace-open-failed = Não foi possível abrir a página
workspace-save-failed = Falha ao salvar
workspace-untitled = Sem título
workspace-start-typing = Comece a digitar…
workspace-move-moved = Página movida
workspace-move-failed = Não foi possível mover a página
workspace-move-cycle = Uma página não pode ser movida para dentro de si mesma ou de uma subpágina
workspace-move-conflict = Esta página mudou em outro lugar. A árvore foi atualizada.
workspace-undo-move = Desfazer movimentação
