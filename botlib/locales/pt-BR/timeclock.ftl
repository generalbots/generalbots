timeclock-overtime-request = Solicitar Hora Extra
timeclock-reason = Motivo
timeclock-employee = Funcionário
timeclock-requested = Solicitação de hora extra enviada.
timeclock-send-failed = Não foi possível enviar a solicitação.
timeclock-network-error = Erro de rede. Tente novamente.
timeclock-refresh = Atualizar
timeclock-team = Equipe
timeclock-reports = Relatórios
timeclock-timezone = Fuso horário
timeclock-service-unavailable = Serviço indisponível
timeclock-title = Relógio de Ponto Eletrônico
timeclock-tab-records = Registros
timeclock-tab-overtime = Hora extra
timeclock-tab-justifications = Justificativas
timeclock-tab-schedule = Escala
timeclock-tab-holidays = Feriados
timeclock-tab-audit = Auditoria
timeclock-date = Data
timeclock-hours = Horas
timeclock-loading-panel = Carregando painel…

# semantic i18n key (#2542)
timeclock-employee-placeholder = UUID do funcionário
timeclock-employee-selection-invalid = Selecione um funcionário ou informe um ID de funcionário válido.

# -----------------------------------------------------------------------------
# #2328 — loading / empty / error state copy
# -----------------------------------------------------------------------------
timeclock-state-empty-title = Ainda não há registros
timeclock-state-empty-desc = Registre o ponto e este painel mostra seu dia, horas extras e aprovações.

# #3534 — next punch and reconciled workday timeline
timeclock-next-punch = Próxima marcação
timeclock-punch-in = Registrar entrada
timeclock-punch-out = Registrar saída
timeclock-break-start = Iniciar pausa
timeclock-break-end = Encerrar pausa
timeclock-worked-today = Horas trabalhadas hoje
timeclock-break-today = Pausas hoje
timeclock-day-state = Status do dia
timeclock-day-open = Em serviço
timeclock-day-closed = Dia concluído
timeclock-timeline-title = Linha do tempo do dia
timeclock-timeline-empty = Ainda não há marcações hoje.
timeclock-select-employee = Selecione um funcionário para ver a próxima marcação.
timeclock-overtime-close-pending = Uma solicitação de hora extra ainda está sendo enviada. Fechar apenas ocultou o formulário.
timeclock-overtime-sent-for = Solicitação de hora extra enviada para {employee} em {date}.
timeclock-overtime-refused-for = A solicitação de hora extra de {employee} para {date} foi recusada.
timeclock-overtime-unconfirmed-for = Não foi possível confirmar a entrega de {employee} para {date}. Verifique Hora extra.

# #4038 — a repeated submit reuses the pending overtime request
timeclock-overtime-sending = Enviando a solicitação de horas extras. Fechar esta caixa de diálogo mantém o envio pendente.
timeclock-overtime-unconfirmed = Não foi possível confirmar a entrega. Verifique Horas extras antes de enviar novamente.

# #4782 — report generation and localized fragment surfaces
timeclock-tabs-label = Seções do relógio de ponto
timeclock-report-generate = Gerar relatório
timeclock-report-sending = Gerando relatório…
timeclock-report-generated = Relatório gerado para {period}.
timeclock-report-failed = Não foi possível gerar o relatório: {error}
timeclock-records-empty = Nenhum registro neste período.
timeclock-overtime-empty = Nenhuma hora extra solicitada.
timeclock-reports-empty = Nenhum relatório gerado ainda.
timeclock-approve = Aprovar
timeclock-col-status = Status
timeclock-col-actions = Ações
timeclock-col-period = Período
timeclock-col-total-hours = Horas totais
timeclock-col-overtime-hours = Horas extras
timeclock-col-employees = Funcionários
timeclock-col-generated-at = Gerado em
timeclock-records-count = {count} registro(s)
timeclock-status-open = Aberto
timeclock-status-complete = Concluído
timeclock-status-pending = Pendente
timeclock-status-approved = Aprovado
timeclock-status-rejected = Rejeitado
timeclock-clock-in-recorded = Entrada registrada
timeclock-clock-out-recorded = Saída registrada
timeclock-break-start-recorded = Início de pausa registrado
timeclock-break-end-recorded = Fim de pausa registrado
timeclock-punch-failed = Falha na marcação: {error}

# #4531 — reconciled task allocations, shifts, breaks and verified identity
timeclock-allocation-title = Alocações de tarefas
timeclock-allocation-sign-in = Entre para registrar horas de tarefas.
timeclock-allocation-cross-branch = Este funcionário ou tarefa não está disponível no espaço de trabalho atual.
timeclock-allocation-unlinked = Sua conta não está verificada para este funcionário. A presença continua disponível, mas as horas de tarefas não podem ser creditadas.
timeclock-allocation-ambiguous = Mais de um registro de funcionário corresponde à sua conta. A presença continua disponível; peça a um administrador para resolver o vínculo antes de alocar horas de tarefas.
timeclock-allocation-delegated = Você pode registrar marcações para este funcionário, mas as horas de tarefas ficam na conta do funcionário.
timeclock-allocation-open = Turno aberto (provisório)
timeclock-allocation-break = Pausa (não conta como trabalho)
timeclock-allocation-confirmed = Confirmado
timeclock-allocation-unassigned = Não alocado
timeclock-allocation-pending = Atualização a jusante pendente; tente a reconciliação novamente.
timeclock-allocation-retry = Tentar reconciliação novamente
timeclock-allocation-switch = Trocar tarefa
timeclock-allocation-resume = Retomar tarefa
timeclock-allocation-none = Nenhuma tarefa selecionada; o tempo fica não alocado até você escolher uma tarefa.
timeclock-allocation-error = Não foi possível atualizar as horas da tarefa. Tente novamente.
timeclock-allocation-stale = Este dia de trabalho mudou em outra janela. Atualize e tente novamente.
timeclock-allocation-on-break = Você está em uma pausa. Após a pausa, escolha uma tarefa para retomar.
timeclock-allocation-not-clocked-in = Registre a entrada para começar a acompanhar horas de tarefas.
timeclock-allocation-task-unavailable = Esta tarefa não está mais disponível. Escolha outra; você ainda pode parar a tarefa atual.
timeclock-allocation-conflict = Esta atualização de tarefa conflita com uma solicitação anterior. Atualize e tente novamente.
timeclock-allocation-choose-task = Escolha uma tarefa…
timeclock-allocation-start = Iniciar tarefa
timeclock-allocation-stop = Parar tarefa
timeclock-allocation-assigned = Atribuído hoje
timeclock-allocation-worked = Trabalhado hoje
timeclock-allocation-running = Tarefa em execução
timeclock-allocation-open-task = Abrir tarefa
timeclock-allocation-task = Tarefa
timeclock-allocation-minutes = Minutos
timeclock-allocation-state = Status
timeclock-allocation-refresh = Atualizar
timeclock-allocation-saving = Salvando horas de tarefas…
timeclock-allocation-unconfirmed = Não foi possível confirmar a entrega. Tente novamente para repetir a mesma atualização.
timeclock-allocation-reconciled = Horas de tarefas reconciliadas.
