# =============================================================================
# General Bots — pt-BR — Resultado de salvar/exportar no escritório (#3270)
# Todos os marcadores ({path}, {count}, {reason}, {code}, {fidelity}) são preservados.
# =============================================================================

office-save-title-saved = Salvo
office-save-title-degraded = Salvo com um aviso
office-save-title-failed = Falha ao salvar
office-save-title-exported = Exportado
office-save-title-export-degraded = Exportado com um aviso

office-save-target-in-place = Gravado no próprio arquivo: {path}
office-save-target-copy = Gravado como cópia: {path} (o arquivo aberto não foi alterado)
office-save-target-model-only = Salvo apenas no General Bots — este item não tem arquivo no Drive para atualizar.
office-save-target-unknown = O servidor não informou qual arquivo foi gravado.
office-save-export-file = Arquivo: {path}

office-save-fidelity-preserved = Fidelidade: preservada — o pacote original foi mantido
office-save-fidelity-regenerated = Fidelidade: regenerada — reconstruído a partir do modelo do editor
office-save-fidelity-regenerated-theme = Fidelidade: regenerada — reconstruído, tema original mantido
office-save-fidelity-in-place = Fidelidade: no próprio arquivo — o arquivo aberto foi atualizado
office-save-fidelity-model-only = Fidelidade: apenas o modelo do editor
office-save-fidelity-not-written = Fidelidade: não gravado no Drive
office-save-fidelity-unknown = Fidelidade: {fidelity}

office-save-reason = Motivo: {reason}
office-save-reason-structural-change = a estrutura dos slides mudou
office-save-reason-text-patch-failed = não foi possível aplicar as alterações ao pacote original
office-save-reason-source-unreadable = não foi possível ler o pacote original
office-save-reason-no-source-package = nenhum pacote original foi retido
office-save-reason-write-failed = não foi possível gravar o arquivo no Drive
office-save-reason-export-failed = não foi possível produzir a exportação
office-save-reason-bucket-not-writable = o bucket de origem não permite gravação
office-save-reason-no-snapshot = nenhuma pasta de trabalho de origem foi retida
office-save-reason-non-ooxml-source = o arquivo de origem não é um pacote OOXML

office-save-cells-preserved = Células mantidas idênticas: {count}
office-save-cells-reemitted = Células reemitidas: {count}

office-save-warning-degraded = Alguma formatação da origem pode ser perdida.
office-save-warning-not-written = O conteúdo do editor foi salvo, mas o arquivo no Drive não foi atualizado.
office-save-warning-rich-text-flattened = O texto rico foi convertido em texto simples.
office-save-warning-formula-structure-lost = A estrutura compartilhada/matriz da fórmula foi perdida.
office-save-warning-worksheet-not-patched = Uma parte da planilha não foi atualizada; as células dela podem não corresponder ao editor.
# #3301 — a refused write-back: the untouched file, the reason and the
# change that could not be preserved.
office-save-target-untouched = O arquivo aberto não foi alterado: {path}
office-save-reason-doc-save-fidelity-refused = não foi possível regravar o arquivo sem perder a formatação
office-save-reason-package-not-refreshed = não foi possível atualizar o pacote do Word armazenado
office-save-reason-not-representable = O Docs só grava de volta arquivos .docx e .html
office-save-reason-regenerate-failed = não foi possível reconstruir o documento a partir do texto
office-save-patch-not-preserved = Alterações que não puderam ser preservadas:
office-save-patch-paragraph-count-drift = O arquivo tem {source} parágrafo(s) e o editor tem {model}: casá-los por posição corromperia o arquivo.
office-save-patch-unpatchable-paragraph = O parágrafo {paragraph} não tem texto que possa ser regravado sem destruir a formatação dele.
office-save-patch-package-unreadable = Não foi possível ler o pacote armazenado ({detail}).
office-save-patch-table-style-change = A tabela {table} mudou o estilo ou a formatação, que não pode ser gravada de volta com segurança.
office-save-patch-table-structure-change = A tabela {table} mudou linhas, colunas, mesclagens ou células (incluindo linhas vazias), que não podem ser gravadas de volta com segurança.
office-save-patch-docx-source-read-failed = Não foi possível ler o pacote do Word armazenado ({detail}).
office-save-patch-docx-source-missing = O pacote do Word armazenado está ausente ({detail}).
office-save-patch-docx-preservation-conflict = A alteração desconectaria conteúdo protegido, então o pacote do Word armazenado não foi alterado ({detail}).
office-save-rebuild-copy-action = Salvar uma cópia reconstruída
office-save-rebuild-copy-detail = O arquivo do Drive aberto será reconstruído a partir do texto do editor; a formatação de tabela não suportada não será preservada.
office-save-warning-unknown = Aviso: {code}
office-save-more-warnings = e mais {count} aviso(s)

office-save-dismiss = Fechar aviso de salvamento
office-save-no-report = O servidor não informou o resultado do salvamento.

office-save-classification-export = Classificação: {label}
office-save-classification-downgrade = Classificação: {label} — a marca d'água não foi aplicada a esta exportação.
office-save-reason-source-conflict = o arquivo aberto mudou no Drive desde que foi aberto
# #4690/#4691/#4693 — Sheets typed refusal reasons, next steps and localized failure.
office-save-reason-write-denied = o arquivo aberto é somente leitura ou não pode ser sobrescrito por esta conta
office-save-reason-derived-reference = a planilha não pôde ser reescrita com segurança porque uma fórmula alterada alcança uma referência derivada ou não rastreável (nome definido, tabela estruturada, intervalo de derramamento/matriz, ciclo, pasta externa ou planilha ausente)
office-save-reason-untraceable-reference = um nome definido ou referência de tabela estruturada não pode ser rastreado offline
office-save-reason-link-revoke-failed = os links compartilhados do arquivo não puderam ser revogados antes da atualização
office-save-reason-storage-unavailable = o armazenamento da planilha está temporariamente indisponível
office-save-reason-access-denied = esta conta não tem permissão para esta ação
office-save-reason-not-found = a planilha não foi encontrada
office-save-reason-preview-incomplete = a planilha ainda é uma prévia da primeira janela e não foi carregada por completo
office-save-reason-resource-limit = a solicitação excede um limite de memória, tamanho ou intervalo da planilha
office-save-reason-server-busy = o servidor está ocupado com outra exportação do Office
office-save-reason-destination-exists = o destino da cópia já existe
office-save-reason-destination-mismatch = o destino da cópia não é o caminho irmão canônico
office-save-reason-destination-unsafe = o destino da cópia não é um caminho irmão seguro
office-save-reason-copy-unavailable = Salvar uma cópia não está disponível para este estado da planilha
office-save-reason-copy-invalid = a cópia gerada não era uma pasta de trabalho OOXML válida
office-save-reason-worksheet-protected = a planilha ou o intervalo está protegido contra esta alteração
office-save-reason-calculation-not-checked = a atualidade do cálculo não foi verificada para a planilha persistida
office-save-failure-keeps-edits = O arquivo do Drive não foi atualizado; suas edições permanecem no modelo de trabalho.
office-save-next-step = Próxima etapa: {step}
office-save-next-step-write-denied = Use Salvar uma cópia para gravar a planilha irmã ou peça permissão de edição ao proprietário.
office-save-next-step-derived-reference = Remova ou simplifique a fórmula ou referência afetada e tente novamente; suas edições permanecem no modelo de trabalho.
office-save-next-step-link-revoke-failed = Tente salvar novamente; se continuar falhando, peça a um administrador para verificar os links de compartilhamento do arquivo.
office-save-next-step-source-conflict = Recarregue o arquivo mais recente do Drive ou use Salvar uma cópia antes de salvar novamente; suas edições permanecem no modelo de trabalho.
office-save-next-step-write-failed = Aguarde a nova tentativa automática ou salve novamente quando a conexão for restaurada; suas edições permanecem no modelo de trabalho.
office-save-next-step-storage-unavailable = Tente novamente após a conexão ser restaurada; suas edições permanecem no modelo de trabalho.
office-save-next-step-access-denied = Peça permissão de edição ao proprietário da planilha ou entre com a conta correta e tente novamente.
office-save-next-step-not-found = Recarregue a lista de planilhas ou salve a planilha novamente antes de tentar de novo.
office-save-next-step-preview-incomplete = Aguarde o carregamento completo da planilha e salve novamente.
office-save-next-step-resource-limit = Reduza o tamanho da planilha, a contagem de células ou o intervalo solicitado e tente novamente.
office-save-next-step-server-busy = Aguarde alguns segundos e tente novamente; suas edições permanecem no modelo de trabalho.
office-save-next-step-destination-exists = Escolha outro destino ou remova o arquivo existente e tente novamente.
office-save-next-step-destination-mismatch = Use o destino irmão canônico .gbsheet.xlsx oferecido pelo status de salvamento.
office-save-next-step-destination-unsafe = Use o destino irmão canônico .gbsheet.xlsx oferecido pelo status de salvamento.
office-save-next-step-copy-unavailable = Salve a planilha novamente e use a ação de cópia oferecida após uma recusa de somente leitura.
office-save-next-step-copy-invalid = Tente copiar novamente; se continuar falhando, simplifique a planilha ou contate o suporte.
office-save-next-step-worksheet-protected = Desbloqueie a planilha ou o intervalo protegido na conta do proprietário e tente novamente.
office-save-next-step-generic = Revise o erro, recarregue a versão mais recente se necessário e tente novamente; suas edições permanecem no modelo de trabalho.
# #4721 Q05 — localized release-gate refusal reasons and explicit next steps.
office-save-reason-release-rollback = o novo gravador Rust do Office foi interrompido pelo interruptor de rollback da versão
office-save-reason-release-config-invalid = a configuração de versão do Office é inválida e novas gravações Rust falham de forma fechada
office-save-reason-release-feature-disabled = o interruptor de recurso do Rust Office para esta operação não está ativado
office-save-reason-release-tenant-not-opted-in = este espaço de trabalho não está inscrito no novo gravador Rust do Office
office-save-reason-release-shadow-read-only = o modo sombra compara a saída apenas para leitura e não pode salvar alterações
office-save-reason-release-capability-unavailable = esta nova gravação Rust do Office não está disponível para o formato ou operação selecionados
office-save-reason-mpp-native-write-disabled = a gravação nativa do Microsoft Project (.mpp) está desativada
office-save-next-step-release-rollback = Sua edição foi mantida. Use a rota de salvamento existente ou peça a um administrador para reativar o novo gravador; ele não é repetido automaticamente.
office-save-next-step-release-config-invalid = Sua edição foi mantida. Peça a um administrador para corrigir a configuração de versão; o novo gravador não foi usado.
office-save-next-step-release-feature-disabled = Sua edição foi mantida. Use a rota de salvamento existente ou peça a um administrador para ativar o recurso para espaços de trabalho de teste.
office-save-next-step-release-tenant-not-opted-in = Sua edição foi mantida. Use a rota de salvamento existente ou peça a um administrador para inscrever este espaço de teste.
office-save-next-step-release-shadow-read-only = Sua edição foi mantida. Use a rota de salvamento existente; o modo sombra nunca grava.
office-save-next-step-release-capability-unavailable = Sua edição foi mantida. Use a rota de salvamento existente; o novo gravador recusado não é repetido automaticamente.
office-save-next-step-mpp-native-write-disabled = Exporte Microsoft Project XML em vez disso; sua edição foi mantida e nenhum arquivo .mpp foi gravado.
office-save-reason-block-patch-invalid = a edição compacta por blocos não corresponde à revisão salva do documento
office-save-next-step-block-patch-invalid = Recarregue a revisão mais recente e tente novamente; suas alterações locais permanecem no editor.
office-save-reason-timing-change = a temporização das animações e transições foi alterada
