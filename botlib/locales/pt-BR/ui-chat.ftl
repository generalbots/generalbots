# =============================================================================
# General Bots — pt-BR — Chat
#
# Split from ui.ftl (#2087). English is the source of truth: author keys in
# botlib/locales/en/ and never define the same key in two files.
# =============================================================================

# -----------------------------------------------------------------------------
# Chat
# -----------------------------------------------------------------------------
chat-title = Chat
chat-placeholder = Digite sua mensagem...
chat-send = Enviar
chat-new-conversation = Nova Conversa
chat-history = Histórico do Chat
chat-clear = Limpar Chat
chat-export = Exportar Chat
chat-typing = { $name } está digitando...
chat-online = Online
chat-offline = Offline
chat-mention-title = Referenciar Entidade
chat-mention-placeholder = Mensagem... (digite @ para mencionar)
chat-mention-search = Buscar entidades...
chat-mention-no-results = Nenhum resultado encontrado
chat-mention-type-hint = Digite : para buscar
chat-last-seen = Visto por último { $time }

# Traduções adicionais do Chat
chat-camera = Câmera
chat-camera-title = Tirar uma foto
chat-camera-capture = Tirar foto
chat-camera-cancel = Cancelar
chat-camera-sent = Foto enviada.
chat-camera-denied = A permissão da câmera foi negada. Autorize o acesso à câmera para o aplicativo de desktop nas configurações do sistema para tirar fotos.
chat-camera-missing = Nenhuma câmera foi encontrada neste dispositivo.
chat-camera-error = Não foi possível iniciar a câmera.
chat-camera-unsupported = Este aplicativo de desktop não oferece acesso à câmera.
voice-mode-title = Conversa por voz
voice-mode-listening = Ouvindo… fale naturalmente
voice-mode-thinking = Pensando…
voice-mode-speaking = Falando…
voice-mode-idle = Conversa por voz
voice-mode-end = Encerrar conversa por voz
chat-message-placeholder = Mensagem...

# Chat message controls and notices
chat-copy-message = Copiar mensagem
chat-copied = Copiado
chat-message-copied = Mensagem copiada
chat-copy-failed = Falha ao copiar
chat-listen-tts = Ouvir (TTS)
chat-listen-message = Ouvir esta mensagem
chat-image-unavailable = imagem indisponível
chat-open = Abrir
chat-expand = Expandir
chat-collapse = Recolher
chat-preview = Pré-visualizar
chat-consent-affected-count = Registros afetados
chat-consent-project = Projeto
chat-consent-scope = Escopo
chat-consent-operation = Operação
chat-consent-intent = Intenção
chat-consent-vibe-declined = Recusado — nenhuma execução foi iniciada para este projeto.
chat-consent-vibe-expired = Esta solicitação de consentimento expirou, então nenhuma execução foi iniciada. Peça novamente para tentar.
chat-consent-vibe-not-approved = Esta solicitação não pôde ser aprovada (pode ter expirado). Nenhuma execução foi iniciada.
chat-consent-vibe-project-changed = O projeto selecionado mudou após a revisão, então nenhuma execução foi iniciada.
chat-consent-vibe-missing-intent = A solicitação revisada não tem intenção, então nenhuma execução foi iniciada.
chat-consent-vibe-chat-unavailable = O Chat não está disponível para confirmar a execução, então nenhuma execução foi iniciada.
chat-consent-vibe-run-checking = Execução #{ $id } — verificando status…
chat-consent-vibe-run-queued = Execução #{ $id } — na fila
chat-consent-vibe-run-waiting = Execução #{ $id } — aguardando consentimento
chat-consent-vibe-run-running = Execução #{ $id } — em execução
chat-consent-vibe-run-completed = Execução #{ $id } — concluída
chat-consent-vibe-run-failed = Execução #{ $id } — falhou
chat-consent-vibe-run-cancelled = Execução #{ $id } — cancelada
chat-consent-vibe-run-unknown = Execução #{ $id } — status indisponível, abra o Run Logger
chat-consent-vibe-run-stale = Execução #{ $id } — status indisponível, abra o Run Logger
chat-consent-open-run-logger = Abrir Run Logger
chat-close-preview = Fechar pré-visualização
chat-preview-load-failed = Não foi possível carregar a pré-visualização.
chat-attachment-owner-unrecorded = Este arquivo foi enviado antes de o proprietário do anexo ser registrado; por segurança, não pode ser visualizado nem baixado. Envie-o novamente para abri-lo.
chat-show-more = Mostrar mais
chat-show-less = Mostrar menos
chat-tool = ferramenta
chat-param = parâmetro
chat-params = parâmetros
chat-tool-result = Resultado da ferramenta
chat-retry = Tentar novamente
chat-open-as-document = Abrir como documento
chat-show-more-history = mostrar mais…
chat-disconnected-reconnecting = Chat desconectado. Reconectando...
chat-connect-retrying = Não foi possível alcançar o servidor de chat. Tentando novamente...
chat-connection-lost = Conexão perdida. Tentando reconectar...
chat-attachment-sent = Anexo enviado: 
chat-attachments-sent = Anexos enviados: 
chat-message-not-delivered = Mensagem não entregue — reconectando
chat-attachment-read-failed = Não foi possível ler um anexo. Anexe novamente.
chat-attachment-queued = Conexão retornará em breve — anexo na fila
chat-reconnecting-queued = Reconectando — sua mensagem será enviada quando a conexão voltar.
chat-bot-private-signin = Este bot é privado — faça login para continuar
chat-approved-plan = Plano aprovado: 
chat-retrying-attachment = Tentando reenviar anexo
chat-expanded-preview = Visualização expandida

# #2362 — chat code/artifact control labels
chat-code-show-all = Show all
chat-code-lines = lines
chat-artifact-save-drive = Save to Drive
chat-artifact-download-svg = Download SVG
chat-artifact-download-png = Download PNG
chat-artifact-open-canvas = Open in Canvas
chat-artifact-folder = Folder (optional)
chat-artifact-kind-markdown = Markdown document
chat-artifact-kind-html = HTML page
chat-artifact-kind-code = Code
chat-artifact-words = words

# #2362 — attachment action label
chat-open-in-app = Open in app
# Assistant-look chat: transcript export and answer feedback
chat-export-actions = Ações da conversa
chat-export-md = Exportar conversa em Markdown
chat-export-print = Imprimir ou salvar em PDF
chat-export-done = Conversa exportada
chat-export-empty = Nada para exportar ainda
chat-export-untitled = Conversa
chat-export-user = Você
chat-export-assistant = Assistente
chat-feedback-label = Avaliação da resposta
chat-feedback-good = Boa resposta
chat-feedback-bad = Resposta ruim
chat-feedback-comment = O que poderia melhorar?
chat-feedback-send = Enviar
chat-staged-files = Arquivos anexados
chat-staged-close = Fechar pré-visualização
chat-camera-waiting = Waiting for the camera to start…
chat-camera-waiting-frames = Permission granted; waiting for video frames
chat-camera-ready = Camera ready. Take the photo or cancel.
chat-camera-started = Camera started — tap Take photo.
chat-camera-no-device = no video device
chat-camera-device = video device
chat-camera-no-frames = The camera preview did not start. Choose a photo from the system picker instead.
chat-camera-timeout = The camera did not answer. Choose a photo from the system picker instead.

# Chat engineer status strip (#2342)
chat-status-bot = Bot
chat-status-session = Sessão
chat-status-model = Modelo
chat-status-state = Estado
chat-status-no-session = —
chat-status-copy-session = Copiar ID da sessão
chat-status-copied = Copiado
chat-status-idle = Ocioso
chat-status-streaming = Transmitindo
chat-status-thinking = Pensando
chat-status-error = Erro
chat-status-stopped = Parado

chat-response-ready = Resposta pronta
chat-response-started = O assistente está respondendo
chat-tool-result-ready = Resultado da ferramenta disponível

# semantic i18n key (#2542)
chat-no-suggestions-available = Nenhuma sugestão disponível

# #4734 — deterministic sample chat fixture suggestions (no external model)
chat-fixture-suggestion-notes = Resuma as notas de exemplo
chat-fixture-suggestion-tool = Execute a ferramenta do espaço de exemplo
chat-fixture-tool-description = Verifique se a ferramenta determinística do espaço de exemplo responde localmente sem um modelo externo.

# semantic i18n key (#2542)
chat-start-conversation = Iniciar uma conversa

# semantic i18n key (#2542)
chat-empty-hint = Digite uma mensagem abaixo ou use entrada de voz

# semantic i18n key (#2542)
chat-no-conversations-yet = Ainda não há conversas

# semantic i18n key (#2542)
chat-context-label = Contexto:

# semantic i18n key (#2542)
chat-select-context = Selecionar contexto...

# semantic i18n key (#2542)
chat-no-contexts-configured = Nenhum contexto configurado

# semantic i18n key (#2542)
projector-title = Visualizador de conteúdo

# semantic i18n key (#2542)
projector-loading-content = Carregando conteúdo...

# semantic i18n key (#2542)
projector-slide-info = Slide 1 de 1

# semantic i18n key (#2542)
projector-code-info = code.rs

# Projector viewer control (#2542)
chat-projector-rotate = Girar
projector-input-destination = o visualizador de conteúdo

# Chat header / app chrome (#2542)
chat-conversation-active = Conversa ativa: { $title }
chat-conversation-clear = Limpar contexto
chat-conversation-cleared = Contexto da conversa limpo
chat-conversation-copy-link = Copiar link
chat-conversation-delete = Excluir
chat-conversation-delete-confirm = Excluir esta conversa?
chat-conversation-delete-failed = Falha ao excluir a conversa
chat-conversation-delete-title = Excluir conversa
chat-conversation-delete-unavailable = Diálogo de confirmação indisponível
chat-conversation-deleted = Conversa excluída
chat-conversation-export-json = Exportar transcrição (.json)
chat-conversation-export-md = Exportar transcrição (.md)
chat-conversation-exported = Conversa exportada
chat-conversation-link-copied = Link da conversa copiado
chat-conversation-link-copy-failed = Falha ao copiar o link
chat-conversation-menu = Menu da conversa
chat-conversation-rename = Renomear
chat-conversation-rename-failed = Falha ao renomear a conversa
chat-conversation-renamed = Conversa renomeada
chat-conversation-title = Título da conversa
chat-conversation-untitled = Conversa sem título

# -----------------------------------------------------------------------------
# #2328 — loading / empty / error state copy
# -----------------------------------------------------------------------------
chat-empty-title = Comece a conversa
chat-empty-desc = Digite uma mensagem abaixo ou escolha uma sugestão quando o bot oferecer.
chat-empty-action = Escrever a primeira mensagem

chat-empty-plan = Planejar um objetivo
chat-plan-goal-title = Planejar um objetivo
chat-plan-goal-context = Planejamento de objetivo
chat-plan-goal-prompt = Ajude-me a dividir um objetivo
chat-plan-goal-question = Qual objetivo devemos dividir?
chat-plan-goal-open = Planejar no Chat
chat-plan-goal-unavailable = O planejamento de objetivos não está disponível no Chat agora. Seu rascunho foi mantido.

# -----------------------------------------------------------------------------
# #2342 — chat engineer UX: slash commands, help, inspect/copy-markdown
# -----------------------------------------------------------------------------
chat-cmd-menu-title = Comandos
chat-cmd-help = Mostrar atalhos de teclado
chat-cmd-new = Iniciar uma nova conversa
chat-cmd-clear = Limpar esta conversa
chat-cmd-stop = Parar geração
chat-stop = Parar
chat-cmd-failed = Falha no comando
chat-help = Atalhos de teclado
chat-inspect = Inspecionar
chat-inspect-title = Detalhes da mensagem
chat-inspect-sender = Remetente
chat-inspect-id = ID da mensagem
chat-inspect-no-id = nenhum
chat-inspect-length = Caracteres
chat-copy-markdown = Copiar como Markdown
chat-copied-markdown = Copiado como Markdown

# Model attribution on each bot answer
chat-model-written-by = Resposta escrita por

# Assistant parity in chat
assistant-parity-block-allow = Permitir
assistant-parity-block-allowed = Permitido
assistant-parity-block-api-command = Comando de API
assistant-parity-block-attachment-read = Anexo lido
assistant-parity-block-chars = caracteres
assistant-parity-block-command = Comando
assistant-parity-block-decision-failed = Não foi possível registrar a decisão
assistant-parity-block-denied = Negado
assistant-parity-block-deny = Negar
assistant-parity-block-detail = Detalhe
assistant-parity-block-drive-list = Listagem do Drive
assistant-parity-block-drive-read = Arquivo do Drive lido
assistant-parity-block-drive-search = Busca no Drive
assistant-parity-block-elapsed = Decorrido
assistant-parity-block-error = Erro
assistant-parity-block-file = Arquivo
assistant-parity-block-kb-search = Busca no conhecimento
assistant-parity-block-notice = Aviso
assistant-parity-block-path = Caminho
assistant-parity-block-permission = Permissão solicitada
assistant-parity-block-query = Consulta
assistant-parity-block-read = Ler
assistant-parity-block-reason = Motivo
assistant-parity-block-result = Resultado
assistant-parity-block-retry = Tentar novamente
assistant-parity-block-seconds = s
assistant-parity-block-size = Tamanho
assistant-parity-block-status-done = Concluído
assistant-parity-block-status-failed = Falhou
assistant-parity-block-status-needs-you = Precisa de você
assistant-parity-block-status-running = Em execução
assistant-parity-block-step = Etapa
assistant-parity-block-thinking = Pensando
assistant-parity-block-tool = Ferramenta
assistant-parity-block-tool-run = Execução de ferramenta
assistant-parity-block-total = Total
assistant-parity-block-truncated = truncado
assistant-parity-block-type = Tipo
assistant-parity-block-yes = Sim
chat-parity-attach-title = Prévia do anexo
chat-parity-attach-unavailable = Conteúdo indisponível - use Download para abrir este arquivo.
chat-parity-attach-download-failed = Não foi possível baixar o anexo.
chat-parity-model-tiers = Auto e níveis
chat-parity-model-accounts = Contas de provedores
chat-parity-model-local = Local e gratuito
chat-drive-parity-attaching = Anexando...
chat-drive-parity-cancel = Cancelar
chat-drive-parity-close = Fechar
chat-drive-parity-copy-failed = Não foi possível copiar o link para a área de transferência.
chat-drive-parity-delete = Excluir
chat-drive-parity-deleted = Excluído
chat-drive-parity-delete-failed = Não foi possível excluir o arquivo.
chat-drive-parity-delete-question = Excluir este arquivo?
chat-drive-parity-delete-title = Excluir arquivo
chat-drive-parity-deleting = Excluindo...
chat-drive-parity-download = Baixar
chat-drive-parity-download-failed = Não foi possível baixar o arquivo.
chat-drive-parity-downloading = Baixando...
chat-drive-parity-link-copied = Link copiado para a área de transferência
chat-drive-parity-link-creating = Criando link...
chat-drive-parity-link-denied = Você não tem permissão para compartilhar este arquivo.
chat-drive-parity-link-failed = Não foi possível criar o link de compartilhamento.
chat-drive-parity-more = Mais ações
chat-drive-parity-new-name = Novo nome
chat-drive-parity-preview = Prévia
chat-drive-parity-preview-failed = Não foi possível visualizar o arquivo.
chat-drive-parity-previewing = Abrindo prévia...
chat-drive-parity-rename = Renomear
chat-drive-parity-renamed = Renomeado
chat-drive-parity-rename-failed = Não foi possível renomear o arquivo.
chat-drive-parity-rename-title = Renomear arquivo
chat-drive-parity-renaming = Renomeando...
chat-drive-parity-share-link = Copiar link de compartilhamento
chat-drive-parity-unavailable = Esta ação não está disponível nesta instalação.
chat-drive-parity-use-in-chat = Usar na conversa
chat-drive-parity-versions = Histórico de versões
chat-drive-parity-versions-denied = Você não tem permissão para ver o histórico deste arquivo.
chat-drive-parity-versions-empty = Nenhuma versão anterior registrada. As versões são salvas quando você sobrescreve um arquivo.
chat-drive-parity-versions-failed = Não foi possível carregar o histórico de versões.
chat-drive-parity-versions-loading = Carregando versões...
chat-drive-parity-versions-restore = Restaurar
chat-drive-parity-versions-restore-denied = Você não tem permissão para restaurar esta versão.
chat-drive-parity-versions-restore-failed = Não foi possível restaurar esta versão.
chat-drive-parity-versions-restored = Versão restaurada
chat-drive-upload = Enviar
chat-drive-upload-done = { $count } arquivo(s) enviado(s) para o Drive.
chat-drive-upload-error-forbidden = Você não pode gravar nesta pasta. Peça acesso de edição ao proprietário.
chat-drive-upload-error-network = Não foi possível falar com o servidor. Verifique a conexão e tente de novo.
chat-drive-upload-error-read = Este computador não conseguiu ler o arquivo.
chat-drive-upload-error-rejected = O servidor recusou o arquivo: { $detail }
chat-drive-upload-error-server = O servidor não conseguiu salvar o arquivo. Tente de novo em instantes.
chat-drive-upload-error-too-large = O servidor recusou o arquivo: ele é maior que o limite de envio do Drive.
chat-drive-upload-error-unauthorized = Sua sessão expirou. Entre de novo para enviar arquivos.
chat-drive-upload-failed = Não foi possível enviar { $count } arquivo(s):
chat-drive-upload-partial = { $done } de { $total } enviado(s). Não enviados:
chat-drive-upload-progress = Enviando { $done } de { $total }: { $name }
chat-drive-upload-rejected = { $name } tem { $size }; o limite do Drive é { $max } MB por arquivo.
chat-parity-agent-does = O agente faz
chat-parity-back = Voltar
chat-parity-checked-now = Verificado agora
chat-parity-close = Fechar
chat-parity-coming-soon = Em breve
chat-parity-cost-contract = Conforme seu contrato
chat-parity-cost-free = Grátis
chat-parity-cost-free-limit = Grátis, com limites de uso
chat-parity-cost-sub = Sua assinatura
chat-parity-cuda-no = Nenhuma GPU adequada detectada
chat-parity-cuda-yes = Placa de vídeo detectada
chat-parity-depends-agent = Depende do agente
chat-parity-driver = Driver
chat-parity-engine = Motor em uso
chat-parity-feature-docs = Documentos
chat-parity-feature-ocr = Texto em imagens
chat-parity-feature-photos = Fotos e gráficos
chat-parity-feature-web = Pesquisa na web
chat-parity-features = Recursos ligados
chat-parity-gains = Seus ganhos
chat-parity-go-agent = Vai para o provedor do agente
chat-parity-go-ext = Vai para um provedor externo
chat-parity-go-net = Fica na rede da sua organização
chat-parity-go-server = Vai para o servidor que você indicou
chat-parity-guide = Não sabe qual escolher?
chat-parity-guide-sub = Responda duas perguntas.
chat-parity-in-use = Em uso
chat-parity-load-failed = Não foi possível carregar estas informações.
chat-parity-loading = Carregando...
chat-parity-machine = Este computador
chat-parity-machine-ok = Este computador tem: %d, %v GB
chat-parity-machine-slow = Este computador não tem placa de vídeo adequada: funcionaria devagar
chat-parity-need-acp = Instale o agente e entre na sua conta
chat-parity-need-free = Nada
chat-parity-need-local = Uma placa de vídeo com 6 GB ou mais e um download de 4 a 6 GB
chat-parity-need-own = O endereço do servidor e uma chave
chat-parity-no-read = Não lê
chat-parity-no-work = Não funciona
chat-parity-none-found = Nenhum encontrado
chat-parity-not-yet = Ainda não
chat-parity-only-net = Só com servidor na sua rede
chat-parity-optional = Opcional, você liga
chat-parity-pick = Escolha uma opção
chat-parity-priv-ext = Suas conversas são enviadas para um host externo (%h).
chat-parity-priv-local = Suas conversas ficam neste computador.
chat-parity-priv-net = Suas conversas são enviadas para o servidor da sua organização (%h).
chat-parity-privacy = Privacidade
chat-parity-q1 = O que você escreve pode sair deste computador?
chat-parity-q1-help = Pense em informações confidenciais ou pessoais.
chat-parity-q1-no = Não, precisa ficar aqui
chat-parity-q1-no-desc = Apenas processamento local é aceitável.
chat-parity-q1-yes = Sim, pode sair
chat-parity-q1-yes-desc = Um serviço externo pode processar.
chat-parity-q2-no = Não, ou não sei
chat-parity-q2-no-desc = Sem servidor ou chave da empresa.
chat-parity-q2-open = Sua organização oferece um servidor ou chave de IA?
chat-parity-q2-open-help = Em caso de dúvida, consulte o TI.
chat-parity-q2-secret = Sua organização permite IA externa?
chat-parity-q2-secret-help = Algumas políticas proíbem serviços externos.
chat-parity-q2-secret-no-desc = IA externa não é permitida.
chat-parity-q2-secret-yes-desc = IA externa é permitida.
chat-parity-q2-yes = Sim
chat-parity-q2-yes-desc = Há servidor ou chave da empresa.
chat-parity-reads = Lê
chat-parity-ready = Pronto
chat-parity-rec-free = Comece pelo modelo gratuito: não precisa configurar nada. Para assuntos sigilosos, prefira neste computador.
chat-parity-rec-local = Use neste computador: nada sai daqui e esta máquina tem placa de vídeo.
chat-parity-rec-local-slow = Esta máquina não tem placa de vídeo adequada para modelo local. Use o servidor da sua organização na rede interna.
chat-parity-rec-local-tight = Um modelo local funciona, mas pode ficar lento com esta placa de vídeo.
chat-parity-rec-own = Use o servidor ou a chave da sua organização: o contrato define custo e limites.
chat-parity-rec-own-net = Use o servidor da sua organização na rede interna para manter os dados privados.
chat-parity-restart = Recomeçar
chat-parity-retry = Tentar novamente
chat-parity-row-cost = Custo
chat-parity-row-docs = Documentos
chat-parity-row-needs = Você precisa de
chat-parity-row-ocr = Texto em imagens
chat-parity-row-offline = Sem internet
chat-parity-row-photos = Fotos e gráficos
chat-parity-row-privacy = Seus textos
chat-parity-row-web = Pesquisa na web
chat-parity-rule = Regra
chat-parity-show-me = Ver como ativar
chat-parity-stay-here = Fica neste computador
chat-parity-step = Pergunta %n de 2
chat-parity-sub-acp = Sua assinatura de agente
chat-parity-sub-free = Pronto para usar
chat-parity-sub-local = Privado e sem internet
chat-parity-sub-own = Da sua organização
chat-parity-suggested = Sugerido
chat-parity-system-memory = Memória do sistema
chat-parity-verdict-bad-gpu = Nenhuma placa de vídeo adequada
chat-parity-verdict-bad-gpu-long = Nenhuma placa NVIDIA com CUDA foi encontrada. Modelos locais rodariam no processador, muito mais devagar: uma resposta pode levar minutos. Para manter seu texto na rede, prefira o servidor da sua organização.
chat-parity-verdict-capacity = Esta placa executa modelos que precisam de até %v de memória de vídeo.
chat-parity-verdict-good = Confortável
chat-parity-verdict-low-vram = Placa com memória insuficiente (%v)
chat-parity-verdict-low-vram-long = A placa tem %v de memória de vídeo; o menor modelo local precisa de %m.
chat-parity-verdict-mid = Apertado, mas utilizável
chat-parity-verdict-none = Não foi possível examinar este computador
chat-parity-video-memory = Memória de vídeo
chat-parity-where = Escolha o motor
chat-parity-where-acp = Agente (ACP)
chat-parity-where-free = Modelo gratuito
chat-parity-where-local = Neste computador
chat-parity-where-own = Servidor ou chave própria
chat-parity-where-sub = Compare as quatro formas de usar o assistente. Clique em uma para ver detalhes e ativar.
chat-parity-works = Funciona
chat-parity-workshop = Oficina do assistente
chat-parity-workshop-lead = Ajuste onde e como seu assistente pensa.
chat-parity-workshop-title = Oficina do assistente
chat-parity-graphics-card = Placa de vídeo

# --- #2921 missing keys added to every locale catalogue ---
chat-confirm-title = Confirmar ação
chat-confirm-unavailable = Confirmação indisponível
chat-copy = Copiar
chat-delete = Excluir
chat-delete-message-confirm = Excluir esta mensagem da conversa?
chat-delete-title = Excluir mensagem
chat-edit = Editar
chat-edit-answer = Editar mensagem
chat-edit-cancel = Cancelar
chat-edit-save = Salvar
chat-edit-saved = Resposta atualizada
chat-edit-undo = Desfazer
chat-edit-unavailable = A edição não está disponível aqui
chat-message-actions = Ações da mensagem
chat-regenerate = Regenerar
chat-regenerate-no-source = Nenhuma mensagem anterior do usuário para regenerar
chat-regenerate-unavailable = Não é possível regenerar esta rodada
chat-voice-capture-silent = Nenhum áudio capturado
chat-voice-duplex-audio = Áudio
chat-voice-duplex-closed = Sessão de voz encerrada
chat-voice-duplex-connect = Conectar voz
chat-voice-duplex-connected = Voz conectada
chat-voice-duplex-disabled = Voz desativada
chat-voice-duplex-error = Erro de voz
chat-voice-duplex-fallback = Voltando ao texto
chat-voice-duplex-live = Voz ao vivo
chat-voice-duplex-lost = Conexão perdida
chat-voice-duplex-timeout = A sessão de voz expirou
chat-voice-duplex-unavailable = Voz indisponível
chat-voice-mic-failed = Microfone indisponível
chat-web-title = Pesquisa na web
voice-mode-connecting = Conectando...
voice-mode-fallback-idle = Ocioso
voice-mode-fallback-listening = Ouvindo
voice-mode-fallback-speaking = Falando
voice-mode-fallback-thinking = Pensando
voice-mode-live-listening = Ouvindo
voice-mode-live-ready = Pronto
voice-mode-live-speaking = Falando

# gbgov assistant parity: busy-send and actionable engine refusals (#2563)
chat-busy-send-head = A resposta ainda está sendo escrita
chat-busy-send-text = Aguarde a resposta terminar, ou pare a resposta para enviar esta mensagem agora.
chat-busy-send-wait = Continuar esperando
chat-busy-send-stop = Parar e enviar
chat-engine-error-not-linked = Sua conta %label não está conectada. Escolha outro modelo ou conecte a conta em Configurações.
chat-engine-error-switch-off = %label precisa do interruptor Agente ligado nesta conversa.
chat-engine-error-unavailable = Agentes por assinatura não estão disponíveis neste computador. Escolha outro modelo.
chat-engine-error-model-unavailable = O modelo %model não está disponível no %label. Escolha outro modelo.
chat-engine-error-workspace-failed = A máquina virtual do agente não pôde ser iniciada. Verifique o estado e tente de novo.
chat-engine-error-account-model-off = O modelo %model não está ligado para %label. Escolha outro modelo.
chat-engine-error-free-unavailable = O modelo gratuito está indisponível no momento. Tente de novo mais tarde ou escolha outro modelo.
chat-engine-error-limit-reached = Você atingiu o limite de uso do seu plano no %label. %when Escolha outro modelo.
chat-engine-error-unsafe-version = Esta versão do %label (%version) foi bloqueada porque não pediu permissão antes de agir. Escolha outro modelo.
chat-engine-error-choose-model = Escolher outro modelo
chat-engine-error-back-at = Volta %when.

# #3007 — region name for the chat composer
chat-message-composer = Campo de mensagem

# -----------------------------------------------------------------------------
# Connect a provider from the conversation (#3289)
# -----------------------------------------------------------------------------
chat-connect-title = Conectar uma integração
chat-connect-title-name = Conectar { $name }
chat-connect-loading = Carregando os campos do provedor…
chat-connect-unsupported = Este provedor ainda não pode ser conectado pelo chat. Abra o app Integrações para configurá-lo.
chat-connect-no-workspace = Ainda não há um espaço de trabalho com bot ativo, então a credencial não tem para onde ir.
chat-connect-unavailable = O catálogo de integrações não respondeu. Abra o app Integrações para continuar.
chat-connect-invalid = Os valores foram rejeitados. Revise os campos e tente de novo.
chat-connect-expired = Sua sessão expirou. Entre novamente e tente de novo.
chat-connect-forbidden = Este espaço de trabalho não permite conectar este provedor.
chat-connect-exists = Este provedor já está conectado.
chat-connect-vault = O cofre de credenciais está indisponível. Nada foi armazenado; tente de novo em instantes.
chat-connect-missing = Preencha: { $list }
chat-connect-storing = Armazenando a credencial…
chat-connect-display-name = Conexão { $name }
chat-connect-failed = Não foi possível criar a conexão. Tente de novo.
chat-connect-submit = Conectar com segurança
chat-connect-submit-done = Conectado
chat-connect-done = Conectado. A conexão { $id } está pronta.
chat-connect-done-plain = Conectado e pronto.
chat-connect-oauth = Este provedor conecta pela própria tela de consentimento; nenhuma chave é digitada aqui.
chat-connect-authorize = Autorizar { $name }
chat-connect-cancel = Cancelar
chat-connect-cancelled = Configuração da conexão cancelada. Nada foi salvo.
chat-connect-forbidden-role = Sua função ({ $role }) não pode conectar integrações neste espaço de trabalho. Peça a um administrador.
chat-connect-verifying = Verificando a conexão…
chat-connect-verified = Conexão criada. Último status do teste: { $status }.
chat-connect-verify-failed = A verificação falhou ({ $status }). Nada foi mantido; tente novamente.
chat-connect-verify-unavailable = Conexão criada, mas a verificação não pôde ser executada. Continue no chat.
chat-connect-unverified = não verificado
chat-connect-continue = A conexão { $name } está pronta (verificação: { $status }). Continue minha solicitação original: { $request }
chat-connect-continue-plain = A conexão { $name } está pronta (verificação: { $status }). Continue com a próxima etapa.
chat-connected-status = conectado

# #3228 — conversational AutoTask draft consent card (chat-goals.js).
chat-autotask-draft-title = Rascunho de AutoTask
chat-autotask-draft-goal = Vincula-se a
chat-autotask-draft-program = Código do programa
chat-autotask-draft-actions = Ações do rascunho
chat-autotask-draft-approve = Aprovar
chat-autotask-draft-edit = Editar
chat-autotask-draft-discard = Descartar
chat-autotask-draft-save = Atualizar rascunho
chat-autotask-draft-cancel-edit = Cancelar edição
chat-autotask-draft-editor-hint = Edite o programa; salvar cria um novo rascunho.
chat-autotask-draft-edit-hint = Novo rascunho. Aprove novamente para vinculá-lo.
chat-autotask-draft-approved = Programa aprovado e vinculado. O primeiro checkpoint está agendado.
chat-autotask-draft-saved = Programa aprovado e salvo.
chat-autotask-draft-discarded = Rascunho descartado. Nada foi salvo.
chat-autotask-draft-expired = Este rascunho expirou. Peça um novo rascunho antes de aprovar.
chat-autotask-draft-bound = Este resultado-chave já tem um AutoTask em execução.
chat-autotask-draft-refused = O programa foi recusado: não é possível interpretá-lo.
chat-autotask-draft-forbidden = Você não tem permissão para vincular um programa a este resultado-chave.
chat-autotask-draft-repo-required = Este bot não tem repositório, então o programa não pode ser gravado.
chat-autotask-draft-failed = Não foi possível enviar a aprovação. Tente novamente.
chat-autotask-draft-open-runs = Abrir a aba Execuções
chat-drive-parity-share-link-title = Link de compartilhamento
chat-drive-parity-copy-link = Copiar link

# -----------------------------------------------------------------------------
# OAuth return banner (#3289): provider connection outcome
# -----------------------------------------------------------------------------
chat-oauth-connected = Provedor conectado com sucesso.
chat-oauth-not-completed = A conexão com o provedor não foi concluída.
chat-oauth-retry = Tentar novamente

# #3465 — seleção ativa entregue ao chat sem enviar nem perder o rascunho
selection-context-label = { $app } · { $type } · { $title }
selection-context-remove = Remover contexto
selection-context-announce = Contexto adicionado: { $title }. Seu rascunho foi mantido.
selection-context-cleared = Contexto removido.
selection-prefill-line = [Contexto: { $app } · { $type } · { $title } · #{ $id }]
selection-type-text = texto
selection-type-item = item

# #3490 — ask about a message without losing the draft
chat-ask-about = Perguntar sobre isto
chat-ask-about-context = Sobre {author}: “{excerpt}”
chat-ask-about-unavailable = Esta mensagem não está mais disponível.
chat-ask-about-audience = Público: {audience}
chat-ask-about-jump = Voltar para a mensagem
chat-ask-about-remove = Remover citação
chat-ask-about-insert = Inserir pergunta
chat-ask-about-removed = Citação removida.
chat-ask-about-added = Citação adicionada. O seu rascunho foi mantido.
chat-ask-about-reply = Citação de resposta adicionada. O seu rascunho foi mantido.
chat-ask-about-question = O que significa esta mensagem?

chat-ask-about-notes-included = Notas do apresentador incluídas
chat-ask-about-notes-remove = Remover notas do apresentador
chat-ask-about-notes-remove-short = Remover
chat-ask-about-notes-removed = Notas do apresentador removidas.
chat-ask-about-notes-added = Notas do apresentador adicionadas ao rascunho. Nada é enviado.

chat-reply = Responder
chat-you = Você
chat-assistant = Assistente
chat-this-conversation = Esta conversa
chat-message = mensagem
chat-ask-about-notes-label = Notas do apresentador (rascunho privado):
chat-controls-web-hint = Usar web/pesquisa para informações atuais

# #3707 — popup de opções de resposta do chat
chat-controls-options = Opções
chat-controls-summary-web = Web
chat-controls-summary-agent = Agente
chat-controls-summary-live = Ao vivo
chat-controls-summary-fast = Rápido
chat-controls-model-section = Modelo e destino
chat-controls-model-change = Trocar modelo
chat-controls-model-unknown = Modelo não carregado
chat-controls-response-section = Ajustes de resposta
chat-controls-web-label = Pesquisa na web
chat-controls-agent-label = Agente (VM)
chat-controls-agent-hint = Permitir execução no workspace/VM
chat-controls-live-label = Geração ao vivo
chat-controls-live-hint = Gerar em apps (documentos/telas) por dicas da UI
chat-controls-media-label = Tipo de mídia
chat-controls-media-hint = Saída/artefato desejado
chat-controls-usage-section = Uso e velocidade
chat-controls-tools-section = Mais ferramentas
chat-parity-where-browser = Plugin do navegador · IA gratuita
chat-parity-sub-browser = Extensão do navegador pareada
chat-parity-browser-title = Plugin do navegador · IA gratuita
chat-parity-browser-desc = A extensão do navegador conecta seus provedores gratuitos; as credenciais ficam no navegador e os prompts vão apenas para o provedor escolhido.
chat-parity-browser-connected = Extensão do navegador conectada.
chat-parity-browser-unpaired = A extensão do navegador não está conectada para esta conta.
chat-parity-browser-connect = Abrir Configurações → Contas de IA
chat-parity-browser-no-models = Nenhum provedor ou modelo habilitado foi anunciado pela extensão do navegador.
chat-parity-browser-use = Usar no chat
chat-parity-browser-used = O chat agora usa o modelo da extensão {model}.
chat-parity-browser-error = Não foi possível verificar a extensão do navegador: {error}
chat-parity-browser-auto = Automático (extensão escolhe)
chat-parity-need-browser = A extensão General Bots pareada com um provedor habilitado
chat-parity-go-browser = Vai para o provedor habilitado na extensão do navegador

# #4302 — deterministic Tasks deadline chat turns.
tasks-chat-no-date = No deadline
tasks-chat-read-only = Read-only: 0 sends, 0 writes, 0 AutoTask executions.
tasks-chat-status-title = Overdue tasks ({count}) — {scope}
tasks-chat-status-empty = No matching tasks.
tasks-chat-open-task = Open task
tasks-chat-has-more = More tasks exist; narrow the scope to see the rest.
tasks-chat-ambiguous-project = More than one project matches ({names}). Which project should I use? No change was made.
tasks-chat-scope-required = Select a task, project or owner before listing deadlines. I will not default to the whole branch. No change was made.
tasks-chat-scope-mine = my tasks
tasks-chat-scope-project = project tasks
tasks-chat-ambiguous-task = Several tasks match that title ({count}). Select or name the task by ID; nothing was changed.
tasks-chat-select-task = Select a task first (or include its task ID). No follow-up policy or transfer was created.
tasks-chat-preview-title = Follow-up preview — no message sent yet
tasks-chat-preview-owner = Affected owner: {owner}
tasks-chat-unassigned = unassigned
tasks-chat-preview-mode = Mode: {mode} (no transfer)
tasks-chat-preview-timezone = Time zone: {timezone}
tasks-chat-preview-grace = Grace period: {minutes} minutes
tasks-chat-preview-escalation = Escalation path: {path}
tasks-chat-preview-no-escalation = owner, then lead review
tasks-chat-preview-stop = Stop date: {stop}
tasks-chat-preview-no-expiry = until paused or cancelled
tasks-chat-preview-stats = Preview writes: {writes}; sends: {sends}
tasks-chat-preview-actions = Reply "aprovar" to approve this preview, "cancelar" to discard it, or "pausar" to pause later. Approval schedules at most one follow-up for this preview.
tasks-chat-redistribute-title = Redistribution preview — nothing transferred
tasks-chat-redistribute-questions = Unresolved conditions: which task/scope, the backup candidate, and whether a transfer is allowed. Default rule: follow up the current owner first; no automatic transfer without explicit approval.
tasks-chat-redistribute-rule = Proposed rule: trigger {trigger}; grace {grace} business day(s); transfer mode {mode}.
tasks-chat-redistribute-result = Proposed owner: {owner}; eligible backups: {count}; requires approval: {approval}; capacity before → after: {before} → {after}; writes: {writes}; transfers: {transfers}
tasks-chat-none = none
tasks-chat-yes = yes
tasks-chat-no = no
tasks-chat-paused = Follow-up paused. Pending sends are suppressed and the pause is visible in Tasks. No transfer was executed.
tasks-chat-no-preview = No follow-up preview is waiting for approval. No change was made.
tasks-chat-already-approved = This preview is already approved with the same request ID; no duplicate follow-up was scheduled.
tasks-chat-approved = Follow-up policy approved (status: {status}, mode: {mode}). Only this one follow-up rule is bound to request {request}. Confirmed by the service; no transfer was executed.
tasks-chat-cancelled-preview = Preview cancelled. No policy was approved, no message was sent and no transfer was made.
tasks-chat-not-handled = I can list overdue/due-soon tasks read-only, preview a follow-up, or preview redistribution. No change was made.
tasks-chat-failed = The task service did not confirm the operation ({detail}). No success is claimed and nothing was changed.
tasks-chat-working = Checking Tasks…

# #3680 work item / narrow / review strings
chat-conversation-search-label = Pesquisar conversas
chat-conversation-search-placeholder = Pesquisar conversas…
chat-conversation-search-loading = Pesquisando conversas…
chat-conversation-search-empty = Nenhuma conversa corresponde a “{query}”
chat-conversation-search-failed = Falha na pesquisa de conversas
chat-conversation-search-open = Abrir conversa: {title}
