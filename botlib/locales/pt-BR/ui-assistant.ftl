# Assistant shell — chrome, chat, consent, Drive and Sources (#3293)
#
# Portuguese (Brazil). The shell rewrites `.` to `-` before reading the
# catalogue (modules/01_state.js, A.t), so these ids are the dashed form of the
# `assistant.x` / `settings.x` keys the modules call. The wording is the one the
# bundled assistant/i18n/pt-BR.js already ships.

# ─── Sidebar, chat header, composer

assistant-new-chat = Nova conversa
assistant-search = Pesquisar…
assistant-drive = Drive
assistant-settings = Configurações
assistant-placeholder = Como posso ajudar?
assistant-good-morning = Bom dia
assistant-good-afternoon = Boa tarde
assistant-good-evening = Boa noite
assistant-today = Hoje
assistant-yesterday = Ontem
assistant-earlier = Anteriores
assistant-untitled = Sem título
assistant-user = Usuário
assistant-copy = Copiar
assistant-copied = Copiado
assistant-wrap = Quebrar linha
assistant-code-lang = Código
assistant-text-lang = Texto
assistant-nowrap = Não quebrar
assistant-rename = Renomear
assistant-delete = Excluir
assistant-delete-confirm = Excluir esta conversa?
assistant-connected = Conectado
assistant-connecting = Conectando…
assistant-disconnected = Desconectado
assistant-on-this-computer = neste computador
assistant-on-your-network = na sua rede
assistant-external = externo
assistant-send = Enviar
assistant-stop = Parar de gerar
assistant-attach = Anexar arquivo
assistant-sign-out = Sair
assistant-drive-error = Não foi possível carregar o Drive.
assistant-reasoning = Raciocínio
assistant-thinking = Pensando…
assistant-thought-for = Pensou durante
assistant-reconnecting = Reconectando…
assistant-reconnected = Conexão restabelecida
assistant-scroll-bottom = Ir para o fim
assistant-sources = Fontes
assistant-details = Detalhes
assistant-tool-unavailable = Ferramenta indisponível nesta edição
assistant-save-send = Salvar e enviar
assistant-wait-response = Aguarde a resposta terminar
assistant-cancel = Cancelar
assistant-confirm-continue = Continuar
assistant-export = Exportar
assistant-export-md = Exportar Markdown
assistant-export-error = Não foi possível exportar a conversa
assistant-print = Imprimir / PDF

# ─── Errors

assistant-error-generic = Ocorreu um erro. Tente novamente.
assistant-error-model-unreachable = Não foi possível conectar ao modelo de linguagem.
assistant-error-model-auth = As credenciais do modelo foram recusadas.
assistant-error-model-rate-limited = O modelo está limitando as requisições. Aguarde um momento.
assistant-error-model-error = O modelo retornou um erro.
assistant-error-timeout = A solicitação expirou.
assistant-error-context-exceeded = Esta conversa ficou maior do que o modelo consegue ler de uma vez. Comece uma nova conversa ou envie um arquivo menor.
assistant-open-model-settings = Abrir as configurações do modelo
assistant-retry = Tentar novamente
assistant-load-error = Não foi possível carregar esta conversa.

# ─── Consent and the Virtual Machine permission cards

assistant-consent-title = Solicitação de permissão
assistant-consent-allow = Permitir uma vez
assistant-consent-deny = Negar
assistant-consent-granted = Permitido
assistant-consent-denied = Negado
assistant-consent-failed = Não foi possível registrar a decisão
assistant-consent-expired = Esta solicitação expirou.
assistant-consent-forbidden = Esta decisão não pôde ser registrada aqui.
assistant-consent-open-row = Pedido em aberto
assistant-vm-agent-chat = Assistente
assistant-vm-wants-file-read = { $agent } quer ler um arquivo na Máquina Virtual
assistant-vm-wants-file-write = { $agent } quer alterar um arquivo na Máquina Virtual
assistant-vm-wants-file-delete = { $agent } quer apagar um arquivo na Máquina Virtual
assistant-vm-wants-browser = { $agent } quer acessar a internet pela Máquina Virtual
assistant-vm-wants-network = { $agent } quer instalar pacotes da internet na Máquina Virtual
assistant-vm-wants-drive-save = { $agent } quer salvar arquivos da Máquina Virtual no seu Drive
assistant-vm-wants-external-save = { $agent } quer enviar arquivos da Máquina Virtual para um drive externo ({ $provider })
assistant-vm-repair = Versão corrigida do programa
assistant-vm-background = Roda em segundo plano
assistant-vm-language = Idioma:
assistant-vm-packages = Instala da internet:
assistant-vm-from = Origem:
assistant-vm-protected = Este pedido envolve as credenciais do agente: só pode ser permitido uma vez.
assistant-vm-allow-once = Permitir uma vez
assistant-vm-allow-conversation = Permitir nesta conversa
assistant-vm-allow-all = Permitir tudo
assistant-vm-deny = Negar
assistant-vm-allowed-once = Permitido uma vez
assistant-vm-allowed-conversation = Permitido nesta conversa
assistant-vm-allowed-all = Permissão total nesta conversa
assistant-vm-chip = Permissão total: { $agent }
assistant-vm-revoke = Revogar
assistant-vm-revoked = Permissão total revogada
assistant-vm-agent-chat-subject = O assistente
assistant-vm-agent-subject = { $name }
assistant-vm-send-head = Confirmação
assistant-vm-send-confirm = Enviar agora cancela o pedido de permissão aberto. Enviar mesmo assim?
assistant-vm-send-go = Enviar
assistant-vm-send-back = Voltar ao pedido
assistant-vm-kicker = Precisa da sua permissão
assistant-vm-where = Onde:
assistant-vm-where-vm = Máquina Virtual
assistant-vm-dest = Destino:
assistant-vm-where-drive = seu Drive
assistant-vm-where-external = drive externo ({ $provider })
assistant-vm-all-note = Permitir tudo: todas as ações deste agente nesta conversa, só dentro da Máquina Virtual.
assistant-vm-outside-note = Sai da Máquina Virtual: “Permitir tudo” não vale para esta ação.
assistant-vm-denied = Negado por você: nada foi executado
assistant-vm-shown-typing = { $title }. Pressione Alt+P para responder.
assistant-vm-still-open = O pedido de permissão continua aberto.
assistant-vm-esc-open = Há um pedido de permissão aberto. Escolha uma opção; Negar não executa nada.
assistant-vm-waiting-row = Aguardando sua permissão
assistant-vm-all-scope = só dentro da Máquina Virtual

# ─── Settings chrome

settings-back = Voltar à conversa
settings-model = Modelo
settings-agent-runtime = Modo Agente
settings-current-model = Modelo atual
settings-bg-opacity = Opacidade
settings-bg-scale = Escala
settings-frost = Camada fosca (desfoque)
settings-slider-reset = Padrão
settings-retry = Tentar novamente
settings-text-small = Pequeno
settings-text-default = Padrão
settings-text-large = Grande
settings-text-xlarge = Muito grande
settings-preview-windowed = Suite em janelas
settings-preview-windowed-title = Suite em janelas (prévia)
settings-preview-windowed-desc = Abre o gerenciador de janelas clássico da suite com o Chat numa janela e todos os aplicativos disponíveis. O assistente continua sendo o padrão.
settings-preview-windowed-open = Abrir a suite em janelas
assistant-agent-label = Agente
assistant-agent-on-tip = Agente ativado: o assistente pode executar comandos neste computador
assistant-agent-off-tip = Agente desativado: o assistente responde apenas com texto
assistant-agent-unavailable = O modo Agente não está disponível neste computador. Veja o que é necessário em Configurações › Modelo › Agente por assinatura.

# ─── Drive

drive-name = Nome
drive-size = Tamanho
drive-modified = Modificado
drive-root = Drive
drive-loading = Carregando...
drive-empty-title = Nenhum arquivo ainda
drive-empty-desc = Envie arquivos pelo botão acima ou arraste-os para cá.
drive-empty-search-title = Nada encontrado
drive-empty-search-desc = Nenhum arquivo com “{ $query }” no nome.
drive-empty-inbox-desc = Os arquivos que você anexar numa conversa aparecem aqui.
drive-empty-desc-long = Envie arquivos pelo botão acima ou arraste-os para cá. Depois, use qualquer um deles numa conversa.
drive-empty-limit = PDF · WORD · EXCEL · IMAGENS · ATÉ
drive-error-title = Erro ao carregar
drive-error-desc = Verifique a conexão e tente novamente.
drive-uploading = Enviando...
drive-upload-done = Envio concluído
drive-replaced = substituído
drive-upload-failed = falhou
drive-upload-failed-title = Envio não concluído
drive-search-empty = Nenhum resultado encontrado
drive-folder-prompt = Nome da nova pasta:
drive-folder-error = Erro ao criar pasta
drive-folder-exists = Já existe um item com esse nome
drive-delete-confirm = Excluir
drive-rename-exists = Já existe um item com esse nome
drive-rename-error = Erro ao renomear
drive-download-error = Erro ao baixar
drive-preview-error = Erro ao visualizar
drive-fetching = Carregando arquivo...
drive-attached = Arquivo anexado à conversa
drive-chat-attachments = Anexos das conversas
drive-conversation-files = Arquivos das conversas
drive-storage-unavailable = O armazenamento está indisponível no momento.
drive-version-history = Histórico de versões
drive-share-link = Copiar link de compartilhamento
drive-copy-link = Copiar link
drive-versions-loading = Carregando versões...
drive-versions-empty = Nenhuma versão anterior registrada. As versões são salvas automaticamente quando você sobrescreve um arquivo.
drive-versions-restore = Restaurar
drive-versions-restored = Versão restaurada
drive-versions-denied = Você não tem permissão para ver o histórico deste arquivo.
drive-versions-restore-denied = Você não tem permissão para restaurar esta versão.
drive-link-creating = Criando link...
drive-link-denied = Você não tem permissão para compartilhar este arquivo.
attach-pdf-no-preview = A visualização de PDF não está disponível neste navegador.
attach-pasted-text = texto-colado
attach-unavailable = Conteúdo não disponível
panel-close = Fechar painel
suggestion-remove = Remover sugestão
key-models-empty = O provedor não devolveu nenhum modelo.
key-models-no-match = Nenhum modelo com esse nome.

# ─── Sources (MCP servers and Agent Skills)

settings-sources = Fontes
settings-sources-heading = Servidores e habilidades
settings-sources-desc = O que este assistente pode usar em todas as conversas: servidores MCP que acrescentam ferramentas e habilidades do agente que acrescentam procedimentos.
settings-sources-mcp-title = Servidores MCP
settings-sources-mcp-hint = Servidores que o agente chama pelo Model Context Protocol; cada um acrescenta ferramentas e recursos de interface.
settings-sources-loading-mcp = Carregando servidores MCP…
settings-sources-mcp-empty = Nenhum servidor MCP registrado
settings-sources-mcp-empty-hint = Adicione um servidor MCP no app Fontes para dar mais ferramentas ao agente.
settings-sources-mcp-count = %n configurados
settings-sources-active = Ativo
settings-sources-inactive = Desativado
settings-sources-enable = Ativar
settings-sources-disable = Desativar
settings-sources-tool-single = %n ferramenta
settings-sources-tool-count = %n ferramentas
settings-sources-skills-title = Habilidades do agente
settings-sources-skills-hint = Cole um pacote SKILL.md para ensinar um procedimento reutilizável a este bot.
settings-sources-skills-placeholder = Cole um documento SKILL.md
settings-sources-skills-import = Importar habilidade
settings-sources-loading-skills = Carregando habilidades…
settings-sources-skills-empty = Nenhuma habilidade instalada
settings-sources-skills-empty-hint = Importe o primeiro documento SKILL.md acima.
settings-sources-skills-count = %n instaladas
settings-sources-agent = Do agente
settings-sources-importing = Importando…
settings-sources-imported = %n importados
settings-sources-import-failed = Falha ao importar: %n
settings-sources-paste-first = Cole um documento SKILL.md primeiro
settings-sources-toggled = %n atualizados
settings-sources-toggle-failed = Falha ao atualizar: %n
settings-sources-remove = Remover
settings-sources-removed = %n removidos
settings-sources-remove-failed = Falha ao remover: %n
settings-sources-remove-confirm = Excluir a habilidade %n? Isso não pode ser desfeito.
settings-sources-unavailable = Fontes indisponíveis
settings-sources-unavailable-hint = O serviço de fontes não respondeu.
settings-sources-load-failed = Não foi possível carregar: %n

# ─── Machine, patterns and file kinds

assistant-loading = Carregando…
file-kind-archive = Arquivo compactado
file-kind-data-json = Dados (JSON)
file-kind-presentation-pptx = Apresentação (PPTX)
file-kind-spreadsheet-ods = Planilha (ODS)
file-kind-spreadsheet-xlsx = Planilha (XLSX)
file-kind-text = Texto
file-kind-text-document-odt = Documento de texto (ODT)
machine-configure = Configurar agentes
machine-disk-used = Disco usado
machine-image = Imagem
machine-no-accounts = Nenhum agente por assinatura conectado.
machine-no-activity = Nenhuma operação nesta sessão.
machine-no-snaps = Nenhum ponto de restauração.
machine-snap-count = Pontos de restauração
machine-snaps-off = Pontos de restauração indisponíveis.
memory-delete = Excluir
pattern-none = Nenhum
quota-no-usage-30-days = Nenhum uso nos últimos 30 dias.
shell-sidebar = Barra lateral
stay-on-local-model = Manter o modelo local
vm-reason-file-not-found = Arquivo não encontrado no Drive
vm-reason-too-large = Arquivo acima do limite de 100 MB
vm-verb-drive-save = Salvar no Drive
vm-verb-external-save = Enviar para um drive externo
vm-verb-file = Arquivo

# ─── Login recovery and file naming (carried over from the original file)

login-recovery-save = Salvar e entrar
login-recovery-saving = Salvando…
login-recovery-back = Voltar para entrar
download-failed = Erro ao baixar
no-file-named = Nenhum arquivo com “{$q}” no nome.

# ─── Shared keys with a shell-specific wording

assistant-shell-conversations = Conversas
assistant-shell-machine = Máquina Virtual
assistant-shell-close = Fechar
assistant-drive-close = Fechar
assistant-drive-folders = Pastas

# Composer (#3293)
assistant-engine = Motor
assistant-enter-sends = Enter envia · Shift+Enter quebra linha
assistant-use-drive-file = Usar arquivo do Drive

# #3363 — suite audit: explicit empty/denied/unavailable states and mobile recovery.
assistant-auth-retry = Reconectando ao seu espaço de trabalho. Nova tentativa automática — verifique a conexão.

# #3363 — suite audit: explicit empty/denied/unavailable states and mobile recovery.
assistant-title = Assistente
