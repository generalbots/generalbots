# Assistant shell — chrome, chat, consent, Drive and Sources (#3293)
#
# Russian. The shell rewrites `.` to `-` before reading the catalogue
# (modules/01_state.js, A.t), so these ids are the dashed form of the
# `assistant.x` / `settings.x` keys the modules call. Most entries replace
# machine-translated strings in the bundled assistant/i18n/ru.js.

# ─── Sidebar, chat header, composer

assistant-new-chat = Новый чат
assistant-search = Поиск…
assistant-drive = Диск
assistant-settings = Параметры
assistant-placeholder = Чем я могу помочь?
assistant-good-morning = Доброе утро
assistant-good-afternoon = Добрый день
assistant-good-evening = Добрый вечер
assistant-today = Сегодня
assistant-yesterday = Вчера
assistant-earlier = Ранее
assistant-untitled = Без названия
assistant-user = Пользователь
assistant-copy = Копировать
assistant-copied = Скопировано
assistant-wrap = Перенос строк
assistant-code-lang = Код
assistant-text-lang = Текст
assistant-nowrap = Без переноса
assistant-rename = Переименовать
assistant-delete = Удалить
assistant-delete-confirm = Удалить этот чат?
assistant-connected = Подключено
assistant-connecting = Подключение…
assistant-disconnected = Отключено
assistant-on-this-computer = на этом компьютере
assistant-on-your-network = в вашей сети
assistant-external = внешний
assistant-send = Отправить
assistant-stop = Остановить генерацию
assistant-attach = Прикрепить файл
assistant-sign-out = Выйти
assistant-drive-error = Не удалось загрузить Диск.
assistant-reasoning = Рассуждение
assistant-thinking = Думаю…
assistant-thought-for = Думал
assistant-reconnecting = Переподключение…
assistant-reconnected = Соединение восстановлено
assistant-scroll-bottom = В конец
assistant-sources = Источники
assistant-details = Подробности
assistant-tool-unavailable = Инструмент недоступен в этой редакции
assistant-save-send = Сохранить и отправить
assistant-wait-response = Дождитесь окончания ответа
assistant-cancel = Отмена
assistant-confirm-continue = Продолжить
assistant-export = Экспорт
assistant-export-md = Экспорт в Markdown
assistant-export-error = Не удалось экспортировать чат
assistant-print = Печать / PDF

# ─── Errors

assistant-error-generic = Произошла ошибка. Попробуйте ещё раз.
assistant-error-model-unreachable = Не удалось связаться с языковой моделью.
assistant-error-model-auth = Учётные данные модели отклонены.
assistant-error-model-rate-limited = Модель ограничивает запросы. Подождите немного.
assistant-error-model-error = Модель вернула ошибку.
assistant-error-timeout = Время запроса истекло.
assistant-error-context-exceeded = Этот чат длиннее, чем модель может прочитать за один раз. Начните новый чат или отправьте файл поменьше.
assistant-open-model-settings = Открыть настройки модели
assistant-retry = Повторить
assistant-load-error = Не удалось загрузить этот чат.

# ─── Consent and the Virtual Machine permission cards

assistant-consent-title = Запрос разрешения
assistant-consent-allow = Разрешить один раз
assistant-consent-deny = Запретить
assistant-consent-granted = Разрешено
assistant-consent-denied = Запрещено
assistant-consent-failed = Не удалось сохранить решение
assistant-consent-expired = Срок действия запроса истёк.
assistant-consent-forbidden = Здесь нельзя сохранить это решение.
assistant-consent-open-row = Открытый запрос
assistant-vm-agent-chat = Ассистент
assistant-vm-wants-file-read = { $agent } хочет прочитать файл в виртуальной машине
assistant-vm-wants-file-write = { $agent } хочет изменить файл в виртуальной машине
assistant-vm-wants-file-delete = { $agent } хочет удалить файл в виртуальной машине
assistant-vm-wants-browser = { $agent } хочет получить доступ к интернету из виртуальной машины
assistant-vm-wants-network = { $agent } хочет установить пакеты из интернета в виртуальной машине
assistant-vm-wants-drive-save = { $agent } хочет сохранить файлы из виртуальной машины в ваш Диск
assistant-vm-wants-external-save = { $agent } хочет отправить файлы из виртуальной машины на внешний диск ({ $provider })
assistant-vm-repair = Исправленная версия программы
assistant-vm-background = Работает в фоновом режиме
assistant-vm-language = Язык:
assistant-vm-packages = Установки из интернета:
assistant-vm-from = Откуда:
assistant-vm-protected = Запрос затрагивает учётные данные агента: разрешить можно только один раз.
assistant-vm-allow-once = Разрешить один раз
assistant-vm-allow-conversation = Разрешить в этом чате
assistant-vm-allow-all = Разрешить всё
assistant-vm-deny = Запретить
assistant-vm-allowed-once = Разрешено один раз
assistant-vm-allowed-conversation = Разрешено в этом чате
assistant-vm-allowed-all = Полное разрешение в этом чате
assistant-vm-chip = Полное разрешение: { $agent }
assistant-vm-revoke = Отозвать
assistant-vm-revoked = Полное разрешение отозвано
assistant-vm-agent-chat-subject = Ассистент
assistant-vm-agent-subject = { $name }
assistant-vm-send-head = Подтверждение
assistant-vm-send-confirm = Отправка отменит открытый запрос разрешения. Всё равно отправить?
assistant-vm-send-go = Отправить
assistant-vm-send-back = Вернуться к запросу
assistant-vm-kicker = Нужно ваше разрешение
assistant-vm-where = Где:
assistant-vm-where-vm = Виртуальная машина
assistant-vm-dest = Назначение:
assistant-vm-where-drive = ваш Диск
assistant-vm-where-external = внешний диск ({ $provider })
assistant-vm-all-note = Разрешить всё: каждое действие этого агента в этом чате, только внутри виртуальной машины.
assistant-vm-outside-note = Выходит за пределы виртуальной машины: «Разрешить всё» не покрывает это действие.
assistant-vm-denied = Запрещено вами: ничего не выполнено
assistant-vm-shown-typing = { $title }. Нажмите Alt+P, чтобы ответить.
assistant-vm-still-open = Запрос разрешения всё ещё открыт.
assistant-vm-esc-open = Открыт запрос разрешения. Выберите вариант; «Запретить» ничего не выполнит.
assistant-vm-waiting-row = Ожидание вашего разрешения
assistant-vm-all-scope = только внутри виртуальной машины

# ─── Settings chrome

settings-back = Назад к чату
settings-model = Модель
settings-agent-runtime = Режим агента
settings-current-model = Текущая модель
settings-bg-opacity = Прозрачность
settings-bg-scale = Масштаб
settings-frost = Слой мороза (размытие)
settings-slider-reset = По умолчанию
settings-retry = Повторить
settings-text-small = Мелкий
settings-text-default = Обычный
settings-text-large = Крупный
settings-text-xlarge = Очень крупный
settings-preview-windowed = Оконная версия
settings-preview-windowed-title = Оконная версия (предпросмотр)
settings-preview-windowed-desc = Открывает классический оконный менеджер с чатом в окне и всеми доступными приложениями. Ассистент остаётся по умолчанию.
settings-preview-windowed-open = Открыть оконную версию
assistant-agent-label = Агент
assistant-agent-on-tip = Агент включён: ассистент может выполнять команды на этом компьютере
assistant-agent-off-tip = Агент выключен: ассистент отвечает только текстом
assistant-agent-unavailable = Режим агента недоступен на этом компьютере. Что нужно — в разделе Параметры › Модель › Агент по подписке.

# ─── Drive

drive-name = Имя
drive-size = Размер
drive-modified = Изменено
drive-root = Диск
drive-loading = Загрузка...
drive-empty-title = Файлов пока нет
drive-empty-desc = Загрузите файлы кнопкой выше или перетащите их сюда.
drive-empty-search-title = Ничего не найдено
drive-empty-search-desc = Нет файла с «{ $query }» в имени.
drive-empty-inbox-desc = Файлы, прикреплённые в чате, появятся здесь.
drive-empty-desc-long = Загрузите файлы кнопкой выше или перетащите их сюда. Затем используйте их в чате.
drive-empty-limit = PDF · WORD · EXCEL · ИЗОБРАЖЕНИЯ · ДО
drive-error-title = Не удалось загрузить
drive-error-desc = Проверьте соединение и повторите попытку.
drive-uploading = Загрузка...
drive-upload-done = Загрузка завершена
drive-replaced = заменён
drive-upload-failed = не удалось
drive-upload-failed-title = Загрузка не завершена
drive-search-empty = Ничего не найдено
drive-folder-prompt = Имя новой папки:
drive-folder-error = Не удалось создать папку
drive-folder-exists = Элемент с таким именем уже существует
drive-delete-confirm = Удалить
drive-rename-exists = Элемент с таким именем уже существует
drive-rename-error = Не удалось переименовать
drive-download-error = Не удалось скачать
drive-preview-error = Не удалось открыть предпросмотр
drive-fetching = Загрузка файла...
drive-attached = Файл прикреплён к чату
drive-chat-attachments = Вложения чата
drive-conversation-files = Файлы чата
drive-storage-unavailable = Хранилище сейчас недоступно.
drive-version-history = История версий
drive-share-link = Копировать ссылку для общего доступа
drive-copy-link = Копировать ссылку
drive-versions-loading = Загрузка версий...
drive-versions-empty = Предыдущих версий нет. Версии сохраняются автоматически при перезаписи файла.
drive-versions-restore = Восстановить
drive-versions-restored = Версия восстановлена
drive-versions-denied = У вас нет прав на просмотр истории этого файла.
drive-versions-restore-denied = У вас нет прав на восстановление этой версии.
drive-link-creating = Создание ссылки...
drive-link-denied = У вас нет прав на общий доступ к этому файлу.
attach-pdf-no-preview = Предпросмотр PDF в этом браузере недоступен.
attach-pasted-text = вставленный-текст
attach-unavailable = Содержимое недоступно
panel-close = Закрыть панель
suggestion-remove = Удалить подсказку
key-models-empty = Провайдер не вернул ни одной модели.
key-models-no-match = Модели с таким названием нет.

# ─── Sources (MCP servers and Agent Skills)

settings-sources = Источники
settings-sources-heading = Серверы и навыки
settings-sources-desc = Что ассистент может вызывать в каждом чате: серверы MCP, добавляющие инструменты, и навыки агента, добавляющие процедуры.
settings-sources-mcp-title = Серверы MCP
settings-sources-mcp-hint = Серверы, которые агент вызывает по Model Context Protocol; каждый добавляет инструменты и ресурсы интерфейса.
settings-sources-loading-mcp = Загрузка серверов MCP…
settings-sources-mcp-empty = Серверы MCP не зарегистрированы
settings-sources-mcp-empty-hint = Добавьте сервер MCP в приложении «Источники», чтобы дать агенту больше инструментов.
settings-sources-mcp-count = %n настроено
settings-sources-active = Включён
settings-sources-inactive = Отключён
settings-sources-enable = Включить
settings-sources-disable = Отключить
settings-sources-tool-single = %n инструмент
settings-sources-tool-count = %n инструментов
settings-sources-skills-title = Навыки агента
settings-sources-skills-hint = Вставьте пакет SKILL.md, чтобы обучить бота повторяемой процедуре.
settings-sources-skills-placeholder = Вставьте документ SKILL.md
settings-sources-skills-import = Импортировать навык
settings-sources-loading-skills = Загрузка навыков…
settings-sources-skills-empty = Навыки не установлены
settings-sources-skills-empty-hint = Импортируйте первый документ SKILL.md выше.
settings-sources-skills-count = %n установлено
settings-sources-agent = От агента
settings-sources-importing = Импорт…
settings-sources-imported = %n импортировано
settings-sources-import-failed = Не удалось импортировать: %n
settings-sources-paste-first = Сначала вставьте документ SKILL.md
settings-sources-toggled = %n обновлено
settings-sources-toggle-failed = Не удалось обновить: %n
settings-sources-remove = Удалить
settings-sources-removed = %n удалено
settings-sources-remove-failed = Не удалось удалить: %n
settings-sources-remove-confirm = Удалить навык %n? Это нельзя отменить.
settings-sources-unavailable = Источники недоступны
settings-sources-unavailable-hint = Служба источников не ответила.
settings-sources-load-failed = Не удалось загрузить: %n

# ─── Machine, patterns and file kinds

assistant-loading = Загрузка…
file-kind-archive = Архив
file-kind-data-json = Данные (JSON)
file-kind-presentation-pptx = Презентация (PPTX)
file-kind-spreadsheet-ods = Таблица (ODS)
file-kind-spreadsheet-xlsx = Таблица (XLSX)
file-kind-text = Текст
file-kind-text-document-odt = Текстовый документ (ODT)
machine-configure = Настроить агентов
machine-disk-used = Занято на диске
machine-image = Образ
machine-no-accounts = Подписной агент не подключён.
machine-no-activity = В этой сессии операций нет.
machine-no-snaps = Точек восстановления нет.
machine-snap-count = Точки восстановления
machine-snaps-off = Точки восстановления недоступны.
memory-delete = Удалить
pattern-none = Нет
quota-no-usage-30-days = За последние 30 дней использования нет.
shell-sidebar = Боковая панель
stay-on-local-model = Остаться на локальной модели
vm-reason-file-not-found = Файл не найден в Диске
vm-reason-too-large = Файл больше предела 100 МБ
vm-verb-drive-save = Сохранить в Диск
vm-verb-external-save = Отправить на внешний диск
vm-verb-file = Файл

# ─── Login recovery and file naming (carried over from the original file)

login-recovery-save = Сохранить и подписать
login-recovery-saving = Спасение...
login-recovery-back = Вернемся к подписанию
download-failed = Ошибка загрузки
no-file-named = Нет файла с Δ{$q}▪ во имя.

# ─── Shared keys with a shell-specific wording

assistant-shell-conversations = Чаты
assistant-shell-machine = Виртуальная машина
assistant-shell-close = Закрыть
assistant-drive-close = Закрыть
assistant-drive-folders = Папки

# Composer (#3293)
assistant-engine = Движок
assistant-enter-sends = Enter отправляет · Shift+Enter переносит строку
assistant-use-drive-file = Использовать файл Drive

# #3363 — suite audit: explicit empty/denied/unavailable states and mobile recovery.
assistant-auth-retry = Переподключение к рабочему пространству. Повтор автоматически — проверьте соединение.

# #3363 — suite audit: explicit empty/denied/unavailable states and mobile recovery.
assistant-title = Ассистент
