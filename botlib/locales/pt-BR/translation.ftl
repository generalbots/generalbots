# =============================================================================
# General Bots — pt-BR — espaço de tradução (#3096)
#
# English is the source of truth: botlib/locales/en/translation.ftl owns the
# keys; this file only translates them, never invents one.
# =============================================================================

# -----------------------------------------------------------------------------
# Estrutura
# -----------------------------------------------------------------------------
translation-title = Tradução
translation-subtitle = Traduza um documento, revise cada segmento e aprove uma versão.
translation-refresh = Atualizar
translation-new-draft = Novo rascunho
translation-review = Revisão
translation-drafts = Rascunhos
translation-drafts-empty = Nenhum rascunho ainda.
translation-segments = Segmentos
translation-segments-empty = Este rascunho não tem segmentos.
translation-segments-count = Segmentos: { $count }
translation-review-empty = Comece um rascunho ou escolha um na lista.
translation-versions = Versões
translation-versions-empty = Nenhuma versão aprovada ainda.
translation-export-empty = Nada para exportar ainda.

# -----------------------------------------------------------------------------
# Painel de composição
# -----------------------------------------------------------------------------
translation-field-title = Título
translation-field-title-placeholder = Rascunho sem título
translation-field-source = Texto de origem
translation-field-source-placeholder = Cole o texto a traduzir
translation-field-source-language = Idioma de origem
translation-field-target-language = Idioma de destino
translation-field-strategy = Estratégia
translation-field-mode = Modo
translation-field-glossaries = Glossários
translation-field-glossary-name = Nome do glossário
translation-field-glossary-terms = Termos
translation-field-glossary-terms-placeholder = Um termo por linha: origem = destino
translation-mode-fast = Rápido
translation-mode-faithful = Fiel
translation-mode-hint = Rápido traduz em uma passagem. Fiel aplica o glossário em cada segmento.
translation-glossary-new = Adicionar terminologia
translation-glossary-none = Nenhum glossário ainda.
translation-glossary-required = O modo fiel precisa de um glossário ou de pelo menos um termo.
translation-glossary-skipped = Linhas ignoradas: { $count }
translation-source-lang-auto = Detectar automaticamente

# -----------------------------------------------------------------------------
# Ações
# -----------------------------------------------------------------------------
translation-action-detect = Detectar idioma
translation-action-start = Criar rascunho
translation-action-translate = Traduzir
translation-action-cancel = Cancelar execução
translation-action-approve = Aprovar versão
translation-action-save = Salvar
translation-action-restore = Restaurar
translation-action-create-glossary = Salvar glossário
translation-action-export-csv = Exportar CSV
translation-action-export-text = Exportar texto

# -----------------------------------------------------------------------------
# Revisão
# -----------------------------------------------------------------------------
translation-col-position = Posição
translation-col-source = Origem
translation-col-target = Destino
translation-col-status = Situação
translation-detected = Detectado: { $language } ({ $confidence }%)
translation-detected-none = Idioma ainda não detectado.
translation-approve-note = Nota de aprovação
translation-approve-note-placeholder = O que mudou, para o histórico
translation-meta-pair = { $source } para { $target }
translation-meta-version = Versão { $version }
translation-meta-cost = Custo: { $cost } { $unit }
translation-unit-usd = USD

# -----------------------------------------------------------------------------
# Orçamento
# -----------------------------------------------------------------------------
translation-budget-unlimited = Orçamento: ilimitado
translation-budget-left = Orçamento restante: { $amount }
translation-budget-reached = Orçamento atingido

# -----------------------------------------------------------------------------
# Situações de segmento e de execução
# -----------------------------------------------------------------------------
translation-status-pending = Pendente
translation-status-translated = Traduzido
translation-status-edited = Editado
translation-status-draft = Rascunho
translation-status-approved = Aprovado
translation-run-queued = Na fila
translation-run-running = Em execução
translation-run-done = Concluído
translation-run-failed = Falhou
translation-run-cancelled = Cancelado

# -----------------------------------------------------------------------------
# Avisos e recusas
# -----------------------------------------------------------------------------
translation-notice-started = Rascunho criado.
translation-notice-translating = Traduzindo. Cada segmento aparece quando fica pronto.
translation-notice-translated = Tradução concluída.
translation-notice-approved = Versão aprovada.
translation-notice-restored = Versão restaurada.
translation-notice-saved = Segmento salvo.
translation-notice-glossary = Glossário salvo.
translation-empty-source = Cole um texto para traduzir primeiro.
translation-empty-glossary = Não foi possível ler nenhum par de termos desse texto.
translation-error-generic = Não foi possível concluir essa solicitação.
translation-error-access-denied = Você não tem acesso a este espaço de tradução.
translation-error-no-provider = Nenhum provedor de tradução está configurado para este bot.
translation-error-budget = O orçamento de tradução desta execução está esgotado.
translation-error-nothing-pending = Todos os segmentos deste rascunho já estão traduzidos.

# -----------------------------------------------------------------------------
# Revisão de glossário (#3544)
# -----------------------------------------------------------------------------
translation-glossary-differences = Diferenças de glossário
translation-glossary-difference = { $source } deve ser { $target }
translation-action-resolve = Aplicar termo
translation-notice-resolved = Termo do glossário aplicado.
translation-error-difference = Essa diferença de glossário não se aplica mais.

# ---------------------------------------------------------------------------
# #3533-#3547 utility app interaction improvements
# ---------------------------------------------------------------------------
translation-next-unreviewed = Próximo não revisado
translation-direction = { $source } → { $target }
translation-estimate-done = Nenhuma operação paga pendente.
translation-estimate-usage = Uso estimado: ~{ $tokens } tokens para { $count } segmento(s)
translation-review-complete = Revisão concluída. Não há mais segmentos não revisados.
translation-review-wrap = Fim da revisão. De volta ao primeiro segmento não revisado.
