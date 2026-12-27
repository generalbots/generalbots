# =============================================================================
# General Bots — en — Attendant (support queue)
#
# Split from ui.ftl (#2087). English is the source of truth: author keys in
# botlib/locales/en/ and never define the same key in two files.
# =============================================================================

# =============================================================================
# ATTENDANT / XRM SCREENS
# =============================================================================
# -----------------------------------------------------------------------------
# XRM Disabled State
# -----------------------------------------------------------------------------
attendant-xrm-disabled = Недопущенные элементы XRM
attendant-xrm-disabled-desc = В рамках программы Centent Console требуется, чтобы для этого бота были созданы функции XRM. Это позволяет человеческим агентам получать и отвечать на разговоры, переданные с бота.
attendant-xrm-enable-instruction = Чтобы создать возможности для XRM, добавьте эту линию к вашей боту
attendant-xrm-config-file = config.csv
attendant-xrm-create-attendant = Тогда сотвори
attendant-xrm-attendant-file = Спутник.csv
attendant-xrm-configure-team = Файл для настройки команды

# -----------------------------------------------------------------------------
# Queue Sidebar
# -----------------------------------------------------------------------------
attendant-title = Участвующий Консоле
attendant-status-online = Онлайн
attendant-status-busy = Занятые
attendant-status-away = Уходим.
attendant-status-offline = Отключить
attendant-status-ready = Онлайн - Готов к беседам
attendant-status-busy-msg = Занятые разговоры
attendant-status-away-msg = Уезжай, скоро вернёшься.
attendant-status-offline-msg = Открытая - данных нет

# -----------------------------------------------------------------------------
# Queue Stats
# -----------------------------------------------------------------------------
attendant-waiting = Ожидание
attendant-active = Активные
attendant-resolved = Постановлено
attendant-mine = Мой

# -----------------------------------------------------------------------------
# Queue Filters
# -----------------------------------------------------------------------------
attendant-filter-all = Все
attendant-filter-waiting = Ожидание
attendant-filter-mine = Мой
attendant-filter-priority = Приоритет

# -----------------------------------------------------------------------------
# Conversation List
# -----------------------------------------------------------------------------
attendant-no-conversations = Никаких разговоров в очереди
attendant-new-conversations-appear = Здесь появятся новые разговоры.
attendant-unread = Нечитаемый
attendant-typing = Напечатать...
attendant-select-conversation = Выберите разговор
attendant-select-conversation-desc = Выберите разговор из очереди, чтобы начать отвечать

# -----------------------------------------------------------------------------
# Channel Tags
# -----------------------------------------------------------------------------
attendant-channel-whatsapp = Что-то вроде
attendant-channel-teams = Группы
attendant-channel-instagram = Инстаграм
attendant-channel-web = Веб
attendant-channel-telegram = Телеграмма
attendant-channel-email = Электронная почта

# -----------------------------------------------------------------------------
# Priority Tags
# -----------------------------------------------------------------------------
attendant-priority-urgent = Срочно
attendant-priority-high = Высокая
attendant-priority-normal = Нормальный

# -----------------------------------------------------------------------------
# Chat Area
# -----------------------------------------------------------------------------
attendant-message-placeholder = Напечатайте сообщение...
attendant-send = Отправить
attendant-attach-file = Приложить файл
attendant-insert-emoji = Вставить эмоджи
attendant-quick-responses = Быстрые ответы
attendant-transfer = Передача
attendant-resolve = Постановляет
attendant-more-actions = Больше действий

# -----------------------------------------------------------------------------
# Quick Responses
# -----------------------------------------------------------------------------
attendant-quick-greeting = Чем могу помочь?
attendant-quick-thanks = Спасибо за терпение.
attendant-quick-checking = Давай я проверю.
attendant-quick-moment = Минутку, пожалуйста.

# -----------------------------------------------------------------------------
# Transfer Modal
# -----------------------------------------------------------------------------
attendant-transfer-title = Обсуждение передачи
attendant-transfer-to = Перевод в
attendant-transfer-reason = Причина (факультативно)
attendant-transfer-reason-placeholder = Зачем ты переводишь этот разговор?
attendant-transfer-cancel = Отмена
attendant-transfer-confirm = Передача

# -----------------------------------------------------------------------------
# AI Insights Sidebar
# -----------------------------------------------------------------------------
attendant-ai-insights = IA Понимание
attendant-ai-summary = Резюме обсуждения
attendant-ai-tips = Подсказки
attendant-ai-sentiment = Сенсибилизация клиентов
attendant-sentiment-positive = Положительные
attendant-sentiment-neutral = Нейтральный
attendant-sentiment-negative = Отрицательно
attendant-smart-replies = Умные ответы
attendant-confidence = Доверие
attendant-source = Источник

# -----------------------------------------------------------------------------
# Customer Details
# -----------------------------------------------------------------------------
attendant-customer-details = Подробности клиентов
attendant-customer-name = Имя
attendant-customer-email = Электронная почта
attendant-customer-phone = Телефон
attendant-customer-location = Место проведения
attendant-customer-tags = Метки

# -----------------------------------------------------------------------------
# Conversation History
# -----------------------------------------------------------------------------
attendant-history = История
attendant-history-resolved = Постановлено
attendant-history-transferred = Переведено
attendant-history-abandoned = Брошенные
attendant-view-history = Вид Полная история

# -----------------------------------------------------------------------------
# Toast Messages
# -----------------------------------------------------------------------------
attendant-toast-transferred = Успешное обсуждение
attendant-toast-resolved = Обсуждение, помеченное как решенное
attendant-toast-assigned = Вы получили задание поговорить
attendant-toast-error = Ошибка
attendant-toast-connection-lost = Связь потеряна.
attendant-toast-connection-restored = Восстановление связи

# semantic i18n key (#2542)
handoff-title = Передача и анализ

# semantic i18n key (#2542)
handoff-tab-queue = Крючок передачи

# semantic i18n key (#2542)
handoff-tab-agents = Агенты

# semantic i18n key (#2542)
handoff-tab-channels = Каналы

# semantic i18n key (#2542)
handoff-tab-csat = ССАТ

# semantic i18n key (#2542)
handoff-tab-transcripts = Переписные листы

# semantic i18n key (#2542)
handoff-tab-sla = Монитор ОАС

# semantic i18n key (#2542)
handoff-transfer-title = Перенести разговор

# semantic i18n key (#2542)
handoff-transfer-reason-skill = Несоответствие навыков

# semantic i18n key (#2542)
handoff-transfer-reason-workload = Балансирование рабочей нагрузки

# semantic i18n key (#2542)
handoff-transfer-reason-escalation = Нарастание числа клиентов

# semantic i18n key (#2542)
handoff-transfer-reason-vip = Обработка VIP

# semantic i18n key (#2542)
handoff-placeholder-search-conversations = Поиск разговоров...
handoff-placeholder-search-transcripts = Поисковые записи по ключевому слову или агенту...
handoff-placeholder-transfer-note = Факультативный контекст для принимающего агента

# semantic i18n key (#2542)
attendant-placeholder-transfer-reason = Например, технический вопрос, специалист по потребностям

# -----------------------------------------------------------------------------
# AI insights placeholder while the model answers
# -----------------------------------------------------------------------------
attendant-insights-analyzing = Анализ...

# #3363 — suite audit: explicit empty/denied/unavailable states and mobile recovery.
attendant-open-queue = Открыть очередь диалогов

# #3438 — Handoff console: queue → claim → resolve → transcript.
handoff-auth-required = Войдите, чтобы открыть Handoff
handoff-queue-error = Не удалось загрузить очередь: {error}
handoff-summary-pending = Ожидающие передачи
handoff-summary-total = Всего в очереди
handoff-summary-avg-wait = Среднее ожидание
handoff-summary-longest = Самое долгое ожидание
handoff-queue-empty-title = Нет открытых handoff
handoff-queue-empty-desc = Когда клиент просит человека в чате (TRANSFER TO HUMAN) или агент эскалирует разговор, он появляется здесь.
handoff-claimed-by = Назначено {agent}
handoff-unassigned = Не назначено
handoff-unknown-customer = Неизвестный клиент
handoff-no-topic = Тема не записана
handoff-wait = Ожидание
handoff-priority = Приоритет
handoff-claim = Взять
handoff-open = Открыть
handoff-resolve = Завершить
handoff-claimed = Разговор взят
handoff-claim-failed = Не удалось взять: {error}
handoff-no-conversation = Разговор не выбран
handoff-select-agent = Выберите агента…
handoff-transferred = Разговор назначен
handoff-transferred-context = {conversation} передана агенту {agent}.
handoff-transfer-failed = Передача не удалась: {error}
handoff-conversation = Разговор
handoff-conversation-error = Не удалось загрузить разговор: {error}
handoff-no-session = У этого handoff нет связанной сессии чата.
handoff-thread-empty = Сообщения для этого разговора ещё не сохранены.
handoff-customer = Клиент
handoff-agent = Агент
handoff-reply-sent = Ответ сохранён в разговоре
handoff-reply-failed = Не удалось ответить: {error}
handoff-rating-none = Без оценки
handoff-resolved-transcript = Завершено — транскрипт {id} сохранён
handoff-resolved = Разговор завершён
handoff-resolve-failed = Не удалось завершить: {error}
handoff-agents-empty = В этом рабочем пространстве ещё нет агентов.
handoff-agents-error = Агенты недоступны: {error}
handoff-join-agent = Стать агентом
handoff-you = вы
handoff-agent-joined = Теперь вы агент
handoff-agent-join-failed = Не удалось создать место агента: {error}
handoff-agent-name = Имя агента:
handoff-agent-email = E-mail агента:
handoff-agent-skills = Навыки (через запятую):
handoff-agent-create-failed = Не удалось создать агента: {error}
handoff-sla-error = SLA недоступен: {error}
handoff-sla-no-data = Завершённых разговоров пока нет
handoff-sla-first-response = Первый ответ < 30с
handoff-sla-resolution = Решение < 4ч
handoff-sla-csat = CSAT > 4,0
handoff-sla-target = Цель {target}%
handoff-sla-first-response-short = Первый ответ
handoff-sla-breached = Нарушено
handoff-sla-no-breaches = Нет активных нарушений SLA
handoff-transcripts-error = Транскрипты недоступны: {error}
handoff-transcripts-empty = Транскриптов пока нет. Завершите разговор, чтобы сохранить его.
handoff-transcript = Транскрипт
handoff-transcript-empty = Для этого транскрипта снимок сообщений не сохранён.
handoff-transcript-notes = Заметки о решении
handoff-transcript-error = Транскрипт недоступен: {error}
handoff-deflection-empty = Нет данных об оттоке
handoff-deflection-error = Данные об оттоке недоступны
handoff-analytics-error = Аналитика недоступна: {error}
handoff-analytics-empty = Завершённых разговоров пока нет — аналитика появится после первого транскрипта.
handoff-analytics-transfers = Передачи (сохранённые)
handoff-analytics-periods = {count} дней с активностью
handoff-analytics-avg-wait = Среднее ожидание до агента
handoff-analytics-avg-handle = Среднее время обработки
handoff-analytics-satisfaction = Удовлетворённость
handoff-channels-error = Каналы недоступны: {error}
handoff-channels-empty = Каналов пока нет. Канал появляется, когда из чата приходит handoff.
handoff-channel-active = Активен
handoff-channel-waiting = Ожидает
handoff-channel-agents = Агенты
handoff-channel-kind = Тип
handoff-channel-source = Источник
handoff-channel-derived = из очереди
handoff-channel-configured = настроен
handoff-csat-error = CSAT недоступен: {error}
handoff-csat-overall = Общая оценка
handoff-csat-count = {count} оценок
handoff-csat-positive = Оценка 4 или 5
handoff-csat-helpfulness = Полезность
handoff-csat-responses = Ответы
handoff-csat-collected = Собраны при завершении
handoff-csat-recent = Последние оценки
handoff-csat-empty = Оценок пока нет
handoff-csat-no-comment = Без комментария
handoff-analytics-day-detail = ожидание {wait} · обработка {handle}
handoff-all-channels = Все каналы
handoff-channel-webchat = Веб-чат
handoff-channel-whatsapp = WhatsApp
handoff-channel-telegram = Telegram
handoff-channel-email = E-mail
handoff-refresh = Обновить
handoff-stat-active = Активные разговоры
handoff-stat-queue = В очереди
handoff-stat-agents = Доступные агенты
handoff-stat-wait = Среднее ожидание (с)
handoff-stat-csat = Оценка CSAT
handoff-agents-invite = + Пригласить агента
handoff-agents-export = Экспорт CSV
handoff-col-agent = Агент
handoff-col-status = Статус
handoff-col-active-chats = Активные чаты
handoff-col-handled-today = Обработано сегодня
handoff-col-avg-handling = Среднее время обработки
handoff-col-csat = CSAT
handoff-col-skills = Навыки
handoff-col-actions = Действия
handoff-deflection-title = Главные причины оттока
handoff-col-reason = Причина
handoff-col-count = Количество
handoff-col-trend = Тренд
handoff-recent-csat = Последние ответы CSAT
handoff-col-date = Дата
handoff-col-customer = Клиент
handoff-col-channel = Канал
handoff-col-rating = Оценка
handoff-col-comment = Комментарий
handoff-col-duration = Длительность
handoff-col-messages = Сообщения
handoff-col-outcome = Итог
handoff-sla-breaches-title = Активные нарушения SLA
handoff-col-conversation = Разговор
handoff-col-stage = Этап
handoff-col-elapsed = Прошло
handoff-col-sla = SLA
handoff-target-agent = Целевой агент
handoff-transfer-reason = Причина передачи
handoff-internal-note = Внутренняя заметка
handoff-reply-placeholder = Напишите ответ клиенту…
handoff-reply-send = Отправить ответ
handoff-resolve-title = Завершить разговор
handoff-outcome = Итог
handoff-outcome-resolved = Решён
handoff-outcome-transferred = Передан
handoff-outcome-abandoned = Прерван
handoff-csat-rating = Оценка клиента
handoff-notes = Заметки о решении
handoff-notes-placeholder = Что было сделано для клиента?

# --- #3427 attendant join, queue and connection states ---
attendant-queue-loading = Загрузка разговоров…
attendant-queue-empty = Нет ожидающих разговоров
attendant-filter-empty = Нет разговоров, соответствующих фильтру.
attendant-filter-queue = Фильтр разговоров
attendant-join-title = Стать оператором
attendant-join-desc = Зарегистрируйте эту учётную запись, чтобы получать разговоры, переданные ботом.
attendant-join = Стать оператором
attendant-joining = Подключение…
attendant-join-failed = Не удалось стать оператором.
attendant-join-first = Сначала станьте оператором, чтобы взять разговор.
attendant-join-rejoin = Предыдущая сессия завершена. Подключитесь снова, чтобы получать разговоры.
attendant-not-joined = Не подключён
attendant-status-not-joined = Подключитесь, чтобы получать разговоры
attendant-status-waiting = Ожидает
attendant-status-queued = В очереди
attendant-status-assigned = Назначен
attendant-status-active = Активен
attendant-status-resolved = Решён
attendant-anonymous = Аноним
attendant-you = Вы
attendant-claim = Взять
attendant-claim-next = Взять следующую
attendant-claim-next-title = Взять следующее обращение из очереди (N)
attendant-claim-next-hint = Следующее в очереди · нажмите N
attendant-claim-next-empty = Нет ожидающих обращений. Очередь пуста.
attendant-claim-next-taken = Другой оператор взял это обращение. Очередь обновлена.
attendant-claim-next-denied = Присоединитесь как оператор, прежде чем брать следующее обращение.
attendant-claim-next-unavailable = Очередь сейчас недоступна. Повторите попытку.
attendant-claim-next-success = {name} взят · позиция {position} в очереди
attendant-claim-next-in-progress = Берём следующее обращение…
attendant-retry = Повторить
attendant-connection-offline = Не в сети
attendant-connection-live = В реальном времени
attendant-connection-polling = Периодическое обновление
attendant-sign-in-required = Войдите, чтобы использовать консоль оператора.
attendant-forbidden = У вас нет разрешения на использование консоли оператора.
attendant-server-error = Служба операторов недоступна. Повторите попытку.
attendant-http-error = Запрос не выполнен ({status})
attendant-history-empty = Нет предыдущих разговоров.
attendant-no-messages = Сообщений пока нет.
attendant-intent-empty = Ожидание сообщений…
attendant-intent-general = Общий запрос
attendant-summary-empty = Разговор не выбран
attendant-ai-intent = Определённое намерение
attendant-transfer-no-agents = Другие операторы не в сети.
attendant-select-attendant = Сначала выберите оператора.
attendant-select-first = Сначала выберите разговор.
attendant-toast-joined = Вы в сети как оператор.
attendant-toast-message-sent = Сообщение отправлено
attendant-toast-message-accepted = Сообщение принято к доставке
attendant-toast-new-conversation = Новый разговор в очереди
attendant-toast-new-message = Новое сообщение от {name}
attendant-toast-transfer-in = Вам передан разговор
attendant-just-now = Только что
attendant-reply-greeting = Здравствуйте! Чем могу помочь?
attendant-reply-help = Буду рад помочь. Сейчас уточню.
attendant-reply-anything = Могу ли я помочь ещё с чем-то?
attendant-polish = Улучшить сообщение с помощью ИИ
attendant-polish-disabled = Улучшение сообщений отключено.
attendant-polish-done = Сообщение улучшено.
attendant-polish-empty = Сначала введите сообщение.
attendant-quick-anything = Могу ли я помочь ещё с чем-то?
attendant-status-abandoned = Покинут

# --- #4727 attendant MVP: fixture, canned responses, tags and wrap-up ---
attendant-fixture-load = Загрузить пример данных
attendant-fixture-ready = Пример данных оператора готов.
attendant-fixture-forbidden = Для загрузки примера данных нужен доступ администратора.
attendant-fixture-failed = Не удалось загрузить пример данных: {error}
attendant-canned-load-failed = Не удалось загрузить заготовленные ответы.
attendant-tags-edit = Изменить теги разговора
attendant-tags-title = Теги разговора
attendant-tags-empty = Теги не назначены
attendant-tags-none-available = Нет доступных тегов
attendant-tags-save = Сохранить теги
attendant-tags-saved = Теги сохранены
attendant-tags-load-failed = Не удалось загрузить теги.
attendant-wrap-up-title = Завершение разговора
attendant-wrap-up-code = Код завершения
attendant-wrap-up-code-none = Без кода завершения
attendant-wrap-up-no-codes = Нет доступных кодов завершения
attendant-wrap-up-notes = Заметки к завершению
attendant-wrap-up-notes-placeholder = Добавьте заметки о решении для записи
attendant-wrap-up-follow-up = Требуется повторное обращение
attendant-wrap-up-follow-up-date = Дата повторного обращения
attendant-wrap-up-confirm = Завершить разговор
attendant-wrap-up-codes-load-failed = Не удалось загрузить коды завершения.
attendant-wrap-up-failed = Не удалось завершить разговор: {error}
attendant-toast-wrap-up-done = Разговор завершён
