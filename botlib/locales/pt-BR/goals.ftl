# #3253 — Goals template library.
# Keys used by botui/ui/suite/goals (gallery, apply and CRUD) and by the
# New Objective template picker. One key per line; no placeholders.
goals-templates = Modelos
goals-templates-hint = Esqueletos de objetivos reutilizáveis neste espaço de trabalho.
goals-template-crud-title = Biblioteca de modelos
goals-template-new = Novo modelo
goals-template-edit = Editar modelo
goals-template-delete = Excluir modelo
goals-template-delete-confirm = Excluir este modelo? Os objetivos já criados a partir dele permanecem.
goals-template-apply = Aplicar
goals-template-apply-period = Aplicar ao período
goals-template-copy-confirm = Este modelo já foi aplicado a este período. Criar uma cópia independente?
goals-template-name = Nome
goals-template-description = Descrição
goals-template-category = Categoria
goals-template-period-kind = Período
goals-template-tags = Etiquetas
goals-template-tags-help = Separadas por vírgula
goals-template-objective-title = Título do objetivo
goals-template-objective-description = Descrição do objetivo
goals-template-key-results = Resultados-chave
goals-template-key-result-help = título | métrica | meta | peso | pontuação
goals-template-system = Sistema
goals-template-select = Começar a partir de um modelo
goals-template-none = Objetivo em branco
goals-template-usage = Contagem de uso
goals-template-empty = Ainda não há modelos.
goals-template-save = Salvar modelo
goals-template-cancel = Cancelar
goals-template-saved = Modelo salvo.
goals-template-deleted = Modelo excluído.
goals-template-applied = Modelo aplicado.
goals-template-invalid = O modelo não é válido.
goals-template-permission = Somente o criador ou um administrador pode alterar este modelo.
goals-template-duplicate = Já aplicado a este período.
goals-template-load-failed = Não foi possível carregar os modelos.
goals-template-kind-month = Mensal
goals-template-kind-quarter = Trimestral
goals-template-kind-half = Semestral
goals-template-kind-annual = Anual

# #3254 — Goals keyboard shortcuts and accessibility.
# Keys used by botui/ui/suite/goals (shortcut overlay, search, export, live
# region announcements and the icon-button accessible names). One key per line.

goals-shortcuts-title = Atalhos de teclado
goals-shortcuts-hint = Os atalhos funcionam enquanto a janela Metas está ativa e o cursor não está em um campo.
goals-shortcuts-actions = Ações
goals-shortcuts-navigation = Navegação
goals-shortcuts-dialogs = Diálogos
goals-shortcut-new-objective = Novo objetivo
goals-shortcut-new-key-result = Novo resultado-chave
goals-shortcut-edit-objective = Editar o objetivo selecionado
goals-shortcut-check-in = Fazer check-in no primeiro resultado-chave
goals-shortcut-save = Salvar o diálogo aberto
goals-shortcut-filter = Focar o filtro de período
goals-shortcut-next-view = Próxima visão
goals-shortcut-previous-view = Visão anterior
goals-shortcut-list-nav = Mover entre objetivos
goals-shortcut-activate = Abrir o objetivo em foco
goals-shortcut-close = Fechar o diálogo ou painel
goals-search-label = Pesquisar objetivos
goals-search-placeholder = Pesquisar objetivos…
goals-search-empty = Nenhum objetivo corresponde a essa busca.
goals-search-results = Lista de objetivos atualizada.
goals-export = Exportar objetivos em CSV
goals-export-started = Exportação iniciada.
goals-select-objective = Selecione um objetivo primeiro.
goals-no-key-results = Este objetivo ainda não tem resultados-chave.
goals-no-description = Sem descrição
goals-open-objective = Abrir objetivo
goals-edit-objective = Editar objetivo
goals-delete-objective = Excluir objetivo
goals-check-in-label = Fazer check-in
goals-new-objective = Novo objetivo
goals-view-dashboard = Painel
goals-view-tree = Visão em árvore
goals-view-list = Lista
goals-view-runs = Execuções
goals-refresh = Atualizar
goals-runs-title = Execuções de metas
goals-runs-hint = Execuções de checkpoints feitas pelo executor de metas. Pausar congela a contagem de checkpoints; retomar continua do mesmo valor.
goals-loading-runs = Carregando execuções de metas...
goals-no-objectives = Nenhum objetivo ainda
goals-no-objectives-hint = Crie seu primeiro objetivo para começar a acompanhar metas
goals-create-objective = Criar objetivo
goals-status-label = Status
goals-progress-label = Progresso
goals-description-label = Descrição
goals-owner-label = Responsável
goals-timeline-label = Período
goals-key-results-label = Resultados-chave
goals-add-key-result = Adicionar resultado-chave
goals-unassigned = Sem responsável
goals-date-not-set = Não definido
goals-average-progress = Progresso médio
goals-at-risk = Em risco
goals-period-label = Período
goals-loading-alignment = Carregando árvore de alinhamento...
goals-objectives-list-label = Objetivos
goals-objectives-table-label = Tabela de objetivos
goals-views-label = Visões
goals-details-label = Detalhes do objetivo
goals-col-objective = Objetivo
goals-col-owner = Responsável
goals-col-progress = Progresso
goals-col-status = Status
goals-col-key-results = Resultados-chave
goals-col-actions = Ações
goals-runs-pause = Pausar
goals-runs-resume = Retomar
goals-runs-stop = Parar
goals-runs-empty = Nenhuma execução de meta ainda. As execuções são criadas pelo agente e pela API.
goals-runs-load-failed = Não foi possível carregar as execuções de metas.
goals-runs-objective = Objetivo
goals-runs-action-failed = Não foi possível atualizar a execução da meta.
goals-runs-paused = Execução de meta pausada.
goals-runs-resumed = Execução de meta retomada.
goals-runs-stopped = Execução de meta interrompida.
goals-runs-updated = Execução de meta atualizada.
goals-objective-created = Objetivo criado.
goals-objective-create-failed = Não foi possível criar o objetivo.
goals-objective-updated = Objetivo atualizado.
goals-objective-update-failed = Não foi possível atualizar o objetivo.
goals-objective-deleted = Objetivo excluído.
goals-objective-delete-failed = Não foi possível excluir o objetivo.
goals-key-result-added = Resultado-chave adicionado.
goals-key-result-add-failed = Não foi possível adicionar o resultado-chave.

# #3250 — Registro de períodos e virada de ciclo das metas.
goals-period-title = Períodos
goals-period-custom = Período personalizado
goals-period-rolling = Janela móvel
goals-period-key = Chave
goals-period-field-label = Nome
goals-period-start = Data inicial
goals-period-end = Data final
goals-period-timezone = Fuso horário
goals-period-current = Período atual
goals-period-next = Próxima janela
goals-period-create = Criar período
goals-period-edit = Editar período
goals-period-save = Salvar período
goals-period-roll = Virar ciclo
goals-period-roll-preview = Prévia da virada
goals-period-roll-confirm = Confirmar virada
goals-period-roll-to = Período de destino
goals-period-roll-carry = Levar objetivo
goals-period-roll-carried = Levado
goals-period-roll-already-carried = Já levado
goals-period-roll-skipped-not-opted-in = Não selecionado
goals-period-roll-skipped-archived = Arquivado
goals-period-roll-skipped-not-in-period = Fora deste período
goals-period-error-overlap = Este intervalo se sobrepõe a { $period }
goals-period-error-range = A data final deve ser posterior à inicial
goals-period-error-key = A chave é inválida ou já está em uso
goals-period-error-immutable = A chave do período não pode ser alterada
goals-period-error-timezone = Fuso horário desconhecido
goals-period-error-rule = Regra móvel desconhecida

# #3252 — AI suggestions: dry-run LLM drafts and the typed refusals the API
# returns as machine codes. The Goals UI maps `code` to these keys.
goals-ai-title = Sugestões de IA
goals-ai-dry-run = Apenas rascunho. Nada é criado até você aceitar uma sugestão.
goals-ai-source = Sugerido por { $model }
goals-ai-duplicates-filtered = { $count } sugestões correspondiam a objetivos já acompanhados e foram ocultadas.
goals-ai-error-not-configured = As sugestões de IA não estão configuradas neste espaço de trabalho.
goals-ai-error-timeout = O provedor de IA demorou demais para responder. Tente novamente.
goals-ai-error-invalid-output = A resposta da IA não pôde ser usada. Tente novamente.
goals-ai-error-rate-limited = Muitas solicitações de IA. Aguarde um momento e tente novamente.
goals-ai-error-provider = O provedor de IA está indisponível no momento.

# #3227 — Goals autopilot markers (key results and goal runs).
# Keys used by botui/ui/suite/goals (badge, legend, run filter). The state
# names mirror the goal-run API; { $... } placeholders are filled by
# gbT(key, fallback, params).

goals-autopilot-label = Piloto automático
goals-autopilot-legend-title = Estados do piloto automático
goals-autopilot-legend-hint = O estado vem da API de execuções: status, motivo, falhas e última saída.
goals-autopilot-binding-note = Um resultado-chave sem execução permanece manual.
goals-autopilot-state-manual = Manual
goals-autopilot-state-running = Em execução
goals-autopilot-state-paused = Pausado
goals-autopilot-state-failed = Falhou
goals-autopilot-state-done = Concluído
goals-autopilot-manual-hint = Apenas check-ins humanos.
goals-autopilot-running-hint = AutoTask vinculado e executando.
goals-autopilot-paused-hint = Pausado pelo responsável, pelo limite de falhas ou por um interruptor.
goals-autopilot-failed-hint = A última execução falhou ou o programa está desatualizado.
goals-autopilot-done-hint = Meta atingida.
goals-autopilot-a11y = Piloto automático: { $state }
goals-autopilot-open-runs = Abrir na aba Execuções
goals-autopilot-api-status = Status da API: { $status }
goals-autopilot-last-run = Última execução: { $when }
goals-autopilot-failure-count = Falhas: { $count }
goals-autopilot-failure-ratio = Falhas: { $count } de { $max }
goals-autopilot-program-none = Fonte de métrica
goals-autopilot-reason-owner = Pausado pelo responsável
goals-autopilot-reason-failure = Pausado após falhas repetidas
goals-autopilot-reason-archived = Pausado porque o objetivo está arquivado
goals-autopilot-reason-budget = Pausado no limite de checkpoints
goals-autopilot-reason-stopped = Execução interrompida
goals-autopilot-reason-generic = Motivo: { $reason }
goals-autopilot-unknown = Status de execução desconhecido: { $status }
goals-autopilot-objective-summary = Piloto automático: { $states }
goals-autopilot-filter-label = Filtrado pelo resultado-chave: { $title }
goals-autopilot-filter-empty = Nenhuma execução alimenta este resultado-chave ainda.
goals-autopilot-filter-clear = Limpar filtro
goals-autopilot-filter-applied = Execuções filtradas por este resultado-chave.
goals-autopilot-last-output = Última saída: { $text }

# #3251 — goals organization hierarchy (company/department/team/individual).
# Keys used by botui/ui/suite/goals: the level field of the objective forms,
# the header level filter and the four by-level sections.
goals-level-label = Nível
goals-level-all = Todos os níveis
goals-level-company = Empresa
goals-level-department = Departamento
goals-level-team = Equipe
goals-level-individual = Individual
goals-level-unknown = Nível desconhecido
goals-level-help-company = Alinhado com toda a organização. Não pode ter departamento nem equipe.
goals-level-help-department = Pertence a um departamento. Não deve ter equipe.
goals-level-help-team = Pertence a um departamento e a uma equipe.
goals-level-help-individual = Objetivo pessoal. As unidades são contexto opcional.
goals-level-empty-company = Ainda não há objetivos de empresa.
goals-level-empty-department = Ainda não há objetivos de departamento.
goals-level-empty-team = Ainda não há objetivos de equipe.
goals-level-empty-individual = Ainda não há objetivos individuais.
goals-level-empty-hint = Limpe o filtro de nível ou crie um objetivo neste nível.
goals-level-filter-applied = Objetivos filtrados por { $level }.
goals-level-filter-cleared = Mostrando objetivos de todos os níveis.
goals-level-field-department = Departamento
goals-level-field-team = Equipe
goals-level-unit-hint = Cole o id do diretório da organização. Um objetivo de empresa não tem unidade.
goals-level-units-label = Unidades
goals-level-error-unit-required = Este nível exige a sua unidade: um departamento e, para equipes, também a equipe.
goals-level-error-unit-not-allowed = Este nível não pode ter departamento nem equipe.
goals-level-error-unknown = Esse nível de hierarquia não é um dos quatro níveis.
goals-level-error-cross-level = O objetivo pai aceita outro nível.
goals-level-error-cross-department = O objetivo pai pertence a outro departamento.
goals-level-error-cross-team = O objetivo pai pertence a outra equipe.
goals-level-error-cross-owner = O objetivo pai pertence a outro responsável.
goals-level-error-generic = A mudança de hierarquia foi recusada.
goals-hierarchy-region = Hierarquia
goals-hierarchy-loading = Carregando hierarquia…
goals-hierarchy-loaded = Hierarquia carregada: { $count } objetivos.
goals-hierarchy-unavailable = Hierarquia indisponível.
goals-hierarchy-unavailable-hint = Não foi possível carregar a hierarquia. Verifique o serviço e tente novamente.
goals-hierarchy-retry = Tentar novamente
goals-hierarchy-no-objectives = Esta hierarquia ainda não tem objetivos.
goals-hierarchy-node-label = { $title }, { $status }, { $level }, pontuação { $score }%
goals-alignment-list = Lista de alinhamento
goals-alignment-list-hint = Todos os objetivos da floresta, na ordem da árvore.
goals-objectives-load-failed = Não foi possível carregar os objetivos.
goals-period-all = Todos os períodos
goals-objective-title-required = Um objetivo precisa de um título.
goals-objective-form-edit = Editar objetivo
goals-objective-title-field = Título
goals-objective-description-field = Descrição
goals-objective-save = Salvar objetivo
goals-objective-cancel = Cancelar

# #3213 — chat delivery of a Goals alert. Placeholders: title, status, link.
goals-alert-chat = ⚠ Alerta de meta: { $title } está { $status }. Abrir em Metas: { $link }

# #3213 — in-app Goals alerts (badge, list, open, close).
goals-alerts-title = Alertas
goals-alerts-count = Alertas ({ $count })
goals-alerts-empty = Nenhum alerta aberto.
goals-alerts-open = Abrir meta
goals-alerts-close = Fechar alertas
# #3228 — Runs-tab AutoTask authoring wizard.
goals-autotask-title = Criar AutoTask
goals-autotask-hint = Escolha um resultado-chave e descreva a tarefa em linguagem natural. Revise o programa BASIC gerado antes de aprovar; nada será salvo até lá.
goals-autotask-objective = Objetivo
goals-autotask-key-result = Resultado-chave
goals-autotask-description = Descreva o que a tarefa deve fazer
goals-autotask-program = Programa BASIC
goals-autotask-program-hint = O código BASIC gerado aparecerá no cartão de consentimento para revisão.
goals-autotask-draft = Gerar rascunho
goals-autotask-no-objectives = Crie um objetivo e um resultado-chave antes de criar um AutoTask.
goals-autotask-pick-objective = Escolha um objetivo
goals-autotask-pick-key-result = Escolha um resultado-chave
goals-autotask-error = Não foi possível criar o rascunho. Verifique sua permissão e tente novamente.
goals-autotask-working = Criando um rascunho para revisão…

# #3328 — Business Plan view inside Goals.
goals-business-plan = Business Plan
goals-business-plan-hint = The current company plan, versioned by language.
goals-language = Language
goals-business-plan-empty = No business plan yet.
goals-business-plan-title = Title
goals-business-plan-text = Plan text
goals-business-plan-history = Versions
goals-business-plan-load-failed = Could not load the business plan.
goals-business-plan-title-required = A title is required.
goals-business-plan-saved = Business plan saved.
goals-business-plan-save-failed = Could not save the business plan.

# #3362 — audit fixes
goals-stats-error = Não foi possível carregar as métricas das metas.
