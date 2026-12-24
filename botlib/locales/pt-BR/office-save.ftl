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
office-save-fidelity-html = Fidelidade: cópia HTML — sem pacote Office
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
office-save-warning-html-only = O arquivo Office aberto não foi atualizado; apenas a cópia do General Bots foi alterada.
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
