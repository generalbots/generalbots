# Transactional email text (#2094). Subject and body only; MIME and envelope stay untouched.

email-greeting = Привет{ $name },
email-signoff = Привет,
email-team = Группа по общим ботам
email-welcome-subject = Добро пожаловать в "Облако генерала Ботов"{ $plan }План
email-welcome-body = Добро пожаловать в "Облако" генерала Ботса!{ $plan }Вы можете начать создавать боты и управлять своим рабочим пространством в{ $url }
email-invoice-subject = Счет #{ $invoice } — общее облако ботов
email-invoice-body = Был создан новый счет-фактура.{ $invoice }Сумма:{ $amount } { $currency }. Посмотрите на детали на{ $url }
email-payment-success-subject = Подтвержденные платежи — общее облако ботов
email-payment-success-body = Ваша оплата{ $amount } { $currency }План:{ $plan }Спасибо за подписку!
email-subscription-activated-subject = Подписка активирована — общее облако ботов
email-subscription-activated-body = Твой{ $plan }Подписка сейчас активна. Вы можете справиться с ней в{ $url }
email-recurring-charge-subject = Регулярный заряд — счет-фактура #{ $invoice }
email-recurring-charge-body = Ваш постоянный подписный контракт был за счет.{ $invoice }Сумма:{ $amount } { $currency }. Посмотрите на детали на{ $url }
email-payment-failed-subject = Неудачный платеж — требуется принятие мер
email-payment-failed-body = Ваша оплата{ $amount } { $currency }Произошло неудачу.{ $invoice }Просьба обновить ваш метод оплаты по адресу:{ $url }
email-subscription-cancelled-subject = Подписка отменена — General Bots Cloud
email-subscription-cancelled-body = Твой{ $plan }Если вы хотите возобновить его, посетите его.{ $url }
email-grace-warning-subject = Просроченная оплата — предупреждение о приостановлении службы
email-grace-warning-body = Вы задержали оплату.{ $days }Просьба незамедлительно обновить свой метод оплаты по адресу:{ $url }
email-invitation-subject = Приглашение присоединиться{ $org }
email-invitation-body = Вас пригласили присоединиться{ $org }Примите приглашение по адресу:{ $url }1. Срок действия этого приглашения истекает в{ $expires }.
email-quota-limit-reached = Вы дозвонились до своего{ $metric }предел квот.
email-quota-threshold = Ты использовал{ $current }% от вашего{ $metric }квота (порог:{ $threshold }%).
email-metric-messages = сообщения
email-metric-storage = хранение
email-metric-api-calls = Звонит API
email-metric-bots = Боты
email-metric-users = пользователей
email-metric-kb-documents = справочных базовых документов
email-metric-apps = приложения
email-metric-emails-per-day = ежедневная электронная почта
email-metric-builds-per-day = сборки в день
email-metric-uploads-per-hour = Загрузка в час

# Sharing and mention notifications (#2094)
email-share-subject = { $sender }Разделяем".{ $file }"с тобой
email-share-download = Загрузка{ $file }
email-share-link-expires = Эта связь истекает{ $date }Вы можете отменить его в любое время.
email-share-link-no-expiry = Эта ссылка не истечет. Вы можете отменить ее в любое время.
email-mention-subject = { $author }упомянул тебя в комментарии
email-mention-body = { $author }упомянул тебя{ $resource_type }(В тыс. долл. США){ $resource_id })".{ $preview }Откройте приложение, чтобы посмотреть и ответить.

# semantic i18n key (#2542)
mail-new-message = Новое сообщение

# semantic i18n key (#2542)
mail-cc-bcc = Сс/Бк

# semantic i18n key (#2542)
mail-subject-label = Тема:

# semantic i18n key (#2542)
mail-track-opens = Открыть дорожку

# semantic i18n key (#2542)
mail-request-read-receipt = Просьба читать:

# semantic i18n key (#2542)
mail-priority-normal = Обычный приоритет

# semantic i18n key (#2542)
mail-priority-high = Высокая степень приоритетности

# semantic i18n key (#2542)
mail-priority-low = Низкий приоритет

# semantic i18n key (#2542)
mail-dialog-templates-title = Типовые формы электронной почты

# semantic i18n key (#2542)
mail-dialog-new-template = + Новая модель

# semantic i18n key (#2542)
mail-dialog-signatures-title = Электронная почта Подписание документов

# semantic i18n key (#2542)
mail-dialog-new-signature = + Новая подпись

# semantic i18n key (#2542)
mail-dialog-rules-title = Правила электронной почты

# semantic i18n key (#2542)
mail-dialog-new-rule = + Новое правило

# semantic i18n key (#2542)
mail-dialog-automatic-replies-title = Автоматические ответы

# semantic i18n key (#2542)
mail-dialog-send-automatic-replies = Отправить автоматические ответы

# semantic i18n key (#2542)
mail-dialog-start-date = Дата начала

# semantic i18n key (#2542)
mail-dialog-end-date = Дата окончания

# semantic i18n key (#2542)
mail-autoreply-error-date-invalid = Укажите корректные дату начала и дату окончания.

# semantic i18n key (#2542)
mail-autoreply-error-end-before-start = Выберите дату окончания позже даты начала.

# semantic i18n key (#2542)
mail-autoreply-error-body = Напишите ответ, который получат люди.

# semantic i18n key (#2542)
mail-autoreply-saving = Сохранение…

# semantic i18n key (#2542)
mail-autoreply-saved = Настройки автоответа сохранены.

# semantic i18n key (#2542)
mail-autoreply-save-failed = Не удалось сохранить автоответ. Повторите попытку.

# semantic i18n key (#2542)
mail-dialog-reply-only-org = Отправьте только людям в моей организации.

# semantic i18n key (#2542)
mail-dialog-add-account-title = Добавить счет электронной почты

# semantic i18n key (#2542)
mail-dialog-account-name = Имя счета

# semantic i18n key (#2542)
mail-dialog-imap-server = IMAP Сервер

# semantic i18n key (#2542)
mail-dialog-imap-port = Порт IMAP

# semantic i18n key (#2542)
mail-dialog-smtp-server = SMTP Сервер

# semantic i18n key (#2542)
mail-dialog-smtp-port = Порт СМТП

# semantic i18n key (#2542)
mail-dialog-use-ssl-tls = Использовать SSL/TLS

# semantic i18n key (#2542)
mail-dialog-add-account-action = Добавить счет

# semantic i18n key (#2542)
mail-dialog-schedule-send-title = Расписание

# semantic i18n key (#2542)
mail-dialog-schedule-action = График

# semantic i18n key (#2542)
mail-manage-labels-title = Управление знаками опасности

# semantic i18n key (#2542)
mail-label-name = Название знака

# semantic i18n key (#2542)
mail-label-color = Цвет

# semantic i18n key (#2542)
mail-new-signature-title = Подпись новой электронной почты

# semantic i18n key (#2542)
mail-signature-name = Подпись

# semantic i18n key (#2542)
mail-html-content = Содержание HTML

# semantic i18n key (#2542)
mail-new-rule-title = Правило о новой электронной почте

# semantic i18n key (#2542)
mail-rule-name = Имя и фамилия правила

# semantic i18n key (#2542)
mail-condition-sender-contains = Состояние (включено отправителем)

# semantic i18n key (#2542)
mail-action-star = Звезда

# semantic i18n key (#2542)
mail-new-template-title = Новая модель электронной почты

# semantic i18n key (#2542)
mail-template-name = Имя шаблона

# semantic i18n key (#2542)
mail-body-html = Тело HTML

# semantic i18n key (#2542)
mail-placeholder-label-name = Например, работа
mail-placeholder-signature-name = Например, профессиональная подпись
mail-placeholder-signature-content = Наилучшее приветствие, <br>b>Ваше имя>/b>

# semantic i18n key (#2542)
mail-placeholder-rule-name = Например, архивные бюллетени
mail-placeholder-rule-condition = Например, информационный бюллетень
mail-placeholder-template-name = Например, добро пожаловать по электронной почте
mail-placeholder-template-subject = Стандартный предмет
mail-placeholder-template-body = Привет{{name}}Добро пожаловать на нашу платформу!
mail-placeholder-autoreply-subject = Ответ
mail-placeholder-autoreply-message = Ваше сообщение...

# semantic i18n key (#2542)
mail-placeholder-search-emails = Поиск писем...
mail-placeholder-recipients = Получатели
mail-placeholder-carbon-copy = Копия углерода
mail-placeholder-blind-carbon-copy = Слепой углеродный экземпляр
mail-placeholder-subject = Тема
mail-placeholder-compose-message = Напиши свое сообщение...
mail-placeholder-account-name = Работа, личные дела и т.д.

# semantic i18n key (#2542)
mail-placeholder-imap-server = Imap.ample.com
mail-placeholder-smtp-server = Smtp.aximle.com
mail-placeholder-username-or-email = Имя пользователя или электронная почта
mail-placeholder-password = • ● ● ● ● ● ● ●

# -----------------------------------------------------------------------------
# #2328 — loading / empty / error state copy
# -----------------------------------------------------------------------------
mail-state-empty-title = Эта папка пуста
mail-state-empty-desc = Приходят новые сообщения, сами напишите, если вам нужно начать разговор.
mail-state-empty-action = Написать сообщение
mail-state-loading = Загрузка писем...
mail-templates-empty-title = Пока никаких шаблонов
mail-templates-empty-desc = Форма спасает объект и тело, которое вы часто посылаете, так что вы никогда не перепечатываете его.
mail-templates-empty-action = Создать шаблон
mail-signatures-empty-title = Подписей пока нет.
mail-signatures-empty-desc = К сообщениям, которые вы отправляете, прилагается подпись.
mail-signatures-empty-action = Создать подпись
mail-rules-empty-title = Пока никаких правил.
mail-rules-empty-desc = Файлы правил, звезды или удаляет входящую почту автоматически, например, все от отправителя.
mail-rules-empty-action = Создать правило
mail-rules-error-title = Не удалось загрузить ваши правила
mail-rules-error-desc = Не удалось загрузить список правил. Проверьте подключение и повторите попытку.
mail-rule-updating = Обновление…
mail-rule-enabled = Правило включено
mail-rule-disabled = Правило отключено
mail-rule-update-failed = Не удалось обновить правило. Повторите попытку.

mail-rule-name-required = Дайте правилу название.
mail-rule-sender-required = Укажите часть адреса отправителя, например @company.com.
mail-rule-scope-hint = Проверяются только новые входящие письма. Сообщения, уже находящиеся в ящике, не изменяются.
mail-rule-effect = Новые подходящие письма будут обработаны так: { $action }.
mail-rule-created = Правило «{ $name }» создано
mail-rule-create-failed = Не удалось создать правило. Повторите попытку.

mail-recipient-suggestions = Recipient suggestions

# Compose attachment action (#3100)
mail-remove-attachment = Удалить вложение

# Message list marker for a message that carries parts (#3075)
mail-has-attachment = Есть вложения

# Chat SEND MAIL configuration and delivery notices (#3083)
mail-send-not-configured = Отправка почты не настроена: отсутствуют { $keys }. Добавьте настройки ящика в Настройки › Почта.
mail-send-no-mailbox = Почтовый ящик не подключён: добавьте свою учётную запись в Настройки › Почта, чтобы письма отправлялись с вашего адреса, а не от общего релея бота.
mail-send-mailbox-credential = У ящика { $account } нет рабочих учётных данных: подключите его заново в Настройки › Почта.
mail-send-delivery-failed = Не удалось доставить письмо: почтовый сервер его не принял. Администратор может проверить журнал сервера.
mail-send-disabled = Отправка почты недоступна в этой сборке (функция почты не включена).

# Mailbox sync failure banner in the message list (#3206)
mail-sync-banner-title = Не удалось синхронизировать ящик
mail-sync-banner-last-sync = Последняя успешная синхронизация:
mail-sync-banner-never = никогда
mail-sync-banner-retry = Повторить
mail-sync-banner-stale = Показаны последние загруженные письма.

# Plain reason shown instead of the server's raw error text (#3230)
# The raw text stays in user_email_accounts.last_error and the log.
mail-sync-reason-auth = Почтовый сервер отклонил имя пользователя или пароль.
mail-sync-reason-connect = Не удалось связаться с почтовым сервером.
mail-sync-reason-unknown = Не удалось синхронизировать ящик. Проверьте настройки учётной записи.
mail-sync-badge-error = Ошибка синхронизации

mail-send-sent = Письмо отправлено: { $id }

# Conversation view (#3232): one row per thread.
mail-thread-message-count = { $count } сообщений
mail-thread-unread-count = { $count } непрочитанных
mail-thread-senders-more = +{ $count } ещё
mail-thread-show-quoted = Показать цитируемый текст
mail-thread-empty = В этом обсуждении нет сообщений
mail-thread-mark-read = Отметить как прочитанное
mail-thread-mark-unread = Отметить как непрочитанное
mail-thread-star = Добавить в избранное
mail-thread-unstar = Убрать из избранного
mail-thread-starred = В избранном
mail-thread-archive = В архив
mail-thread-actions = Действия с обсуждением
mail-thread-signin-required = Войдите, чтобы изменить это обсуждение
mail-thread-action-failed = Не удалось обновить обсуждение
mail-conversation-empty = Обсуждений пока нет
mail-list-error-title = Не удалось загрузить письма
mail-list-error-desc = Произошла ошибка. Повторите попытку позже.
mail-thread-refresh = Обновить обсуждение

# #3298 — письмо в очереди сообщает, сколько оно ждёт и когда будет повтор.
mail-queue-title = Исходящие — ожидают отправки
mail-queue-to = кому: { $recipients }
mail-queue-waiting = в очереди { $age } · повтор через { $wait }
mail-queue-waiting-due = в очереди { $age } · повтор сейчас
mail-queue-attempts-none = ещё не отправлялось
mail-queue-attempts-one = 1 неудачная попытка
mail-queue-attempts-many = неудачных попыток: { $count }
mail-queue-dead = не отправлено — см. журнал
mail-queue-dead-count = не отправлено сообщений: { $count } — см. журнал
mail-queue-duration-seconds = { $count } с
mail-queue-duration-minutes = { $count } мин
mail-queue-duration-hours = { $count } ч
mail-queue-duration-days = { $count } д

# #3370/#3371 share notifications
email-share-invite-subject = { $sender } поделился с вами элементом
email-share-invite-body = { $sender } предоставил вам доступ { $role } к общему элементу в General Bots.
email-share-invite-open = Открыть в General Bots

# #3487 — shared Send email action: Mail compose draft from an app record
mail-record-subject = О { $label }
mail-record-context = По поводу { $label }
mail-record-draft-ready = Черновик готов в Mail — проверьте и отправьте, когда будете готовы. Ничего не отправлено.
mail-record-draft-waiting = Открыт другой черновик. Завершите или удалите его и снова выберите «Отправить письмо».
mail-record-draft-denied = У вас нет разрешения на отправку писем.
mail-record-no-recipient = У этой записи нет адреса электронной почты.

# #3483 / #3484 — recipient chips, drafts and the signature designer
mail-recipient-source-xrm = Контакт
mail-recipient-source-recent = Недавние
mail-recipient-source-directory = Каталог
mail-recipient-scope = Подсказки для { $account }
mail-recipient-invalid = { $address } — недопустимый адрес электронной почты.
mail-recipient-domain-unknown = { $address } — не полный адрес электронной почты, и домен организации не настроен.
mail-recipient-duplicate = { $address } уже получатель.
mail-recipient-count = Получателей выбрано: { $count }
mail-recipient-added = Добавлено адресов: { $count }
mail-recipient-pasted = Вставлено адресов: { $count }
mail-recipient-removed = { $address } удалён
mail-recipient-moved = { $address } перемещён в { $field }.
mail-recipient-move = Переместить получателя
mail-recipient-move-to = Переместить в
mail-recipient-move-heading = Переместить { $address } в…
mail-recipient-remove = Удалить { $address }
mail-recipient-required = Добавьте хотя бы одного получателя.
mail-recipient-fix-invalid = Исправьте выделенный адрес перед отправкой: { $address }
mail-compose-minimize = Свернуть
mail-attachment-inline = В тексте
mail-attachment-unreadable = Не удалось прочитать { $name }. Сообщение не отправлено: удалите это вложение или выберите файл заново.
mail-attachment-unreadable-generic = Не удалось прочитать вложение. Сообщение не отправлено: удалите его или выберите файл заново.
mail-schedule-date-required = Выберите дату и время
mail-schedule-datetime-invalid = Выберите корректные дату и время
mail-schedule-future-required = Выберите будущие дату и время
mail-schedule-unavailable = Планирование недоступно. Сообщение останется в Черновиках.
mail-schedule-created = Запланировано на { $when }
mail-draft-kept = Черновик сохранён на этом устройстве
mail-draft-restored = Черновик восстановлен

mail-compose-discard-title = Удалить этот черновик?
mail-compose-discard-message = Окно закроется и удалит получателей, тему, текст и неотправленные вложения, включая копию на этом устройстве.
mail-compose-discard-confirm = Удалить черновик
mail-compose-discard-cancel = Продолжить редактирование
mail-draft-unsent = Есть неотправленный черновик.
mail-draft-restore-action = Восстановить черновик
mail-draft-replace-title = Заменить ответ, который вы пишете?
mail-draft-replace-message = Восстановить «{ $subject }»? Это заменит получателя, тему и текст в этом окне. Ваш ответ сохранится, если вы продолжите писать.
mail-draft-replace-confirm = Заменить черновиком
mail-draft-replace-cancel = Продолжить ответ
mail-draft-attachment-missing = Прикрепите { $name } снова: файл слишком большой.
mail-draft-local-failed = Черновик останется только в этом окне: хранилище браузера заполнено.
mail-signature-editor-title = Конструктор подписи
mail-signature-content = Содержание
mail-signature-layout = Макет
mail-signature-layout-stacked = Столбцом
mail-signature-layout-inline = Рядом
mail-signature-display-name = Отображаемое имя
mail-signature-role = Должность
mail-signature-email = Эл. почта
mail-signature-phone = Телефон
mail-signature-links = Ссылки
mail-signature-add-link = Добавить ссылку
mail-signature-link-label = Название ссылки
mail-signature-link-url = Адрес ссылки
mail-signature-link-placeholder = https://
mail-signature-remove-link = Удалить ссылку
mail-signature-logo = Логотип (SVG)
mail-signature-logo-alt = Описание логотипа
mail-signature-remove-logo = Удалить логотип
mail-signature-scope = Использование и вид
mail-signature-accent = Акцентный цвет
mail-signature-background = Цвет фона
mail-signature-accounts = Использовать с аккаунтами
mail-signature-use-new = Новые письма
mail-signature-use-replies = Ответы
mail-signature-preview-desktop = Компьютер
mail-signature-preview-narrow = Узкий
mail-signature-preview-plain = Обычный текст
mail-signature-preview-dark = Тёмная тема
mail-signature-preview-placeholder = В предпросмотре используются примеры; заполнители никогда не сохраняются.
mail-signature-saved = Подпись сохранена
mail-signature-name-required = Дайте подписи название.
mail-signature-load-failed = Не удалось загрузить подпись.
mail-signature-none = Подпись по умолчанию не задана. Выберите подпись по умолчанию в разделе «Подписи», затем вставьте её снова.
mail-signature-insert = Вставить подпись
mail-signature-default = По умолчанию
mail-signature-preview = Предпросмотр подписи
mail-signature-rendering = Отрисовка изображения…
mail-signature-logo-ready = Логотип проверен и готов.
mail-signature-save-failed = Подпись не сохранена.
signature-source-empty = Логотип пуст.
signature-source-too-large = Логотип слишком большой.
signature-source-active-content = Логотип содержит активное содержимое и отклонён.
signature-source-external-resource = Логотип пытается загрузить внешний ресурс и отклонён.
signature-source-dimensions = Размеры логотипа слишком велики.
signature-source-not-svg = Выберите логотип SVG.
signature-design-invalid = Макет подписи недопустим.
signature-design-invalid-link = Ссылка должна начинаться с https://, mailto: или tel:.
signature-design-too-long = Строка подписи слишком длинная.
signature-design-required = Добавьте содержимое подписи.
signature-image-invalid = Изображение подписи недопустимо.
signature-image-missing = Изображение подписи отсутствует.
signature-image-too-large = Изображение подписи слишком большое.
signature-image-not-jpeg = Изображение подписи должно быть в формате JPEG.
signature-image-dimensions = Размеры изображения подписи вне допустимого диапазона.
signature-image-encode-failed = Не удалось закодировать изображение подписи.
signature-image-content-id = Ссылка на изображение подписи недопустима.

# #3485 tone review, #3486 thread context, #3468/#3469 tracking privacy

mail-tone-label = Тон
mail-tone-neutral = Нейтральный
mail-tone-warm = Тёплый
mail-tone-concise = Краткий
mail-tone-formal = Официальный
mail-tone-firm = Настойчивый
mail-tone-review = Проверить переписывание
mail-tone-hint = Ничего не изменится, пока вы не примените.
mail-tone-review-title = Проверьте переписывание
mail-tone-review-note = Цитаты, ссылки, адреса, значения и подпись остаются без изменений.
mail-tone-before = До
mail-tone-after = После
mail-tone-protected = Защищено и не изменено.
mail-tone-discard = Отменить
mail-tone-undo = Отменить последнее применение
mail-tone-apply = Применить
mail-tone-sensitive-confirm = В черновике могут быть конфиденциальные данные. Я согласен отправить его поставщику ИИ для этого переписывания.
mail-tone-continue = Продолжить
mail-tone-working = Подготовка сравнения…
mail-tone-sensitive = В черновике могут быть конфиденциальные данные. Подтвердите перед отправкой поставщику ИИ.
mail-tone-sensitive-required = Отметьте подтверждение, чтобы продолжить.
mail-tone-disabled = Изменение тона отключено для этой организации.
mail-tone-offline = Не удалось подготовить переписывание. Черновик не изменён; повторите попытку.
mail-tone-empty = Переписывать было нечего.
mail-tone-protected-list = Оставлено без изменений: 
mail-tone-protected-none = В этом черновике защищать было нечего.
mail-tone-source-ai = Написано ИИ-помощником — проверьте перед применением.
mail-tone-source-offline = Создано из вашего текста без поставщика ИИ.
mail-tone-unchanged = Переписывание совпадает с черновиком.
mail-tone-changed = Черновик изменился во время подготовки. Сохранён более новый текст — запустите сравнение снова.
mail-tone-compare-again = Сравнить снова
mail-tone-applied = Переписывание применено. Его ещё можно отменить.
mail-tone-undone = Предыдущий текст восстановлен.
mail-tone-discarded = Переписывание отменено. Черновик не изменён.
mail-track-opens-optional = Отслеживать возможные открытия (необязательно)
mail-tracking-disclosure = Я понимаю, что загрузка изображения — лишь оценка и может блокироваться.
mail-notify-opens = Сообщать о возможном открытии
mail-possible-open-title = Возможное открытие
mail-possible-open-body = Отправленное сообщение могло быть открыто. Откройте Sent для проверки.
mail-tracking-empty-title = Нет отслеживаемых сообщений
mail-tracking-empty-desc = Отслеживание необязательно и выключено. Включите его для одного сообщения в редакторе.
mail-tracking-disclaimer = Загрузка изображения не доказывает, что человек прочитал сообщение. Это оценки.
mail-tracking-none = Нет активности
mail-tracking-one = Возможное открытие
mail-tracking-many = { $count } возможных открытий
mail-tracking-unknown = Активность — неизвестна
mail-tracking-uncertain = неуверенно
mail-tracking-estimated = оценка
mail-tracking-revoked = отозвано
mail-tracking-last = Последняя активность: { $date }
mail-tracking-estimated-opens = возможных открытий (оценка)
mail-tracking-unknown-short = Неизвестно
mail-tracking-no-eligible = Ни один запрос не удалось связать с человеком.
mail-tracking-revoke = Отозвать отслеживание
mail-tracking-revoked-note = Отслеживание отозвано. Последующие запросы игнорируются.
mail-tracking-detail-meta = Активность отправки этого сообщения
mail-tracking-sent = Отправлено
mail-tracking-to = Кому
mail-tracking-expires = Токен истекает
mail-tracking-breakdown = Сырых загрузок: { $raw } · не связано: { $unknown }
mail-tracking-delete = Удалить данные отслеживания
mail-tracking-back = Назад в Sent
mail-sent-summary-possible = { $count } возможных открытий (оценка)
mail-sent-summary-unknown = { $count } с активностью без привязки
mail-sent-summary-details = Смотреть активность Sent
mail-tracking-deleted = Данные отслеживания удалены
mail-tracking-deleted-desc = Это сообщение больше не сообщает об открытиях.
mail-tracking-revoke-failed = Не удалось отозвать отслеживание.
mail-tracking-delete-failed = Не удалось удалить данные отслеживания.
mail-assist-title = Спросить об этой переписке
mail-assist-scope-note = Читаются только отмеченные сообщения; скрытые копии и отслеживание исключены.
mail-assist-intent = Намерение
mail-assist-intent-placeholder = Что вы хотите узнать или составить?
mail-assist-reference = Ссылка
mail-assist-scope = Сообщения в области
mail-assist-mode-ask = Спросить о переписке
mail-assist-mode-summarize = Суммировать
mail-assist-mode-commitments = Найти обещания
mail-assist-mode-draft = Составить ответ
mail-assist-ai = Написано ИИ-помощником — проверьте перед использованием.
mail-assist-offline = Создано из выбранного текста без поставщика ИИ.
mail-assist-use-draft = Использовать как черновик ответа
mail-assist-disclaimer = Текст ИИ может ошибаться. Проверьте факты, имена, даты и вложения перед отправкой.
mail-assist-failed = Помощник не смог ответить. Повторите попытку.
mail-smart-reply-title = Умные ответы
mail-smart-reply-preparing = Подготовка предложений…
mail-smart-reply-unavailable = Умные ответы недоступны. Напишите ответ или повторите попытку.
mail-smart-reply-templates = Шаблоны ответов
mail-smart-reply-question-1 = Да — я могу помочь.
mail-smart-reply-question-2 = Мне нужна ещё одна деталь для точного ответа. Можете уточнить?
mail-smart-reply-question-3 = Я проверю факты и отвечу точной информацией.
mail-smart-reply-scheduling-1 = Предложенное время мне подходит.
mail-smart-reply-scheduling-2 = Я не могу в это время. Можем выбрать другое?
mail-smart-reply-scheduling-3 = Пожалуйста, подтвердите удобное для вас время.
mail-smart-reply-thanks-1 = Пожалуйста.
mail-smart-reply-thanks-2 = Рад, что это помогло.
mail-smart-reply-thanks-3 = Спасибо за обновление.
mail-smart-reply-data-1 = Я могу отправить запрошенный элемент.
mail-smart-reply-data-2 = Я проверю, что у меня есть, и поделюсь.
mail-smart-reply-data-3 = Какой элемент вам нужен? Я хочу отправить правильный.
mail-smart-reply-stale = Сообщение изменилось. Выберите ответ снова.
mail-smart-reply-ready = Ответ для { $name } готов к проверке
mail-followup-title = Создать из этой переписки
mail-followup-status = Подготовлено — ещё не создано
mail-followup-destination = Назначение
mail-followup-permissions = Разрешения
mail-followup-time = Время
mail-followup-attachments = Приложенное содержимое
mail-followup-open = Открыть назначение
mail-followup-no-attachments = Вложения не выбраны.
mail-followup-retry = Это действие уже существовало; показано то же действие, без дубликата.
mail-followup-default-title = Продолжение из переписки
mail-followup-failed = Не удалось подготовить продолжение. Повторите попытку.
mail-followup-task = Задача
mail-followup-calendar = Приглашение в календарь
mail-followup-meet = Продолжение в Meet
mail-followup-drive = Копия в Drive
mail-related-title = Связанные записи
mail-related-note = Только то, что уже показывает переписка — скрытые копии и отслеживание остаются приватными.
mail-related-none = Записи ещё не связаны. Найдите ниже, чтобы связать переписку.
mail-related-unlink = Отвязать
mail-related-contact = Контакт
mail-related-account = Аккаунт
mail-related-opportunity = Сделка
mail-related-ticket = Тикет
mail-related-search-placeholder = Искать в этом workspace
mail-related-hint = Выберите тип и ищите в workspace.
mail-related-no-match = В этом workspace нет подходящей записи.
mail-related-link = Связать
mail-related-audit = История связей
mail-related-link-failed = Не удалось связать запись.
mail-related-unlink-failed = Не удалось отвязать запись.
mail-related-search-failed = Поиск недоступен.

# Mail inbox, folders, triage and reading pane (#3466 / #3481 / #3482 / #3502)
mail-account-all = Все ящики
mail-account-label = Почтовый ящик
mail-account-setup-hint = Укажите адрес ящика и имена серверов входящей и исходящей почты вашего провайдера. Ничего не сохраняется, пока подключение не проверено.
mail-accounts = Учётные записи
mail-add-account = Добавить ящик

# First-run sender/setup failures (#3831) — no server field names here.
mail-setup-missing-sender = Добавьте учётную запись электронной почты, чтобы отправить это сообщение. Ничего не отправлено.
mail-setup-missing-sender-detail = Ваше сообщение остаётся открытым. После настройки учётной записи проверьте его и нажмите «Отправить».
mail-setup-auth-expired = Сеанс почты истёк или был отклонён. Ничего не отправлено.
mail-setup-auth-expired-detail = Войдите в учётную запись снова и повторите отправку. Ваше сообщение остаётся открытым.
mail-setup-permission = Этой учётной записи не разрешено отправлять почту. Ничего не отправлено.
mail-setup-permission-detail = Используйте другого отправителя или попросите администратора выдать разрешение, затем повторите попытку.
mail-setup-load-failed = Не удалось загрузить ваши учётные записи почты. Ничего не отправлено.
mail-setup-load-failed-detail = Проверьте подключение и повторите попытку.
mail-setup-unreachable = Не удалось связаться с почтовым сервером. Ничего не отправлено.
mail-setup-unreachable-detail = Проверьте подключение и настройки сервера учётной записи, затем повторите попытку.
mail-setup-choose-account = Выберите учётную запись для отправки этого сообщения. Ничего не отправлено.
mail-setup-choose-account-detail = Выберите одну из ваших учётных записей почты и снова нажмите «Отправить».
mail-setup-choose-account-action = Выбрать учётную запись
mail-setup-loading = Загрузка учётных записей почты…
mail-setup-unknown = Почта не смогла отправить это сообщение. Ничего не отправлено.
mail-setup-unknown-detail = Повторите попытку. Если это повторяется, проверьте настройку учётной записи.
mail-apply = Применить
mail-archive-denied = Сеанс истёк. Войдите снова, чтобы архивировать почту.
mail-archive-done = В архив. Перемещено бесед: { $count }.
mail-archive-error = Не удалось завершить архивирование. Сообщения не изменены.
mail-archive-none-selected = Сначала выберите беседу.
mail-archive-nothing = Ничего не архивировано: выбранного больше нет в этом ящике.
mail-archive-offline = Нет сети. Ничего не архивировано.
mail-archive-partial = В архив { $done } из { $total }; { $failed } уже недоступны.
mail-archive-selection = Архивировать выбранное
mail-archive-single = Архивировать письмо
mail-archive-thread = Архивировать беседу
mail-archive-undo = Отменить
mail-archive-undo-progress = Восстановление…
mail-archive-undone = Восстановлено сообщений: { $count }.
mail-categories = Категории
mail-categories-empty = Категорий пока нет. Создайте её, чтобы группировать почту без перемещения.
mail-categorize = Категория…
mail-categorize-apply = Применить
mail-categorize-done = Категории обновлены.
mail-categorize-none = Ничего не изменено.
mail-categorize-remove = Убрать
mail-categorize-title = Применить или убрать категории
mail-category-active = Фильтр категории: { $names }
mail-category-clear = Сбросить фильтр
mail-category-create = Новая категория
mail-category-empty-title = Нет писем с этой категорией
mail-category-empty-desc = Примените категорию к письму или выберите другую в навигации.
mail-chat-access-denied = У вас больше нет доступа к этой беседе.
mail-chat-ask = Спросить Chat
mail-chat-checking = Проверка доступа…
mail-chat-context-prefix = Контекст: почта { $label }
mail-chat-default-question = Составь вежливый ответ на это письмо.
mail-chat-folder = Папка
mail-chat-from-line = От { $sender } · { $count } писем в беседе
mail-chat-includes = Что будет добавлено
mail-chat-insert = Добавить в черновик ответа
mail-chat-inserted = Добавлено в черновик ответа. Проверьте и отправьте, когда будете готовы.
mail-chat-messages = Писем в беседе: { $count }
mail-chat-opening = Открываем беседу…
mail-chat-question = Ваш вопрос
mail-chat-question-prefix = Вопрос: { $question }
mail-chat-question-required = Сначала напишите вопрос.
mail-chat-reference = Письмо: { $subject }
mail-chat-remove-context = Убрать контекст
mail-chat-review = Проверьте контекст, затем добавьте его в черновик чата.
mail-chat-review-empty = Сначала подготовьте ответ в Chat, затем проверьте его здесь.
mail-chat-review-ready = Ответ готов. Проверьте его, прежде чем добавлять в черновик.
mail-chat-review-stale = Черновик изменился, пока готовился ответ. Проверьте предложение ещё раз.
mail-chat-sender = От: { $sender }
mail-chat-type-mail = письмо
mail-chat-unavailable = Чат сейчас недоступен. Откройте Chat и попробуйте снова.
mail-clear-selection = Снять выделение
mail-collapse-all = Свернуть всё
mail-conversation-timeline = Хронология беседы
mail-count-messages = Бесед: { $count }
mail-count-one = 1 беседа
mail-density-comfortable = Свободная
mail-density-compact = Компактная
mail-density-toggle = Компактный вид
mail-draft-reply-chat = Составить ответ на это письмо
mail-reply-target-required = Выберите сообщение для ответа.
mail-empty-setup-action = Добавить ящик
mail-empty-setup-desc = Для почты нужен ящик. Укажите адрес и серверы провайдера; подключение проверяется перед сохранением.
mail-empty-setup-title = Подключите первый ящик
mail-expand-all = Развернуть всё
mail-filter-attachment = С вложением
mail-filter-date = С даты
mail-filter-from = От
mail-filter-unread = Непрочитанные
mail-folder-actions = Действия с папкой
mail-folder-created = Папка создана в этом ящике.
mail-folder-local-only = Папки локальны для этого ящика; провайдер не изменяется.
mail-folder-name = Имя папки
mail-folder-name-required = Введите имя папки.
mail-folder-new = Новая папка
mail-folder-pin = Закрепить папку
mail-folder-remove = Удалить папку
mail-folder-remove-confirm = Удалить «{ $name }»? Письма перейдут в Корзину.
mail-folder-removed = Папка удалена; письма перешли в Корзину.
mail-folder-rename = Переименовать папку
mail-folder-renamed = Папка переименована в этом ящике.
mail-folder-unpin = Открепить папку
mail-folder-unread-count = { $count } непрочитанных
mail-folders-aria = Почтовые ящики
mail-folders-title = Ваши папки
mail-list-empty-search-desc = Сбросьте фильтр или попробуйте другого отправителя, дату или вложение.
mail-list-empty-search-title = Ничего не найдено
mail-move-done = Бесед перемещено в «{ $folder }»: { $count }.
mail-move-no-match = Подходящих папок нет.
mail-move-none = Ничего не перемещено.
mail-move-one-account = Выбирайте письма только из одного ящика.
mail-move-search = Поиск папок
mail-move-title = Переместить в папку
mail-move-to = Переместить…
mail-offline-desc = Показаны уже загруженные письма. Для отправки и сортировки нужна сеть.
mail-online-resumed = Снова в сети.
mail-rail-collapse = Свернуть ящики
mail-rail-expand = Развернуть ящики
mail-rail-toggle = Показать или скрыть ящики
mail-reading-pane-hide = Скрыть панель чтения
mail-reading-pane-show = Показать панель чтения
mail-refresh = Обновить
mail-shortcut-archive = Архивировать беседу
mail-forwarded-message = Пересланное сообщение
mail-forward-from = От: { $value }
mail-forward-date = Дата: { $value }
mail-forward-subject = Тема: { $value }
mail-forward-empty = В исходном сообщении нет текста.
mail-forward-attachments = Вложения: { $value }
mail-forward-load-failed = Не удалось загрузить исходное сообщение, поэтому оно не было переслано.
mail-forward-attachments-unnamed = Вложения: включены (имена файлов недоступны)
mail-shortcut-compose = Новое письмо
mail-shortcut-disabled-hint = Горячие клавиши не работают, пока вы печатаете в поле.
mail-shortcut-forward = Переслать
mail-shortcut-help = Показать эту справку
mail-shortcut-next = Следующая беседа
mail-shortcut-open-conv = Открыть беседу
mail-shortcut-previous = Предыдущая беседа
mail-shortcut-reply = Ответить
mail-shortcut-reply-all = Ответить всем
mail-shortcut-search = Поиск
mail-shortcut-undo = Отменить архивирование
mail-shortcuts-title = Горячие клавиши
mail-thread-forward = Переслать
mail-thread-more = Ещё
mail-thread-select = Выбрать { $subject }
mail-undo-expired = Время отмены истекло.
mail-tracking-prefs = Настройки уведомлений
mail-tracking-mute = Отключить уведомления о возможных открытиях на 24 часа
mail-tracking-quiet = Тихие часы
mail-tracking-quiet-from = с
mail-tracking-quiet-to = до
mail-tracking-prefs-save = Сохранить настройки уведомлений
mail-tracking-prefs-saved = Настройки уведомлений сохранены.
mail-tracking-prefs-failed = Настройки уведомлений не сохранены.
mail-count-selected = Выбрано: { $count }
mail-search-results = Результатов: { $count } по запросу «{ $query }»
mail-search-load-more = Загрузить ещё
mail-search-loaded = Загружено { $count } по запросу «{ $query }»
mail-search-loaded-count = Загружено { $count }

# #3675 — Mail compose toolbar commands (mail keeps its own namespace).
mail-command-attach = Прикрепить файл
mail-command-bold = Жирный
mail-command-italic = Курсив
mail-command-underline = Подчёркнутый
mail-command-bulleted-list = Маркированный список
mail-command-numbered-list = Нумерованный список
mail-command-insert-link = Вставить ссылку
mail-command-insert-image = Вставить изображение
mail-command-insert-template = Вставить шаблон
mail-command-insert-signature = Вставить подпись
mail-placeholder-email = you@example.com
mail-refresh-unavailable = Не удалось обновить письма. Попробуйте ещё раз.

mail-followup-review = Проверьте перед созданием
mail-followup-review-hint = Подготовлено из переписки «{title}». Ничего не создаётся до подтверждения.
mail-followup-prefill = Заполнено для проверки
mail-followup-thread = Переписка по почте
mail-followup-opened = Открыто в {app} для проверки — ещё не создано.
mail-followup-confirm-copy = Подтвердить копию
mail-followup-drive-saving = Сохранение копии в Drive...
mail-followup-drive-created = Копия сохранена в Drive.
mail-followup-destination-task = Задачи — новая задача
mail-followup-destination-calendar = Календарь — новое событие
mail-followup-destination-meet = Meet — новая комната
mail-followup-destination-drive = Drive — копия из письма
mail-followup-permission-task = Создаёт задачу, видимую рабочему пространству и исполнителям.
mail-followup-permission-calendar = Создаёт событие в вашем календаре; гостям нужно приглашение.
mail-followup-permission-meet = Создаёт комнату в этом рабочем пространстве; вход через ваш аккаунт.
mail-followup-permission-drive = Копирует выбранное содержимое в ваше пространство Drive.
mail-followup-prefill-task = Название и срок (если указан) со ссылкой на переписку; ничего не сохраняется до Создать задачу.
mail-followup-prefill-calendar = Название и время начала/окончания со ссылкой на переписку; ничего не сохраняется до Сохранить.
mail-followup-prefill-meet = Название и описание со ссылкой на переписку; ничего не создаётся до Создать и войти.
mail-followup-prefill-drive = Копия в Drive со ссылкой на переписку и выбранными вложениями; ничего не сохраняется до Подтвердить копию.
mail-download-attachment = Скачать вложение
mail-sent-success = Письмо отправлено
mail-sent-local-demo = Сохранено в «Отправленные» локального демо-ящика. Внешнее сообщение не отправлялось.
mail-label-created = Знак создан
mail-template-saved = Шаблон сохранён
mail-rule-delete-confirm = Удалить это правило?
mail-rule-deleted = Правило удалено
mail-rule-delete-failed = Не удалось удалить правило. Повторите попытку.

# #3680 work item / narrow / review strings
mail-followup-from-email = Напоминание по письму
mail-followup-participants = Участники
mail-followup-participants-empty = Участники не выбраны.
mail-rail-resize-label = Изменить ширину панели почтовых ящиков
mail-rail-resize-hint = Перетащите или используйте стрелки, чтобы изменить ширину панели почтовых ящиков
mail-draft-minimized-label = Черновик свёрнут: {subject}
