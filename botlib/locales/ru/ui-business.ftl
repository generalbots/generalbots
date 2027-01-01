# =============================================================================
# General Bots — en — Billing, products and tickets
#
# Split from ui.ftl (#2087). English is the source of truth: author keys in
# botlib/locales/en/ and never define the same key in two files.
# =============================================================================

# -----------------------------------------------------------------------------
# Analytics (additional UI keys)
# -----------------------------------------------------------------------------
analytics-dashboard-title = Анализы
analytics-last-hour = Последний час
analytics-last-6h = Последние 6 часов
analytics-last-24h = Последние 24 часа
analytics-last-7d = Последние 7 дней
analytics-last-30d = Последние 30 дней

# =============================================================================
# Billing
# =============================================================================
# -----------------------------------------------------------------------------
# Billing Navigation & General
# -----------------------------------------------------------------------------
billing-title = Выставление счетов
billing-invoices = Счета-фактуры
billing-payments = Выплаты
billing-quotes = Котировки
billing-dashboard = Доска

# -----------------------------------------------------------------------------
# Billing Entities
# -----------------------------------------------------------------------------
billing-invoice = Счет
billing-invoice-desc = Счет клиенту
billing-payment = Платежи
billing-payment-desc = Полученные платежи
billing-quote = Квадрат
billing-quote-desc = Ценовая кавычка

# -----------------------------------------------------------------------------
# Billing Status
# -----------------------------------------------------------------------------
billing-due-date = Дата
billing-overdue = Просроченные
billing-paid = Выплачено
billing-pending = Нерассмотренные
billing-draft = Проект
billing-sent = Отправлено
billing-partial = Частичная
billing-cancelled = Отменено

# -----------------------------------------------------------------------------
# Billing Actions
# -----------------------------------------------------------------------------
billing-new-invoice = Новый счет-фактура
billing-new-quote = Новый кот
billing-new-payment = Новый платеж
billing-send-invoice = Отправить счет-фактуру
billing-record-payment = Платежи
billing-mark-paid = Отметить как оплаченное
billing-void = Пустота

# -----------------------------------------------------------------------------
# Billing Fields
# -----------------------------------------------------------------------------
billing-amount = Сумма
billing-tax = Налог
billing-subtotal = Итого
billing-total = Всего
billing-discount = Скидка
billing-line-items = Линейные позиции
billing-add-item = Добавить пункт
billing-remove-item = Удалить элемент
billing-customer = Клиент
billing-issue-date = Дата выпуска
billing-payment-terms = Условия оплаты
billing-notes = Примечания
billing-invoice-number = Номер счета-фактуры
billing-quote-number = Количество

# -----------------------------------------------------------------------------
# Billing Reports
# -----------------------------------------------------------------------------
billing-revenue = Поступления
billing-outstanding = Невыплаченные
billing-this-month = Этот месяц
billing-last-month = Последний месяц
billing-total-paid = Итого, оплачено
billing-total-overdue = Итого, просрочено
billing-subtitle = Счета, платежи и цитаты
billing-revenue-month = Поступления в этом месяце
billing-total-revenue = Общая сумма поступлений
billing-paid-month = Выплачено в этом месяце

# -----------------------------------------------------------------------------
# Billing Empty States
# -----------------------------------------------------------------------------
billing-no-invoices = Не найдены счета-фактуры
billing-no-payments = Платежи не установлены
billing-no-quotes = Не найдены цитаты

# =============================================================================
# Products
# =============================================================================
# -----------------------------------------------------------------------------
# Products Navigation & General
# -----------------------------------------------------------------------------
products-title = Продукты
products-catalog = Каталог
products-services = Услуги
products-price-lists = Списки цен
products-inventory = Инвентаризация

# -----------------------------------------------------------------------------
# Products Entities
# -----------------------------------------------------------------------------
products-product = Продукт
products-product-desc = Физический или цифровой продукт
products-service = Обслуживание
products-service-desc = Предоставление услуг
products-price-list = Список цен
products-price-list-desc = Ценообразование

# -----------------------------------------------------------------------------
# Products Actions
# -----------------------------------------------------------------------------
products-new-product = Новый продукт
products-new-service = Новая служба
products-new-price-list = Новый список цен
products-new-pricelist = Новый список цен
products-edit-product = Правка Продукт
products-duplicate = Дублировать

# -----------------------------------------------------------------------------
# Products Fields
# -----------------------------------------------------------------------------
products-sku = СКЮ
products-category = Категория
products-price = Цена
products-unit = Единица
products-stock = Активы
products-cost = Стоимость
products-margin = Маргин
products-barcode = Баркод

# -----------------------------------------------------------------------------
# Products Status
# -----------------------------------------------------------------------------
products-in-stock = В товарном запасе
products-out-of-stock = Неучтенный
products-low-stock = Низкий запас
products-active = Активные
products-inactive = Неактивные
products-featured = Определённые
products-archived = Архивировано

# -----------------------------------------------------------------------------
# Products Stats & Metrics
# -----------------------------------------------------------------------------
products-subtitle = Управление товарами, услугами и ценообразованием
products-items = Продукты
products-pricelists = Списки цен
products-total-products = Всего продуктов
products-total-services = Всего услуг

# -----------------------------------------------------------------------------
# Products Empty States
# -----------------------------------------------------------------------------
products-no-products = Продукты не найдены
products-no-services = Услуги не найдены
products-no-price-lists = Не найдены списки цен

# =============================================================================
# Tickets (Support Cases)
# =============================================================================
# -----------------------------------------------------------------------------
# Tickets Navigation & General
# -----------------------------------------------------------------------------
tickets-title = Билеты
tickets-cases = Случаи
tickets-open = Открыто
tickets-closed = Закрыто
tickets-all = Все билеты
tickets-my-tickets = Мои билеты

# -----------------------------------------------------------------------------
# Tickets Entities
# -----------------------------------------------------------------------------
tickets-case = Случай
tickets-case-desc = Вспомогательный билет
tickets-resolution = Резолюция
tickets-resolution-desc = Предлагаемый раствор АИ

# -----------------------------------------------------------------------------
# Tickets Priority
# -----------------------------------------------------------------------------
tickets-priority = Приоритет
tickets-priority-low = Низкая
tickets-priority-medium = Средний
tickets-priority-high = Высокая
tickets-priority-urgent = Срочно

# -----------------------------------------------------------------------------
# Tickets Status
# -----------------------------------------------------------------------------
tickets-status = Статус
tickets-status-new = Новые должности
tickets-status-open = Открыто
tickets-status-pending = Нерассмотренные
tickets-status-resolved = Постановлено
tickets-status-closed = Закрыто
tickets-status-on-hold = Приостановить

# -----------------------------------------------------------------------------
# Tickets Actions
# -----------------------------------------------------------------------------
tickets-new-ticket = Новый билет
tickets-assign = Назначение
tickets-reassign = Перезапуск
tickets-escalate = Побег
tickets-resolve = Постановляет
tickets-reopen = Повторное открытие
tickets-close = Закрыть
tickets-merge = Объединить

# -----------------------------------------------------------------------------
# Tickets Fields
# -----------------------------------------------------------------------------
tickets-subject = Тема
tickets-description = Описание
tickets-category = Категория
tickets-assigned = Назначены
tickets-unassigned = Нераспределенные должности
tickets-created = Создан
tickets-updated = Обновление
tickets-response-time = Время реагирования
tickets-resolution-time = Время принятия резолюции
tickets-customer = Клиент
tickets-internal-notes = Внутренние примечания
tickets-attachments = Добавления

# -----------------------------------------------------------------------------
# Tickets AI Features
# -----------------------------------------------------------------------------
tickets-ai-suggestion = Предложение МА
tickets-apply-suggestion = Применить предложение
tickets-ai-summary = Резюме МА
tickets-similar-tickets = Аналогичные билеты
tickets-suggested-articles = Предлагаемые статьи

# -----------------------------------------------------------------------------
# Tickets Empty States
# -----------------------------------------------------------------------------
tickets-no-tickets = Билеты не найдены
tickets-no-open = Без открытых билетов
tickets-no-closed = Без закрытых билетов

# ============================================================================
# Office & business apps (#2091 #2092)
# ============================================================================
# -----------------------------------------------------------------------------
# Products
# -----------------------------------------------------------------------------
common-no = Нет
common-yes = Выполнено
products-billing-cycle = Цикл выставления счетов
products-billing-type = Тип выставления счетов*
products-cat-all = Все категории
products-cat-consulting = Консультирование
products-cat-development = Разработка
products-cat-hardware = Аппаратное обеспечение
products-cat-implementation = Осуществление
products-cat-maintenance = Техническое обслуживание
products-cat-other = Прочие
products-cat-software = Программное обеспечение
products-cat-subscription = Подписка
products-cat-support = Поддержка
products-cat-training = Подготовка кадров
products-col-actions = Меры
products-col-currency = Валюта
products-col-default = Ошибка
products-col-description = Описание
products-col-items = Пункты
products-col-name = Имя
products-col-price = Цена
products-col-status = Статус
products-col-type = Тип
products-col-unit = Единица
products-col-valid-from = Действительно с
products-col-valid-to = Действительно
products-create = Создать продукт
products-create-service = Создать службу
products-currency-all = Все валюты
products-cycle-annually = Ежегодно
products-cycle-monthly = Месячные
products-cycle-quarterly = Ежеквартально
products-description = Описание
products-image = Фото продукта
products-max-hours = Макс. часы (расчетный)
products-min-hours = Минимум часов
products-name = Название продукта*
products-create-admin-required = Только администраторы могут добавлять товары, услуги, прайс-листы и категории.
products-new = Новый продукт
products-pricelist-create = Создать список цен
products-pricelist-currency = Валюта
products-pricelist-description = Описание
products-pricelist-markup = По умолчанию Отметка %
products-pricelist-discount = Скидка %
products-pricelist-saved = Прайс-лист сохранён
products-pricelist-save-failed = Не удалось сохранить прайс-лист
products-pricelist-name = Название списка цен*
products-pricelist-type = Тип списка цен
products-pricelist-type-contract = Контракт
products-pricelist-type-promotional = Пропагандистская деятельность
products-pricelist-type-standard = Стандартные
products-pricelist-valid-from = Действительно с
products-pricelist-valid-until = Действительно до
products-search-placeholder = Поиск продуктов, услуг...
products-select-category = Выбрать категорию...
products-select-type = Выберите тип...
products-service-name = Служебное наименование*
products-status = Статус
products-status-active = Активные
products-status-all = Все
products-status-inactive = Неактивные
products-taxable = Налоговые расходы
products-trial-days = Судебные периоды (дни)
products-type-all = Все типы
products-type-fixed = Стабильная цена
products-type-hourly = Часовая скорость
products-type-recurring = Повторная (подписка)
products-unit-day = В день
products-unit-hour = Час
products-unit-license = Лицензия
products-unit-month = Месяц
products-unit-project = По проектам
products-unit-seat = Сиденье
products-unit-unit = Единица
products-unit-year = Год
products-upload-image = Нажмите на изображение для загрузки
products-update = Обновить продукт
products-updated-success = Продукт обновлён
products-update-failed = Не удалось обновить продукт
products-created-success = Продукт создан
products-create-failed = Не удалось сохранить продукт
products-stock-quantity = Количество на складе
products-low-stock-threshold = Порог низкого запаса
products-tax-rate = Ставка налога (%)

# semantic i18n key (#2542)
billing-placeholder-invoice-amount = 0,00 долл. США
billing-placeholder-amount = 0,00
billing-placeholder-reference = Идентификационный номер операции, проверка No и т.д.
billing-placeholder-payment-notes = Дополнительные платежные записи...
products-placeholder-service-name = Например, технические консультационные услуги
products-placeholder-service-description = Опишите услуги, которые предлагают...
products-placeholder-price = 0,00
products-placeholder-trial-days = 0
products-placeholder-min-hours = 1
products-placeholder-max-hours = 40
products-placeholder-pricelist-name = Например, стандартная ценовая система 2026 года
products-placeholder-pricelist-description = Описание списка цен...
products-placeholder-markup = 0,00
products-placeholder-product-name = Введите название продукта
products-placeholder-sku = PRD-001
products-placeholder-product-description = Описание продукта...
products-placeholder-cost = 0,00
# semantic i18n key (#2542)
billing-notes-placeholder = Дополнительные записи для клиента...
billing-invoice-notes-placeholder = Оплатные инструкции или дополнительные примечания...
billing-remove-line-item = Удалить строку
billing-line-description = Описание
billing-line-quantity = Количество
billing-line-unit-price = Цена за единицу
billing-line-total = Итого по строке
billing-line-total-amount = Итого по строке: {amount}

# -----------------------------------------------------------------------------
# #2328 — loading / empty / error state copy
# -----------------------------------------------------------------------------
products-state-empty-title = Продуктов пока нет.
products-state-empty-desc = Продукты, которые вы добавляете в каталог, появляются здесь, готовые к продаже.
products-state-empty-action = Добавить первый продукт
products-state-empty-services-title = Услуги пока отсутствуют
products-state-empty-services-desc = Услуги, которые вы предлагаете, появляются здесь с их ценой и единицей.
products-state-empty-services-action = Добавить первую службу
products-state-empty-pricelists-title = Пока нет списков цен
products-state-empty-pricelists-desc = Перечень цен группирует товары под одной валютой и окном действительности.
products-state-empty-pricelists-action = Создать список цен
billing-payments-empty-title = Платежи пока не зарегистрированы
billing-payments-empty-desc = Вы регистрируете платежи по счету-фактуре, который появляется здесь с указанием их метода и даты.
billing-quotes-empty-title = Пока никаких цитат
billing-quotes-empty-desc = Отправьте цитату клиенту, и она будет отслеживаться здесь, пока она не будет принята.
billing-inventory-empty-title = Еще нет инвентарных запасов
billing-inventory-empty-desc = Запасы и их количество в наличии перечислены здесь, как только вы их добавите.
billing-gl-empty-title = В бухгалтерской книге еще нет счетов
billing-gl-empty-desc = Для каждого перевода нужен счет, чтобы установить баланс между судебным процессом и показаниями.
billing-procurement-empty-title = Заказы на поставку пока отсутствуют
billing-procurement-empty-desc = Заказы на поставку, которые вы размещаете у поставщиков, отслеживаются здесь, пока они не получены.

billing-invoice-required = Выберите счёт и добавьте хотя бы одну позицию.
billing-invoice-saving = Сохранение счёта...
billing-invoice-save-failed = Не удалось сохранить счёт
billing-invoice-operation-conflict = Этот счёт уже был сохранён с другими значениями. Откройте форму заново, чтобы изменить его.
billing-invoice-saved-sending = Счёт сохранён. Отправка...
billing-invoice-saved-send-failed = Счёт сохранён как {number}, но его не удалось отправить. Нажмите «Создать и отправить», чтобы повторить отправку без создания нового счёта.
billing-quote-required = Выберите аккаунт и добавьте хотя бы одну позицию.
billing-quote-saving = Сохранение предложения...
billing-quote-save-failed = Не удалось сохранить предложение

# #3363 — suite audit: explicit empty/denied/unavailable states and mobile recovery.
analytics-tab-product = Продукт
analytics-tab-operations = Операции
analytics-views-aria = Разделы аналитики

# #3511-#3514 contextual handoff and app review panes
billing-balance-title = Проверка баланса счёта
billing-review-balance = Проверить баланс
billing-balance = Баланс
billing-applied = Зачтено
billing-payment-history = История платежей
billing-payment-filter = Фильтр платежей
billing-payment-history-empty = По этому счёту пока нет платежей.
billing-reversed = Отменён
billing-reversed-amount = Отменено {amount}
billing-failed = Ошибка
billing-allocate-title = Распределить платёж
billing-allocate-amount = Сумма для распределения
billing-allocate-confirm = Подтвердить распределение
billing-allocate-preview-empty = Введите сумму, чтобы увидеть новый баланс.
billing-allocate-invalid = Введите сумму больше нуля.
billing-allocate-over = Это больше открытого баланса {balance}. Уменьшите сумму перед подтверждением.
billing-allocate-preview = Баланс после распределения: {balance} (было {before}).
billing-allocate-checking = Проверка последней версии счёта…
billing-allocate-stale = Счёт изменился. Обновлённый баланс: {balance}. Проверьте обновлённый баланс перед распределением.
billing-reverse-payment = Сторнировать платёж
billing-reverse-confirm = Сторнировать этот платёж и восстановить баланс счёта?
billing-reverse-working = Сторнирование платежа…
billing-reverse-reason = Сторнировано при проверке баланса счёта
billing-reverse-done = Платёж сторнирован. Обновлённый баланс показан выше.
billing-reverse-stale = Платёж или счёт изменились. Обновлённый баланс: {balance}. Проверьте его перед повторной попыткой.
billing-reverse-failed = Сторно не записано. Обновите и повторите.
billing-allocate-done = Распределение записано. Обновлённый баланс показан выше.
billing-allocate-failed = Распределение не записано. Обновите и повторите.
billing-balance-load-failed = Не удалось загрузить баланс. Повторите.
billing-chat-context = Invoice {number}; status {status}; original {total}; applied {applied}; balance {balance}; {currency}. Use only approved invoice status and field definitions; do not include payment details or customer information.
billing-chat-question = Объясни, как рассчитывается этот баланс.

# #4389 — imported bank credits reviewed against invoices
billing-credits-title = Импортированные зачисления
billing-credit-context = Счёт {number} · {customer}
billing-credits-intro = Проведённые входящие поступления из банковской ленты. Ничего не применяется без вашего подтверждения.
billing-credits-empty = По этому счёту пока нет проведённых входящих зачислений.
billing-credits-unavailable = Не удалось загрузить импортированные зачисления. Проверка баланса доступна.
billing-credits-account = Счёт
billing-credits-booking-date = Дата проводки
billing-credits-payer-reference = Ссылка плательщика
billing-credits-remaining = Остаток зачисления
billing-credits-reasons = Причина рекомендации
billing-credits-review = Проверить
billing-credits-selected = Выбрано
billing-credit-reason-label = Причина решения
billing-credit-reason-placeholder = Почему вы подтверждаете или отклоняете это совпадение?
billing-credit-confirm = Подтвердить распределение
billing-credit-dismiss = Отклонить совпадение
billing-credit-cancel = Отмена
billing-credit-preview-title = Предпросмотр распределения
billing-credit-preview-empty = Выберите зачисление для предпросмотра распределения.
billing-credit-preview-loading = Загрузка предпросмотра…
billing-credit-preview-new = Новый платёж на {amount} {currency}: баланс {before} → {after} ({beforeStatus} → {afterStatus}).
billing-credit-preview-link = Связано с существующим платежом {payment}. Новая проводка не создаётся: баланс остаётся {balance} ({status}).
billing-credit-preview-blocked = Это зачисление сейчас нельзя применить. Проверьте сумму, валюту, статус проводки или открытый баланс.
billing-credit-before = До
billing-credit-after-title = После подтверждения
billing-credit-amount = Сумма
billing-credit-after = После
billing-credit-confirming = Подтверждение распределения…
billing-credit-dismissing = Отклонение совпадения…
billing-credit-confirmed = Распределение подтверждено. Обновлённый баланс показан выше.
billing-credit-dismissed = Совпадение отклонено. Баланс счёта не изменился.
billing-credit-stale = Счёт или зачисление изменились. Проверьте обновлённый баланс и примите решение снова.
billing-credit-failed = Решение не записано. Обновите и повторите.
billing-credit-masked-account = Счёт скрыт
billing-credit-receipts-title = Связанные поступления
billing-credit-receipts-empty = С этим счётом пока не связано ни одного импортированного зачисления.
billing-credit-receipt-link = Связано с существующим платежом {payment}
billing-credit-receipt-new = Записан платёж {payment}
billing-credit-receipt-reviewer = Подтвердил {reviewer} в {time}
billing-credit-receipt-dismissed-by = Отклонил {reviewer} в {time}
billing-credit-discrepancy-title = Банковская корректировка требует проверки
billing-credit-discrepancy-detail = Источник изменился ({reason}). Исходное распределение сохранено.
billing-credit-discrepancy-accept = Принять корректировку
billing-credit-discrepancy-reject = Сохранить распределение
billing-credit-discrepancy-resolved = Решение по корректировке записано.
billing-credit-reason-amount-reference = Сумма совпадает, а ссылка указывает на этот счёт.
billing-credit-reason-existing-payment = Существующий платёж уже ссылается на это зачисление.
billing-credit-reason-exact-amount = Это единственное проведённое зачисление на эту сумму.
billing-credit-reason-ambiguous = Такая же сумма, как у другого зачисления; выбирайте внимательно.
billing-credit-reason-payer-reference = Ссылка плательщика также совпадает.
billing-credit-reason-other = Совпадение по сумме и подтверждению проводки.
billing-receipt-trace-title = Трассировка поступлений
billing-receipt-received = Получено
billing-receipt-applied = Применено
billing-receipt-outstanding = Ожидает оплаты
billing-receipt-unresolved = Не урегулировано
billing-receipt-reversed = Сторнировано
billing-receipt-erp-unposted = Не проведено в ERP (нет поддерживаемого сопоставления)
billing-receipt-erp-posted = Проведено в ERP
billing-receipt-erp-projection = Проекция ERP
billing-receipt-trace-empty = Событий трассировки поступлений пока нет
billing-receipt-event-time = Время события
billing-receipt-event = Событие
billing-receipt-source = Источник
billing-receipt-actor = Исполнитель
billing-receipt-amount = Сумма
billing-receipt-before-after = До → после
billing-receipt-reason = Причина
billing-receipt-summary = Сводка поступлений
billing-receipt-trace-failed = Не удалось загрузить трассировку поступлений.
billing-receipt-source-bank = Проверка банковского кредита
billing-receipt-source-manual = Ручной платёж
billing-receipt-audit-badge = Аудит
billing-receipt-summary-empty = Подтверждённых поступлений пока нет
products-compare-title = Сравнить прайс-листы
products-compare-action = Сравнить цены
products-compare-date = Дата цены
products-compare-list-a = Прайс-лист A
products-compare-list-b = Прайс-лист B
products-compare-lists-failed = Не удалось загрузить прайс-листы. Базовая цена доступна — повторите попытку, чтобы загрузить списки.
products-compare-lists-retry = Повторить
products-compare-override = Переопределить базовую цену
products-compare-apply = Применить
products-compare-confirm = Подтвердить
products-compare-preview = База {base} → переопределение {next} ({difference}).
products-compare-preview-empty = Введите цену, чтобы увидеть разницу перед сохранением.
products-compare-difference = Разница: {amount}
products-compare-overlap = Эти прайс-листы пересекаются с {start} по {end}.
products-compare-inactive = Не активен
products-compare-inactive-note = Один прайс-лист не активен на выбранную дату. Измените дату или выберите другой.
products-compare-invalid-period = Выбранный прайс-лист не активен на эту дату. Выберите другую дату или лист.
products-compare-invalid-price = Введите допустимую цену.
products-compare-saving = Сохранение…
products-compare-saved = Новая базовая цена сохранена. Каталог показывает обновлённую цену.
products-compare-save-failed = Цена не сохранена. Ваши правки остались.
products-compare-confirm-preview = Только предпросмотр: {price}. Нажмите ещё раз, чтобы сохранить как базовую цену.
products-compare-base = Базовая цена
products-compare-source-base = Базовая цена
products-compare-source-inactive = Не активен в эту дату
products-compare-source-list = {name} (скидка {discount}%)
products-compare-source-list-flat = {name} (база)
products-compare-source-currency = Недоступно в этой валюте
products-compare-unavailable = Недоступно
products-compare-currency-note = {name} указан в {listCurrency}; этот товар оценён в {productCurrency}. Конвертация не выполняется.
products-compare-unavailable-note = {name} нельзя применить к этому товару. Выберите другой прайс-лист или базовую цену.
products-compare-selection-unavailable = Выбранный прайс-лист больше недоступен для этого товара. Выберите другой прайс-лист или базовую цену.
products-compare-no-end = без окончания
products-compare-no-start = с начала
products-chat-context = Product {name}; base {base}; currency {currency}; unit {unit}. Compare list {listA} and {listB} on {date}. Use only the displayed base price, list rules and effective range; do not include costs or unrelated records.
products-chat-question = Объясни правило действующей цены для этого товара и прайс-листа.

products-service-saved = Услуга сохранена
products-service-save-failed = Не удалось сохранить услугу
products-service-recurring-note = Повторяющиеся услуги сохраняются только в каталоге; списание по подписке не планируется.
products-rate-hourly-suffix = /ч
products-toast-generic = Что-то пошло не так
products-error-request = Не удалось выполнить запрос
products-error-network = Ошибка сети. Проверьте подключение.
products-error-request-status = Не удалось выполнить запрос ({status})
products-error-network-retry = Ошибка сети. Повторите попытку.
products-form-load-failed = Не удалось загрузить форму товара
