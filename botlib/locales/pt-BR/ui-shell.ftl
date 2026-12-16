# =============================================================================
# General Bots — pt-BR — Desktop shell, navigation, controls
#
# Split from ui.ftl (#2087). English is the source of truth: author keys in
# botlib/locales/en/ and never define the same key in two files.
# =============================================================================

# =============================================================================
# General Bots - Traduções da Interface (Português Brasileiro)
# =============================================================================
# -----------------------------------------------------------------------------
# Navegação
# -----------------------------------------------------------------------------
nav-home = Início
nav-chat = Chat
nav-drive = Arquivos
nav-tasks = Tarefas
nav-mail = E-mail
nav-calendar = Calendário
nav-meet = Reuniões
nav-paper = Documentos
nav-research = Pesquisa
nav-analytics = Análises
nav-settings = Configurações
nav-admin = Administração
nav-monitoring = Monitoramento
nav-sources = Fontes
nav-tools = Ferramentas
nav-attendant = Atendente
nav-xrm = XRM
nav-billing = Faturamento
nav-products = Produtos
nav-tickets = Chamados
nav-docs = Documentos
nav-sheet = Planilhas
nav-slides = Apresentações
nav-social = Social
nav-all-apps = Todos os Apps
nav-people = Pessoas
nav-editor = Editor
nav-dashboards = Painéis
nav-security = Segurança
nav-designer = Designer
nav-project = Projeto
nav-canvas = Canvas
nav-goals = Metas
nav-player = Player
nav-workspace = Área de Trabalho
nav-video = Vídeo
nav-learn = Aprender

# -----------------------------------------------------------------------------
# Painel Principal
# -----------------------------------------------------------------------------
dashboard-title = Painel
dashboard-welcome = Bem-vindo de volta, { $name }!
dashboard-quick-actions = Ações Rápidas
dashboard-recent-activity = Atividade Recente
dashboard-no-activity = Nenhuma atividade recente. Comece a explorar!
dashboard-analytics = Análises

# -----------------------------------------------------------------------------
# Ações Rápidas
# -----------------------------------------------------------------------------
quick-start-chat = Iniciar Chat
quick-upload-files = Enviar Arquivos
quick-new-task = Nova Tarefa
quick-compose-email = Escrever E-mail
quick-start-meeting = Iniciar Reunião
quick-new-event = Novo Evento

# -----------------------------------------------------------------------------
# Cards dos Aplicativos
# -----------------------------------------------------------------------------
app-chat-name = Chat
app-chat-desc = Conversas com IA. Faça perguntas, obtenha ajuda e automatize tarefas.
app-drive-name = Arquivos
app-drive-desc = Armazenamento em nuvem para seus arquivos. Envie, organize e compartilhe.
app-tasks-name = Tarefas
app-tasks-desc = Mantenha-se organizado com listas de tarefas, prioridades e prazos.
app-mail-name = E-mail
app-mail-desc = Cliente de e-mail com escrita assistida por IA e organização inteligente.
app-calendar-name = Calendário
app-calendar-desc = Agende reuniões, eventos e gerencie seu tempo de forma eficaz.
app-meet-name = Reuniões
app-meet-desc = Videoconferência com compartilhamento de tela e transcrição ao vivo.
app-docs-aliases = Docs, Doc, Documento, Documentos, Editor de documentos
app-paper-name = Editor de Texto
app-paper-aliases = Paper, Papel, Texto, Escrita, Notas, Rascunho
app-paper-desc = Escreva documentos com assistência de IA. Notas, relatórios e mais.
app-research-name = Pesquisa
app-research-desc = Busca e descoberta com IA em todas as suas fontes.
app-analytics-name = Análises
app-analytics-desc = Painéis e relatórios para acompanhar uso e insights.

# -----------------------------------------------------------------------------
# Cabeçalho do Suite
# -----------------------------------------------------------------------------
suite-title = General Bots Suite
suite-tagline = Seu espaço de trabalho com IA. Converse, colabore e crie.
suite-new-intent = Nova Intenção

# -----------------------------------------------------------------------------
# Painel de IA
# -----------------------------------------------------------------------------
ai-developer = Desenvolvedor IA
ai-developing = Desenvolvendo: { $project }
ai-quick-actions = Ações Rápidas
ai-add-field = Adicionar campo
ai-change-color = Mudar cor
ai-add-validation = Adicionar validação
ai-export-data = Exportar dados
ai-placeholder = Digite suas modificações...
ai-thinking = IA está pensando...
ai-status-online = Online
ai-status-offline = Offline

# -----------------------------------------------------------------------------
# Busca
# -----------------------------------------------------------------------------
search-placeholder = Buscar...
search-no-results = Nenhum resultado encontrado
search-results = { $count ->
    [one] { $count } resultado
   *[other] { $count } resultados
}
search-in-progress = Buscando...
search-advanced = Busca Avançada
search-filters = Filtros
search-clear-filters = Limpar Filtros

# -----------------------------------------------------------------------------
# Paginação
# -----------------------------------------------------------------------------
# -----------------------------------------------------------------------------
# Tabelas
# -----------------------------------------------------------------------------
table-no-data = Nenhum dado disponível
table-loading = Carregando dados...
table-actions = Ações
table-select-all = Selecionar Todos
table-deselect-all = Desmarcar Todos
table-export = Exportar
table-import = Importar

# -----------------------------------------------------------------------------
# Formulários
# -----------------------------------------------------------------------------
form-required = Obrigatório
form-optional = Opcional
form-submit = Enviar
form-reset = Redefinir
form-clear = Limpar
form-uploading = Enviando...
form-processing = Processando...

# -----------------------------------------------------------------------------
# Modais / Diálogos
# -----------------------------------------------------------------------------
modal-confirm-title = Confirmar Ação
modal-confirm-message = Tem certeza que deseja prosseguir?
modal-delete-title = Confirmação de Exclusão
modal-delete-message = Esta ação não pode ser desfeita. Tem certeza?

# -----------------------------------------------------------------------------
# Dicas de Ferramentas
# -----------------------------------------------------------------------------
tooltip-copy = Copiar para área de transferência
tooltip-copied = Copiado!
tooltip-expand = Expandir
tooltip-collapse = Recolher
tooltip-refresh = Atualizar
tooltip-download = Baixar
tooltip-upload = Enviar
tooltip-print = Imprimir
tooltip-fullscreen = Tela Cheia
tooltip-exit-fullscreen = Sair da Tela Cheia

# -----------------------------------------------------------------------------
# Rótulos Comuns (adicionais)
# -----------------------------------------------------------------------------
label-username = Nome de usuário
label-email = E-mail
label-display-name = Nome de Exibição
label-password = Senha
label-role = Função
label-group-name = Nome do Grupo
label-hostname = Nome do Host
label-record-type = Tipo de Registro
label-target = Destino
label-your-name = Seu Nome

# -----------------------------------------------------------------------------
# Ações (adicionais)
# -----------------------------------------------------------------------------
action-register = Registrar

# -----------------------------------------------------------------------------
# Notificações
# -----------------------------------------------------------------------------
notifications-title = Notificações
notifications-clear = Limpar tudo
notifications-empty = Nenhuma notificação
notifications-clear-read = Limpar lidas
notifications-clear-item = Limpar
notifications-state-delivered = Nova
notifications-state-seen = Vista
notifications-state-acted = Concluída
notifications-mark-unread = Marcar como não lida

# #1853 — desktop chrome, launchers and notification settings.
window-ready = Pronto
window-loading = Carregando aplicativo…
window-minimize = Minimizar
window-maximize = Maximizar
window-fullscreen = Tela cheia
window-exit-fullscreen = Sair da tela cheia
window-close = Fechar
app-loading = Aplicativo carregando…
start-menu-search-placeholder = Digite para encontrar um aplicativo…
start-menu-recent = Recentes
start-menu-no-apps = Nenhum aplicativo encontrado
start-menu-user = Usuário
category-ai = IA
category-business = Negócios
category-office = Escritório
category-dev = Desenvolvimento
category-system = Sistema
category-tools = Ferramentas
sidebar-apps = Aplicativos
sidebar-apps-toggle = Mostrar/ocultar aplicativos
sidebar-apps-toggle-aria = Alternar painel de aplicativos
sidebar-apps-filter = Filtrar aplicativos…
sidebar-apps-filter-aria = Filtrar aplicativos
sidebar-preview = Modo de visualização
sidebar-preview-hint = Mostrar os aplicativos que ainda estão em visualização
sidebar-preview-toggle = Alternar modo de visualização
sidebar-app-preview-title = {app} (visualização)
sidebar-apps-count = {count} aplicativos
sidebar-apps-count-preview = {count} (+ {preview} em visualização)
spotlight-placeholder = Pesquise aplicativos, arquivos… ou digite um objetivo para o Concierge
spotlight-hint = ↑↓ navegar · Enter executar · Ctrl+Space ou Esc fechar
spotlight-empty = Nenhum resultado
spotlight-goal = Planejar objetivo no Chat: “{goal}”
spotlight-goal-subtitle = Concierge · planejar um objetivo no Chat
palette-placeholder = Pesquise aplicativos e comandos. Ou digite @ <comando> para enviar ao assistente...
palette-empty = Nenhum aplicativo ou comando correspondente
palette-empty-command = Nenhum comando corresponde a "{query}". Nada foi enviado.
palette-kind-app = Aplicativo
palette-hint = ↑↓ navegar · Enter executar · Esc fechar · Ctrl+K alternar
palette-open-app = Abrir {app}
palette-value-prompt = {name}: {summary} — valor para {key}:
palette-execute = Executar {method} {path} e resumir o resultado.
palette-use-command = Use o comando {command} para {summary}.
toast-dismiss = Dispensar
settings-language-display = Idioma de exibição
settings-language-display-desc = Escolha o idioma da interface do aplicativo
settings-language-regional = Configurações regionais
settings-language-regional-desc = Configure formatos de data, hora e números
settings-language-date-format = Formato de data
settings-language-time-format = Formato de hora
settings-language-timezone = Fuso horário
settings-language-first-day = Primeiro dia da semana
settings-language-time-12h = 12 horas (1:30 PM)
settings-language-time-24h = 24 horas (13:30)
settings-language-sunday = Domingo
settings-language-monday = Segunda-feira
settings-email-notifications-desc = Enviadas pelo remetente de notificações do espaço de trabalho, nunca por uma caixa Gmail/Outlook conectada.
settings-push-enable = Ativar notificações push
settings-push-enable-desc = Receba notificações push do navegador
settings-push-sound = Som
settings-push-sound-desc = Reproduzir som para notificações
settings-desktop-notifications = Notificações da área de trabalho
settings-desktop-notifications-desc = Mostrar notificações na área de trabalho
settings-badge-count = Contador de indicador
settings-badge-count-desc = Mostrar indicador de não lidas
settings-save-preferences = Salvar preferências
settings-notifications-saved = Preferências de notificação salvas
settings-notification-recipient = Caixa de entrega
settings-notification-recipient-desc = Deixe em branco para usar sua conta principal do Mail ou o e-mail do perfil.
language-search-placeholder = Pesquisar idiomas…
settings-profile-title = Configurações de Perfil
settings-security-title = Configurações de Segurança

# semantic i18n key (#2542)
apps-menu-placeholder-search = Pesquisar aplicativos...
apps-menu-aria-search = Pesquisar aplicativos
apps-menu-aria-close = Fechar menu de aplicativos

# --- #2921 missing keys added to every locale catalogue ---
palette-kind-tour = Visita guiada
palette-show-tour = Mostrar visita guiada
palette-show-tour-hint = Mostrar a visita guiada do produto
palette-resume-tour = Retomar tour: { $app }
palette-restart-tour = Reiniciar tour: { $app }
palette-skip-tour = Pular tour: { $app }
sidebar-app-hide = Ocultar { $app } desta barra
sidebar-apps-count-off = { $count } ocultos
sidebar-apps-empty = Nenhum aplicativo para mostrar
sidebar-apps-manage = Gerenciar aplicativos
sidebar-apps-manage-all = Mostrar todos
sidebar-apps-manage-close = Fechar
sidebar-apps-manage-empty = Nenhum aplicativo disponível
sidebar-apps-manage-summary = { $on } de { $total } exibidos
sidebar-apps-none = Nenhum aplicativo
toast-open = Abrir

# Assistant shell — knowledge-base source blocks
trecho = trecho
trechos = trechos

# Assistant/Drive shell keys integrated from the gbgov edition
arquivo = file
arquivos = files
assistant-agent-backend-off = Agent backend is off
assistant-requires-agent-mode = Requer o Modo Agente
assistant-agent-mode-disabled = É necessário instalar o Modo Agente para usar agentes por assinatura.
assistant-agent-locked-hint = Agent is locked for this model
assistant-agent-locked-tip = Choose another model to use the agent
assistant-regenerate-older = Regenerating an older answer starts a new turn
caracteres = characters
corrigido = fixed
de = of
drive-actions = Actions
drive-folders = Folders
drive-usage-hint = Storage used
drive-used = Used
item = item
itens = items
linha = line
linhas = lines
resultado = result
resultados = results
shell-close = Close
shell-conversations = Conversations
shell-machine = Machine

# Assistant shell — literal keys
assistant-vm-wants = The agent wants to perform an action
assistant-vm-wants-command = The agent wants to run a command on the machine
drive-label = Drive

# Chat / assistant parity — VM consent and subscription-agent UI keys
chat-vm-consent-assistant = Assistente
chat-vm-consent-subject = Agente
chat-vm-consent-wants = O agente quer realizar uma ação
chat-vm-consent-wants-command = O agente quer executar um comando
chat-vm-consent-kicker = Precisa da sua permissão
chat-vm-consent-command-label = Comando
chat-vm-consent-where = Onde
chat-vm-consent-where-vm = Máquina Virtual
chat-vm-consent-where-drive = seu Drive
chat-vm-consent-destination = Destino
chat-vm-consent-language = Linguagem
chat-vm-consent-packages = Instala da internet
chat-vm-consent-from = Origem
chat-vm-consent-background = Roda em segundo plano
chat-vm-consent-repair = Versão corrigida do programa
chat-vm-consent-protected = Este pedido envolve as credenciais do agente: só pode ser permitido uma vez.
chat-vm-consent-all-note = Permitir tudo cobre todas as ações deste agente nesta conversa, só dentro da Máquina Virtual.
chat-vm-consent-outside-note = Esta ação sai da Máquina Virtual: permitir tudo não a cobre.
chat-vm-consent-allow-once = Permitir uma vez
chat-vm-consent-allow-conversation = Permitir nesta conversa
chat-vm-consent-allow-all = Permitir tudo
chat-vm-consent-deny = Negar
chat-vm-consent-outcome-all = Permissão total nesta conversa
chat-vm-consent-outcome-conversation = Permitido nesta conversa
chat-vm-consent-outcome-once = Permitido uma vez
chat-vm-consent-outcome-denied = Negado por você: nada foi executado
chat-vm-consent-outcome-failed = Não foi possível registrar sua decisão
chat-vm-consent-forbidden = Esta decisão não pôde ser registrada aqui. O pedido continua aberto.
chat-vm-consent-announce = Pedido de permissão aberto. Pressione Alt+P para responder.
chat-vm-consent-still-open = Há um pedido de permissão aberto. Escolha uma opção; Negar não executa nada.
chat-vm-consent-waiting = Aguardando sua permissão
chat-vm-all-chip = Permissão total
chat-vm-all-scope = só dentro da Máquina Virtual
chat-vm-all-revoke = Revogar
chat-vm-all-revoked = Permissão total revogada
chat-vm-send-head = Confirmação
chat-vm-send-text = Enviar agora cancela o pedido de permissão aberto. Enviar mesmo assim?
chat-vm-send-back = Voltar ao pedido
chat-vm-send-go = Enviar
chat-vm-engine-local-short = Local
chat-vm-engine-local-group = Modelos locais
chat-vm-engine-local-detail = Neste computador
chat-vm-engine-free-short = Gratuito
chat-vm-engine-free-group = Modelo gratuito
chat-vm-engine-free-detail = Modelo gratuito
chat-vm-engine-own-short = Chave própria
chat-vm-engine-own-group = Chaves próprias
chat-vm-engine-own-detail = Servidor ou chave própria
chat-vm-engine-sub-short = Assinatura
chat-vm-engine-sub-group = Assinaturas
chat-vm-engine-sub-detail = Agente por assinatura
chat-vm-agent-locked-tip = O agente selecionado roda na Máquina Virtual; escolha outro modelo para desligá-lo
chat-vm-agent-locked-note = roda na Máquina Virtual, então o interruptor do Agente fica ligado enquanto ele está selecionado. Escolha outro modelo para desligá-lo.
atende = atende
assistant-no-update = Nenhuma atualização disponível

# #3379 / #3422 / #3423 — unsaved-work guard, shared close-all prompt and announcement dedupe
window-unsaved = Alterações não salvas
window-unsaved-close-title = Fechar janela?
window-unsaved-close-message = Descartar as alterações não salvas em { $window }?
window-unsaved-close-accept = Descartar alterações
close-all-title = Fechar todas as janelas?
close-all-unsaved-message = Estas janelas têm alterações não salvas: { $windows }
close-all-accept = Fechar sem salvar
close-all-cancel = Manter abertas
toast-repeated = Repetido { $count } vezes
close-all-incomplete-title = Algumas janelas permaneceram abertas
close-all-incomplete-message = Estas janelas não puderam ser fechadas: { $windows }

# #3599 — command palette ranking, grouping and truncation.
palette-title = Paleta de comandos
palette-aria-label = Pesquisar apps, comandos e tours
palette-filter-label = Filtrar por app
palette-results-label = Resultados
palette-group-actions = Ações
palette-group-apps = Aplicativos
palette-group-help = Ajuda
palette-filter-all-apps = Todos os apps
palette-empty-hint = Comece a digitar o nome de um app ou comando. Nada é executado até você pressionar Enter.
palette-needs = Requer: {fields}
palette-more = Mostrar mais {count} ({shown} de {total})
palette-count = {shown} de {total} resultados
palette-kind-action = Ação
palette-draft-title = Rascunho do Chat
palette-draft-hint = Seu rascunho do Chat não enviado foi mantido. Escolha o que fazer com este prompt.
palette-draft-preview-label = Prompt proposto
palette-draft-keep = Continuar escrevendo
palette-draft-insert = Inserir no cursor
palette-draft-replace = Substituir rascunho
palette-draft-stale = O rascunho do Chat mudou, então o prompt não foi inserido.

window-menu = Menu da janela
window-restore = Restaurar
