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
