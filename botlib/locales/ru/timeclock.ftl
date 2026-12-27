timeclock-overtime-request = Запрос на сверхурочную работу
timeclock-reason = Обоснование
timeclock-employee = Работник
timeclock-requested = Направлено запрос о сверхурочной работе.
timeclock-send-failed = Невозможно отправить запрос.
timeclock-network-error = Ошибка сети. Попробуйте еще раз.
timeclock-refresh = Обновить
timeclock-team = Группа
timeclock-reports = Доклады
timeclock-timezone = Время
timeclock-service-unavailable = Недоступное обслуживание
timeclock-title = Электронный часовой механизм
timeclock-tab-records = Отчеты
timeclock-tab-overtime = Сверхурочные
timeclock-tab-justifications = Обоснование
timeclock-tab-schedule = График
timeclock-tab-holidays = Отпуски
timeclock-tab-audit = Ревизия
timeclock-date = Дата
timeclock-hours = Часы работы
timeclock-loading-panel = Загрузка панели...

# semantic i18n key (#2542)
timeclock-employee-placeholder = УРЛР для работников
timeclock-employee-selection-invalid = Выберите сотрудника или введите допустимый идентификатор сотрудника.

# -----------------------------------------------------------------------------
# #2328 — loading / empty / error state copy
# -----------------------------------------------------------------------------
timeclock-state-empty-title = Пока нет записей
timeclock-state-empty-desc = Закрывайся и эта панель показывает твой день, сверхурочные и одобрение.

# #3534 — next punch and reconciled workday timeline
timeclock-next-punch = Следующая отметка
timeclock-punch-in = Отметиться на входе
timeclock-punch-out = Отметиться на выходе
timeclock-break-start = Начать перерыв
timeclock-break-end = Завершить перерыв
timeclock-worked-today = Отработано сегодня
timeclock-break-today = Перерывы сегодня
timeclock-day-state = Статус дня
timeclock-day-open = На смене
timeclock-day-closed = День завершён
timeclock-timeline-title = Хронология дня
timeclock-timeline-empty = Сегодня ещё нет отметок.
timeclock-select-employee = Выберите сотрудника, чтобы увидеть следующую отметку.
timeclock-overtime-close-pending = Запрос о сверхурочной работе всё ещё отправляется. Закрытие только скрыло форму.
timeclock-overtime-sent-for = Запрос о сверхурочной работе для {employee} на {date} отправлен.
timeclock-overtime-refused-for = Запрос о сверхурочной работе для {employee} на {date} отклонён.
timeclock-overtime-unconfirmed-for = Не удалось подтвердить доставку для {employee} на {date}. Проверьте «Сверхурочные».

# #4038 — a repeated submit reuses the pending overtime request
timeclock-overtime-sending = Отправка запроса на сверхурочную работу. При закрытии этого окна отправка останется в ожидании.
timeclock-overtime-unconfirmed = Не удалось подтвердить доставку. Проверьте «Сверхурочные» перед повторной отправкой.

# #4782 — report generation and localized fragment surfaces
timeclock-tabs-label = Разделы табеля
timeclock-report-generate = Сформировать отчёт
timeclock-report-sending = Формирование отчёта…
timeclock-report-generated = Отчёт сформирован за {period}.
timeclock-report-failed = Не удалось сформировать отчёт: {error}
timeclock-records-empty = За этот период записей нет.
timeclock-overtime-empty = Сверхурочные не запрошены.
timeclock-reports-empty = Отчёты ещё не сформированы.
timeclock-approve = Одобрить
timeclock-col-status = Статус
timeclock-col-actions = Действия
timeclock-col-period = Период
timeclock-col-total-hours = Всего часов
timeclock-col-overtime-hours = Сверхурочные часы
timeclock-col-employees = Сотрудники
timeclock-col-generated-at = Сформировано
timeclock-records-count = Записей: {count}
timeclock-status-open = Открыто
timeclock-status-complete = Завершено
timeclock-status-pending = Ожидает
timeclock-status-approved = Одобрено
timeclock-status-rejected = Отклонено
timeclock-clock-in-recorded = Приход отмечен
timeclock-clock-out-recorded = Уход отмечен
timeclock-break-start-recorded = Начало перерыва отмечено
timeclock-break-end-recorded = Конец перерыва отмечен
timeclock-punch-failed = Ошибка отметки: {error}

# #4531 — reconciled task allocations, shifts, breaks and verified identity
timeclock-allocation-title = Назначение задач
timeclock-allocation-sign-in = Войдите, чтобы учитывать часы по задачам.
timeclock-allocation-cross-branch = Этот работник или задача недоступны в текущем рабочем пространстве.
timeclock-allocation-unlinked = Ваша учетная запись не подтверждена для этого работника. Посещаемость остается доступной, но часы по задачам нельзя зачесть.
timeclock-allocation-ambiguous = С вашей учетной записью совпадает несколько записей работников. Посещаемость остается доступной; попросите администратора устранить неоднозначность перед распределением часов по задачам.
timeclock-allocation-delegated = Вы можете отмечать время за этого работника, но часы по задачам остаются на его учетной записи.
timeclock-allocation-open = Открытая смена (предварительно)
timeclock-allocation-break = Перерыв (не засчитывается как работа)
timeclock-allocation-confirmed = Подтверждено
timeclock-allocation-unassigned = Не распределено
timeclock-allocation-pending = Ожидается обновление нижестоящей системы; повторите сверку.
timeclock-allocation-retry = Повторить сверку
timeclock-allocation-switch = Сменить задачу
timeclock-allocation-resume = Продолжить задачу
timeclock-allocation-none = Задача не выбрана; время остается нераспределенным, пока вы не выберете задачу.
timeclock-allocation-error = Не удалось обновить часы задачи. Повторите попытку.
timeclock-allocation-stale = Рабочий день изменился в другом окне. Обновите и повторите попытку.
timeclock-allocation-on-break = Вы на перерыве. После перерыва выберите задачу, чтобы продолжить.
timeclock-allocation-not-clocked-in = Отметьте приход, чтобы начать учитывать часы по задачам.
timeclock-allocation-task-unavailable = Эта задача больше недоступна. Выберите другую; текущую задачу все еще можно остановить.
timeclock-allocation-conflict = Это обновление задачи конфликтует с предыдущим запросом. Обновите и повторите попытку.
timeclock-allocation-choose-task = Выберите задачу…
timeclock-allocation-start = Начать задачу
timeclock-allocation-stop = Остановить задачу
timeclock-allocation-assigned = Назначено сегодня
timeclock-allocation-worked = Отработано сегодня
timeclock-allocation-running = Текущая задача
timeclock-allocation-open-task = Открыть задачу
timeclock-allocation-task = Задача
timeclock-allocation-minutes = Минуты
timeclock-allocation-state = Статус
timeclock-allocation-refresh = Обновить
timeclock-allocation-saving = Сохранение часов по задачам…
timeclock-allocation-unconfirmed = Не удалось подтвердить доставку. Повторите попытку, чтобы повторить то же обновление.
timeclock-allocation-reconciled = Часы по задачам сверены.
