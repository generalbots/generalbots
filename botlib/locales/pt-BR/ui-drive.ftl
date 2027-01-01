# =============================================================================
# General Bots — pt-BR — Drive and files
#
# Split from ui.ftl (#2087). English is the source of truth: author keys in
# botlib/locales/en/ and never define the same key in two files.
# =============================================================================

# -----------------------------------------------------------------------------
# Arquivos / Drive
# -----------------------------------------------------------------------------
drive-title = Arquivos
drive-upload = Enviar
drive-new-folder = Nova Pasta
drive-empty = Nenhum arquivo ainda. Envie algo!
drive-search = Buscar arquivos...
drive-sort-name = Nome
drive-sort-date = Data
drive-sort-size = Tamanho
drive-sort-type = Tipo
drive-view-grid = Visualização em Grade
drive-view-list = Visualização em Lista
drive-selected = { $count ->
    [one] { $count } item selecionado
   *[other] { $count } itens selecionados
}
drive-file-size = { $size ->
    [bytes] { $value } B
    [kb] { $value } KB
    [mb] { $value } MB
    [gb] { $value } GB
   *[other] { $value } bytes
}
drive-drop-files = Solte arquivos aqui para enviar

# Traduções do Drive
drive-my-drive = Meu Drive
drive-shared = Compartilhado comigo
drive-recent = Recentes
drive-starred = Com estrela
drive-trash = Lixeira
drive-loading-storage = Carregando armazenamento...
drive-storage-used = { $used } de { $total } usado
drive-empty-folder = Esta pasta está vazia

# Drive → Use in chat (#2568)
drive-use-in-chat = Usar na conversa
drive-use-in-chat-preparing = Preparando %n…
drive-use-in-chat-attached = Arquivo anexado à conversa: %n
drive-use-in-chat-failed = Não foi possível anexar o arquivo à conversa.
drive-use-in-chat-timeout = Abra a conversa para anexar o arquivo.
# Entrada de compartilhamento (alvo de compartilhamento PWA)
drive-share-intake-title = Salvar arquivos compartilhados no Drive
drive-share-intake-intro = Revise os itens compartilhados abaixo e salve-os no seu Drive. Talvez seja necessário entrar antes de salvar.
drive-share-intake-heading = Itens compartilhados
drive-share-intake-loading = Carregando itens compartilhados…
drive-share-intake-auth-hint = Se falhar ao salvar, entre no General Bots e tente novamente. Os arquivos compartilhados ficam armazenados temporariamente neste navegador até serem salvos ou removidos.
drive-share-intake-save = Salvar no Drive
drive-share-intake-open-drive = Abrir Drive
drive-share-intake-no-shared = Nenhum arquivo compartilhado foi encontrado. Você ainda pode abrir o Drive e enviar manualmente.
drive-share-intake-no-files = Nenhum arquivo foi compartilhado.
drive-share-intake-text-shown = Texto/link compartilhado mostrado acima.
drive-share-intake-unavailable = indisponível
drive-share-intake-read-error = Não foi possível ler os itens compartilhados.
drive-share-intake-read-failed = Não foi possível ler os arquivos compartilhados. Abra o Drive para enviar manualmente.
drive-share-intake-sign-in-required = É necessário entrar para salvar arquivos no Drive.
drive-share-intake-uploading = Enviando
drive-share-intake-saved = Arquivos salvos no Drive.
drive-share-intake-saved-partial = Alguns arquivos não puderam ser salvos. Você pode tentar novamente.

# semantic i18n key (#2542)
drive-my-files = Meus arquivos
drive-root-tab = Raiz

# semantic i18n key (#2542)
drive-loading-files = Carregando arquivos...

# semantic i18n key (#2542)
drive-drop-hint = Solte arquivos ou pastas aqui para enviar

# semantic i18n key (#2542)
drive-search-all-placeholder = Pesquisar em todos os arquivos…
drive-search-all-aria-label = Pesquisar todos os arquivos por nome e conteúdo

# -----------------------------------------------------------------------------
# #2328 — loading / empty / error state copy
# -----------------------------------------------------------------------------
drive-starred-empty-title = Nenhum arquivo favorito
drive-starred-empty-desc = Marque qualquer arquivo, ou use o menu ⋮, para mantê-lo a um clique.
drive-shared-empty-title = Nenhum arquivo compartilhado
drive-shared-empty-desc = Os arquivos compartilhados com você aparecem aqui. Compartilhe um seu para iniciar uma revisão.
drive-list-error-title = Não foi possível carregar esta lista
drive-list-error-desc = O Drive não respondeu a tempo. Verifique sua conexão e tente novamente.
drive-file-too-big = exceeds the 75 MB per-file Drive limit
drive-upload-summary-failed = {done} uploaded, {failed} failed
drive-upload-not-completed = Upload not completed
drive-upload-target-fixed = O envio continua para { $path }. Trocar de pasta não muda o destino.
drive-close = Close

# Shared folder grant (#3033, #3100)
drive-recipient-email = Email do destinatário
drive-permission = Permissão
drive-shared-with = Compartilhado com { $recipient } como { $role }.

# Shared folder grant roles (#3033, #3100)
drive-can-edit = Pode editar
drive-can-view = Pode visualizar

# Attach from Drive in the composer (#3290)
assistant-attach-from-drive = Anexar do Drive
drive-picker-title = Anexar do Drive
drive-picker-search = Pesquisar nesta pasta
drive-picker-loading = Carregando…
drive-picker-empty = Esta pasta está vazia.
drive-picker-no-match = Nenhum arquivo corresponde à pesquisa.
drive-picker-list-error = Não foi possível listar o Drive
drive-picker-attaching = Anexando
drive-picker-attach-error = Não foi possível anexar
drive-picker-folder = pasta
drive-picker-too-big = Arquivo grande demais (limite de 50 MB por arquivo)
drive-picker-no-target = A caixa de mensagem não está disponível.

# #3291 — inline version history and share links in the Drive views
drive-versions-failed = Não foi possível carregar o histórico de versões.
drive-versions-restore-failed = Não foi possível restaurar esta versão.
drive-version-restored = Versão restaurada
drive-link-copied = Link copiado para a área de transferência
drive-copy-failed = Não foi possível copiar o link para a área de transferência.
drive-link-failed = Não foi possível criar o link de compartilhamento.
drive-share-link-title = Link de compartilhamento

# #3730 — next bounded page of immediate children
drive-load-more = Carregar mais

# #3718 — derived Office artifact classification
artifact-classification-downgrade = Rótulo exibido; a marca d'água completa se aplica à pré-visualização e à exportação.
artifact-classification-missing = O documento de origem não tem classificação; a pré-visualização não está disponível.
artifact-classification-expired = Esta pré-visualização hospedada expirou. Reabra o documento de origem para uma nova pré-visualização.
artifact-classification-level-public = Público
artifact-classification-level-internal = Interno
artifact-classification-level-confidential = Confidencial
artifact-classification-level-restricted = Restrito
artifact-classification-unknown = A classificação de origem não é reconhecida; o artefato não foi produzido.
artifact-classification-view-denied = Você não tem permissão para visualizar este documento.
artifact-classification-expiry-missing = Uma exportação temporária precisa de uma política de expiração antes de ser produzida.
artifact-classification-label-missing = O rótulo de classificação de origem está ausente; o artefato não foi produzido.
artifact-classification-label-missing-alt = Peça ao proprietário do documento para definir o rótulo de classificação e tente novamente.
artifact-classification-search-excerpt = Um trecho de pesquisa removeria o rótulo e a marca d'água exigidos.
artifact-classification-search-excerpt-alt = Abra a pré-visualização rotulada em vez de indexar um trecho.
artifact-classification-reshare-policy = A política de origem não permite recompartilhar este derivado.
artifact-classification-reshare-audience = A política de origem não registra um público aprovado para este derivado.
artifact-classification-print-denied = Imprimir é uma permissão separada de visualizar ou exportar.
artifact-classification-download-denied = Uma cópia durável exige permissão explícita de download.
artifact-classification-export-denied = Exportar é uma permissão separada de visualizar, imprimir ou recompartilhar.
artifact-classification-export-policy = A política de classificação de origem não autoriza a exportação.
artifact-classification-export-policy-alt = Peça ao proprietário do documento uma cópia aprovada para exportação.

# #4661 — Drive format registry and metadata/preview cards
drive-format-metadata = Metadados
drive-format-open = Abrir
drive-format-open-new-tab = Abrir em nova aba
drive-format-retry = Tentar metadados novamente
drive-format-unknown-format = Formato não catalogado
drive-format-spoofed = A extensão não corresponde ao conteúdo do arquivo.
drive-format-encrypted-title = Arquivo criptografado
drive-format-encrypted-detail = Este arquivo está criptografado ou protegido por senha. A visualização do conteúdo não está disponível.
drive-format-truncated-title = Arquivo truncado
drive-format-truncated = O arquivo está truncado ou danificado; os metadados são parciais.
drive-format-corrupt-title = O arquivo pode estar corrompido
drive-format-corrupt = O arquivo parece corrompido; os metadados podem estar incompletos.
drive-format-empty-detail = Este arquivo não tem conteúdo para visualizar.
drive-format-no-preview-title = Visualização indisponível para este formato
drive-format-no-preview-detail = Este tipo de arquivo está catalogado, mas o navegador não consegue exibir seu conteúdo. Baixe ou abra com o aplicativo apropriado.
drive-format-uncatalogued-title = Formato não catalogado
drive-format-uncatalogued-detail = Este formato não está no registro de formatos do Drive. Informações genéricas do arquivo são exibidas.
drive-format-partial-detail = Alguns metadados não puderam ser lidos dentro dos limites definidos.
drive-format-metadata-failed = Não foi possível ler os metadados. Informações genéricas são exibidas; tente novamente ou baixe o arquivo.
drive-format-archive-title = Metadados do arquivo compactado
drive-format-archive-no-listing = A listagem não está disponível para este formato de arquivo; os metadados são exibidos.
drive-format-archive-contents = Conteúdo do arquivo
drive-format-entries-label = entradas
drive-format-archive-name = Nome
drive-format-archive-size = Tamanho
drive-format-archive-compressed = Comprimido
drive-format-archive-modified = Modificado
drive-preview-reading = Lendo arquivo...
drive-preview-reading-metadata = Lendo metadados do arquivo...
drive-format-status-ok = OK
drive-format-status-partial = Parcial
drive-format-status-encrypted = Criptografado
drive-format-status-truncated = Truncado
drive-format-status-corrupt = Corrompido
drive-format-status-empty = Vazio
drive-format-status-not-catalogued = Não catalogado
drive-format-status-failed = Erro de metadados
drive-format-category-archive = Arquivo
drive-format-category-document = Documento
drive-format-category-spreadsheet = Planilha
drive-format-category-presentation = Apresentação
drive-format-category-image = Imagem
drive-format-category-audio = Áudio
drive-format-category-video = Vídeo
drive-format-category-code = Código
drive-format-category-data = Dados
drive-format-category-config = Configuração
drive-format-category-font = Fonte
drive-format-category-email = E-mail
drive-format-category-calendar = Calendário
drive-format-category-contact = Contato
drive-format-category-disk-image = Imagem de disco
drive-format-category-installer = Instalador
drive-format-category-executable = Executável
drive-format-category-database = Banco de dados
drive-format-category-3d = Modelo 3D
drive-format-category-cad = CAD
drive-format-category-text = Texto
drive-format-category-unknown = Desconhecido
drive-format-fact-format = Formato
drive-format-fact-category = Categoria
drive-format-fact-mime = Tipo MIME
drive-format-fact-extension = Extensão
drive-format-fact-size = Tamanho
drive-format-fact-sha256 = SHA-256
drive-format-fact-detection = Detecção
drive-format-fact-confidence = Confiança
drive-format-fact-spoofed = Extensão divergente
drive-format-fact-entry-count = Entradas
drive-format-fact-total-uncompressed = Tamanho descompactado
drive-format-fact-total-compressed = Tamanho compactado
drive-format-fact-ratio = Taxa de compressão
drive-format-fact-encrypted = Criptografado
drive-format-fact-original-name = Nome original
drive-format-fact-top-level-names = Entradas de nível superior
drive-format-fact-dimensions = Dimensões
drive-format-fact-color-space = Espaço de cor
drive-format-fact-depth = Profundidade de bits
drive-format-fact-animated = Animado
drive-format-fact-pages = Páginas
drive-format-fact-sheets = Planilhas
drive-format-fact-slides = Slides
drive-format-fact-title = Título
drive-format-fact-author = Autor
drive-format-fact-duration = Duração
drive-format-fact-codec = Codec
drive-format-fact-sample-rate = Taxa de amostragem
drive-format-fact-channels = Canais
drive-format-fact-encoding = Codificação
drive-format-fact-line-count = Linhas
drive-format-fact-valid = Válido
drive-format-fact-format-version = Versão do formato
drive-format-fact-tables = Tabelas
drive-format-fact-family = Família
drive-format-fact-style = Estilo
drive-format-fact-architecture = Arquitetura
drive-format-fact-bits = Bits
drive-format-fact-page-size = Tamanho da página
drive-format-fact-triangles = Triângulos
drive-format-fact-vertices = Vértices
drive-format-fact-subject = Assunto
drive-format-fact-from = De
drive-format-fact-date = Data
drive-format-fact-modified = Modificado
drive-format-preview-of = Pré-visualização de { $name }
drive-format-fact-blocks = Blocos
drive-format-fact-stream-check = Verificação de integridade
drive-format-fact-compression-level = Nível de compressão
drive-format-fact-container = Contêiner
drive-format-fact-volume-id = ID do volume
drive-format-fact-system-id = ID do sistema
drive-format-fact-volume-set-id = ID do conjunto de volumes
drive-format-fact-publisher = Editor
drive-format-fact-preparer = Preparador de dados
drive-format-fact-application = Aplicativo
drive-format-fact-block-count = Contagem de blocos
drive-format-fact-block-size = Tamanho do bloco
drive-format-fact-volume-set-size = Tamanho do conjunto de volumes
drive-format-fact-volume-sequence = Sequência de volume
drive-format-method-magic = Bytes mágicos
drive-format-method-text-extension = Texto + extensão
drive-format-method-sniff = Análise de conteúdo
drive-format-method-text = Conteúdo de texto
drive-format-method-extension = Apenas extensão
drive-format-method-none = Nenhum
drive-format-confidence-high = Alta
drive-format-confidence-medium = Média
drive-format-confidence-low = Baixa
drive-format-value-yes = Sim
drive-format-value-no = Não

# #4740 — Drive MVP fixture, archive preview/compression and localized states
drive-add-starred = Adicionar aos favoritos
drive-archive-compress-prompt = Nome do arquivo:
drive-archive-compressed = Criado { $name }
drive-archive-compressed-col = Comprimido
drive-archive-downloaded = Arquivo baixado
drive-archive-empty = Este arquivo está vazio.
drive-archive-loading = Carregando arquivo...
drive-archive-name-col = Nome
drive-archive-preview-unavailable = A visualização do arquivo não está disponível para este local.
drive-archive-size-col = Tamanho
drive-archive-truncated = Mostrando as primeiras { $count } entradas.
drive-archive-unreadable = Não foi possível ler este arquivo.
drive-ask-ai-action = Perguntar à IA
drive-back-to-files = Voltar aos arquivos
drive-building-archive = Montando arquivo...
drive-building-archive-for = Montando arquivo para { $name }...
drive-cached-offline = Mostrando arquivos em cache (offline)
drive-clipboard-copied = { $count } item(ns) copiado(s)
drive-clipboard-cut = { $count } item(ns) recortado(s)
drive-clipboard-moved = { $count } item(ns) movido(s)
drive-clipboard-paste-failed = { $count } item(ns) falharam e foram mantidos para nova tentativa
drive-comments-action = Comentários
drive-confirm-title = Confirmar
drive-copied-to-clipboard = Copiado para a área de transferência
drive-copy-path = Copiar caminho
drive-copy-path-failed = Falha ao copiar caminho: { $error }
drive-create-link = Criar link
drive-cut = Recortar
drive-cut-to-clipboard = Recortado para a área de transferência
drive-delete-failed = Falha ao excluir: { $error }
drive-downloaded-name = Baixado { $name }
drive-duplicate-failed = Falha ao duplicar: { $error }
drive-duplicated-as = Duplicado como "{ $name }"
drive-empty-folder-desc = Envie arquivos ou crie uma nova pasta para começar.
drive-empty-trash = Esvaziar lixeira
drive-empty-trash-failed = Falha ao esvaziar lixeira: { $error }
drive-export-failed = Falha na exportação de { $errors }
drive-folder-created = Pasta "{ $name }" criada
drive-item-restored = Item restaurado
drive-link-revoked = Link revogado
drive-moved-to-trash = Movido para a lixeira
drive-new-folder-prompt = Digite o nome da pasta:
drive-open = Abrir
drive-open-failed = Falha ao abrir arquivo
drive-open-folder = Abrir pasta
drive-paste-into-folder = Colar na pasta
drive-path-copied = Caminho copiado
drive-preview-action = Visualizar
drive-recent-empty-desc = Arquivos abertos ou enviados aparecem aqui, de todos os locais do Drive.
drive-remove-starred = Remover dos favoritos
drive-rename-failed = Falha ao renomear: { $error }
drive-rename-prompt = Digite o novo nome:
drive-renamed-to = Renomeado para "{ $name }"
drive-restore-failed = Falha ao restaurar: { $error }
drive-revoke = Revogar
drive-revoke-failed = Falha ao revogar: { $error }
drive-root-requires-org = A aba Raiz requer um bucket de organização (.gborg)
drive-search-found = Encontrado(s) { $count } resultado(s)
drive-search-hint = A busca cobre nomes de arquivos e o texto dentro de arquivos de texto, PDF, DOCX e XLSX.
drive-search-no-matches = Nenhuma correspondência para "{ $query }"
drive-select-download-first = Selecione arquivos ou uma pasta para baixar
drive-share-email-to-placeholder = name@example.com, other@example.com
drive-share-expires = Validade do link
drive-share-expiry-1 = Em 1 dia
drive-share-expiry-30 = Em 30 dias
drive-share-expiry-7 = Em 7 dias
drive-share-expiry-never = Nunca (não recomendado)
drive-share-failed-generic = Não foi possível compartilhar a pasta.
drive-share-folder = Compartilhar pasta
drive-share-folder-title = Compartilhar pasta "{ $name }"
drive-share-link-action = Compartilhar link
drive-share-modal-title = Compartilhar "{ $name }"
drive-share-optional-message = Mensagem opcional
drive-share-reach-host = Qualquer pessoa que alcance { $host } pode abrir este link.
drive-share-reach-local = Somente esta máquina pode abrir este link.
drive-share-recipient-placeholder = Email ou nome de usuário
drive-share-send-email-heading = Enviar o link por email
drive-share-send-link = Enviar link
drive-share-with-person = Compartilhar com uma pessoa
drive-shared-actions-heading = Ações
drive-shared-owner-heading = Proprietário
drive-shared-path-heading = Caminho
drive-shared-permissions-heading = Permissões
drive-sharing = Compartilhando…
drive-star-action = Favoritar
drive-star-added = Adicionado aos favoritos
drive-star-failed = Falha ao favoritar: { $error }
drive-star-removed = Removido dos favoritos
drive-storage-available = { $size } disponíveis
drive-storage-of = { $used } de { $total }
drive-trash-confirm-file = Mover "{ $name }" para a lixeira? Pode ser restaurado por 30 dias.
drive-trash-confirm-many = Mover { $count } item(ns) para a lixeira? Podem ser restaurados por 30 dias.
drive-trash-days-left = { $count } dia(s) restante(s)
drive-trash-deleted = Excluído { $date }
drive-trash-emptied = Lixeira esvaziada
drive-trash-folder-tag = (pasta)
drive-trash-moved-summary = Movido(s) { $moved } de { $total } item(ns) para a lixeira
drive-trash-purge-due = remoção vencida
drive-unstar-action = Remover favorito
drive-upload-failed-for = Falha ao enviar { $name }: { $error }
drive-uploaded-name = Enviado { $name }
drive-uploading-pasted = Enviando { $count } arquivo(s) colado(s)...

# #4740 — localized Drive error states
drive-error-generic = Algo deu errado. Tente novamente.
drive-error-network = Não foi possível acessar o servidor. Verifique sua conexão.
drive-error-unauthorized = Você precisa entrar para acessar isso.
drive-error-forbidden = Você não tem permissão para esta ação.
drive-error-not-found = O arquivo ou a pasta não foi encontrado.
drive-error-unavailable = O servidor está temporariamente ocupado. Tente novamente em instantes.
drive-error-server = Algo deu errado no servidor.
