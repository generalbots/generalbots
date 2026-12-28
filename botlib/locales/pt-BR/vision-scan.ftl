# #4001 — Vision: reabrir uma digitalização multipágina por ID do trabalho

vision-scan-heading = Digitalizar documento
vision-scan-subtitle = Reabra uma digitalização multipágina por ID do trabalho sem enviá-la novamente.
vision-scan-choose = Digitalizar documento
vision-scan-new = Nova digitalização…
vision-scan-new-hint = Envia o arquivo novamente e inicia um novo trabalho no servidor.
vision-scan-hint = PDF, PNG, JPEG, GIF, WEBP ou TIFF de até 32 MB. Digitalizações multipágina são executadas no servidor; reabra uma por ID do trabalho sem enviar o arquivo novamente.
vision-scan-reopen-label = Reabrir um trabalho por ID
vision-scan-reopen-placeholder = Cole um ID do trabalho
vision-scan-reopen = Reabrir
vision-scan-retry-status = Tentar status novamente
vision-scan-recent-heading = Trabalhos de documentos recentes
vision-scan-status-queued = Na fila
vision-scan-status-running = Digitalizando páginas
vision-scan-status-completed = Digitalização concluída
vision-scan-complete-with-failures = Concluída com páginas com falha
vision-scan-status-failed = Digitalização falhou
vision-scan-status-expired = Não está mais disponível
vision-scan-status-read-failed = Status indisponível
vision-scan-status-unknown = Não registrado
vision-scan-status-waiting = Aguardando o trabalho
vision-scan-status-submitting = Enviando…
vision-scan-status-submit-failed = Envio falhou
vision-scan-status-submit-unknown = Envio não confirmado
vision-scan-status-invalid-id = ID do trabalho inválido
vision-scan-page-status-completed = Camada de texto
vision-scan-page-status-ocr-completed = OCR
vision-scan-page-status-failed = Falhou
vision-scan-output-text = Texto
vision-scan-output-markdown = Markdown
vision-scan-output-json = JSON
vision-scan-pages = {reported} de {total} páginas
vision-scan-pages-heading = Páginas
vision-scan-page = Página {page}
vision-scan-page-blocks = {count} bloco(s)
vision-scan-failed-pages = Páginas com falha: {pages}
vision-scan-total-pages = {count} página(s)
vision-scan-failed-count = {count} com falha
vision-scan-no-outputs = Ainda não foram retornados texto, Markdown ou JSON para este trabalho.
vision-scan-copy = Copiar
vision-scan-copied = Copiado para a área de transferência
vision-scan-copy-failed = Não foi possível copiar a saída
vision-scan-job-id = Trabalho {id}
vision-scan-untitled = Documento
vision-scan-partial = Algumas páginas falharam. As saídas abaixo cobrem apenas as páginas concluídas; este documento não está completo.
vision-scan-expired = O trabalho {id} não está mais disponível.
vision-scan-expired-hint = O servidor mantém na memória um número limitado de trabalhos de documentos e os descarta ao reiniciar ou quando a fila enche. Nada foi reprocessado automaticamente; escolha Nova digitalização para enviar o documento novamente.
vision-scan-read-failed = Não foi possível ler o status do trabalho. Nenhum novo envio foi feito.
vision-scan-waiting-hint = O envio ainda está sendo confirmado. Esta página continua verificando a lista de trabalhos sem enviar o arquivo novamente.
vision-scan-submit-unknown-hint = A rede caiu antes de o servidor confirmar o trabalho. Ele pode ainda estar em execução; Tentar status novamente verifica os trabalhos recentes sem enviar novamente.
vision-scan-recent-failed = Não foi possível carregar os trabalhos de documentos recentes.
vision-scan-empty = Nenhuma digitalização de documento registrada.
vision-scan-file-type = Escolha um PDF ou uma imagem (PNG, JPEG, GIF, WEBP, TIFF).
vision-scan-file-size = Arquivo muito grande (máx. 32 MB).
vision-scan-file-read-failed = Não foi possível ler o arquivo.
vision-scan-reading = Lendo o arquivo…
vision-scan-invalid-id = ID do trabalho inválido

# CI i18n remediation
vision-tab-barcodes = Read codes

# #4788 — Vision MVP: explicit unsupported modes and honest permission/error states
vision-mode-notice-unsupported = O reconhecimento deste modo ainda não está disponível neste servidor. Envie uma imagem para registrar evidências verificáveis e um resultado não suportado explícito.
vision-analysis-sign-in = Entre para analisar imagens.
vision-analysis-forbidden = Você não tem permissão para analisar imagens.
vision-analysis-invalid-image = O servidor não conseguiu ler este arquivo como uma imagem suportada.
vision-analysis-rate-limited = Muitas solicitações. Aguarde um momento e tente novamente.
vision-history-sign-in = Entre para ver seu histórico de análises.
vision-history-forbidden = Você não tem permissão para ver este histórico de análises.
vision-review-sign-in = Entre para reabrir esta análise.
vision-review-forbidden = Você não tem permissão para reabrir esta análise.
vision-review-not-found = Esta análise não está mais disponível.
vision-review-load-failed = Não foi possível reabrir esta análise. Verifique sua conexão e tente novamente.

# Barcode list labels (#4788)
vision-barcode-list-label = Códigos detectados
vision-barcode-empty = Nenhum código de barras encontrado na imagem
