# =============================================================================
# General Bots — en — Drive and files
#
# Split from ui.ftl (#2087). English is the source of truth: author keys in
# botlib/locales/en/ and never define the same key in two files.
# =============================================================================

# -----------------------------------------------------------------------------
# Drive / Files
# -----------------------------------------------------------------------------
drive-title = Поехали.
drive-upload = Загрузка
drive-new-folder = Новая папка
drive-empty = Загрузите что-нибудь!
drive-search = Поиск файлов...
drive-sort-name = Имя
drive-sort-date = Дата
drive-sort-size = Размер
drive-sort-type = Тип
drive-view-grid = Вид сетки
drive-view-list = Список
drive-selected = - Я не знаю.{ $count ->
    [one] { $count }выбранный пункт
    *[other] { $count }Отобранные позиции
    }- Я не знаю.
drive-file-size = - Я не знаю.{ $size ->
    [bytes] { $value }B
    [kb] { $value }КБ
    [mb] { $value }БМ
    [gb] { $value }ГБ
    *[other] { $value }байт
    }- Я не знаю.
drive-drop-files = Сбросить файлы здесь, чтобы загрузить

# Drive translations
drive-my-drive = Мой путь
drive-shared = Совместно со мной
drive-recent = Последние
drive-starred = Звездный
drive-trash = Мусор
drive-loading-storage = Загрузка хранилища...
drive-storage-used = { $used }В процентах{ $total }использованные
drive-empty-folder = Эта папка пуста

# Drive → Use in chat (#2568)
drive-use-in-chat = Использовать в чатах
drive-use-in-chat-preparing = Подготовка %n...
drive-use-in-chat-attached = Присоединен к разговору: %n
drive-use-in-chat-failed = Невозможно прикрепить файл к разговору.
drive-use-in-chat-timeout = Откройте чат, чтобы прикрепить файл.
# Share intake (PWA share target)
drive-share-intake-title = Сохранить общие файлы для управления
drive-share-intake-intro = Проверьте все, что есть ниже, и сохраните их на вашем Драйвере.
drive-share-intake-heading = Общие пункты
drive-share-intake-loading = Загрузка совместно используемых предметов...
drive-share-intake-auth-hint = Если сохранённый не сработает, подпишитесь на General Bots и попробуйте снова. Общие файлы хранятся в этом браузере временно до сохранения или очистки.
drive-share-intake-save = Сохранить для управления
drive-share-intake-open-drive = Открыть двигатель
drive-share-intake-no-shared = Не было найдено никаких общих файлов. Вы можете открыть Драйв и загрузить вручную.
drive-share-intake-no-files = Никакого обмена файлами не проводилось.
drive-share-intake-text-shown = Приведенный выше общий текст/ссылка.
drive-share-intake-unavailable = отсутствует
drive-share-intake-read-error = Не удалось прочитать общие пункты.
drive-share-intake-read-failed = Невозможно прочитать общие файлы. Открыть Драйв для загрузки вручную.
drive-share-intake-sign-in-required = Подпишитесь, чтобы сохранить файлы для управления.
drive-share-intake-uploading = Загрузка
drive-share-intake-saved = Сохранили файлы для Драйв.
drive-share-intake-saved-partial = Некоторые файлы не могут быть сохранены. Вы можете попробовать еще раз.

# semantic i18n key (#2542)
drive-my-files = Мои файлы
drive-root-tab = Корень

# semantic i18n key (#2542)
drive-loading-files = Загрузка файлов...

# semantic i18n key (#2542)
drive-drop-hint = Сбрасывать файлы или папки здесь для загрузки

# semantic i18n key (#2542)
drive-search-all-placeholder = Поиск всех файлов...
drive-search-all-aria-label = Поиск всех файлов по имени и содержанию

# -----------------------------------------------------------------------------
# #2328 — loading / empty / error state copy
# -----------------------------------------------------------------------------
drive-starred-empty-title = Нет звездных файлов
drive-starred-empty-desc = Посмотрите любой файл или используйте его меню β, чтобы держать его в одном щелчке.
drive-shared-empty-title = Нет общих файлов
drive-shared-empty-desc = Файлы, которыми вы делитесь, появляются здесь.
drive-list-error-title = Этот список не мог быть загружен
drive-list-error-desc = Не отвечает во времени. Проверьте связь и попробуйте снова.
drive-file-too-big = exceeds the 75 MB per-file Drive limit
drive-upload-summary-failed = {done} uploaded, {failed} failed
drive-upload-not-completed = Upload not completed
drive-upload-target-fixed = Загрузка продолжается в { $path }. Смена папки не меняет место назначения.
drive-close = Close

# Shared folder grant (#3033, #3100)
drive-recipient-email = Электронная почта получателя
drive-permission = Разрешение
drive-shared-with = Доступ открыт для { $recipient } с ролью { $role }.

# Shared folder grant roles (#3033, #3100)
drive-can-edit = Может редактировать
drive-can-view = Может просматривать

# Attach from Drive in the composer (#3290)
assistant-attach-from-drive = Прикрепить из Drive
drive-picker-title = Прикрепить из Drive
drive-picker-search = Искать в этой папке
drive-picker-loading = Загрузка…
drive-picker-empty = Эта папка пуста.
drive-picker-no-match = Нет файлов, соответствующих поиску.
drive-picker-list-error = Не удалось получить список Drive
drive-picker-attaching = Прикрепление
drive-picker-attach-error = Не удалось прикрепить
drive-picker-folder = папка
drive-picker-too-big = Файл слишком большой (лимит 50 МБ на файл)
drive-picker-no-target = Поле сообщения недоступно.

# #3291 — inline version history and share links in the Drive views
drive-versions-failed = Не удалось загрузить историю версий.
drive-versions-restore-failed = Не удалось восстановить эту версию.
drive-version-restored = Версия восстановлена
drive-link-copied = Ссылка скопирована в буфер обмена
drive-copy-failed = Не удалось скопировать ссылку в буфер обмена.
drive-link-failed = Не удалось создать ссылку для общего доступа.
drive-share-link-title = Ссылка для общего доступа

# #3730 — next bounded page of immediate children
drive-load-more = Загрузить ещё

# #3718 — derived Office artifact classification
artifact-classification-downgrade = Показана метка; полная водяная метка применяется к предпросмотру и экспорту.
artifact-classification-missing = У исходного документа нет классификации; предпросмотр недоступен.
artifact-classification-expired = Срок этого размещённого предпросмотра истёк. Откройте исходный документ для нового предпросмотра.
artifact-classification-level-public = Открытый
artifact-classification-level-internal = Внутренний
artifact-classification-level-confidential = Конфиденциальный
artifact-classification-level-restricted = Ограниченный
artifact-classification-unknown = Классификация источника не распознана; артефакт не создан.
artifact-classification-view-denied = У вас нет разрешения на просмотр этого документа.
artifact-classification-expiry-missing = Для временного экспорта требуется политика истечения срока.
artifact-classification-label-missing = Отсутствует метка классификации источника; артефакт не создан.
artifact-classification-label-missing-alt = Попросите владельца документа задать метку классификации и повторите попытку.
artifact-classification-search-excerpt = Поисковый фрагмент лишил бы артефакт обязательной метки и водяного знака.
artifact-classification-search-excerpt-alt = Откройте предпросмотр с меткой вместо индексирования фрагмента.
artifact-classification-reshare-policy = Политика источника не разрешает повторный обмен этим производным объектом.
artifact-classification-reshare-audience = Политика источника не содержит утверждённой аудитории для этого производного объекта.
artifact-classification-print-denied = Печать — отдельное разрешение от просмотра или экспорта.
artifact-classification-download-denied = Долговечная копия требует явного разрешения на скачивание.
artifact-classification-export-denied = Экспорт — отдельное разрешение от просмотра, печати или повторного обмена.
artifact-classification-export-policy = Политика классификации источника не разрешает экспорт.
artifact-classification-export-policy-alt = Попросите владельца документа копию, одобренную для экспорта.

# #4661 — Drive format registry and metadata/preview cards
drive-format-metadata = Метаданные
drive-format-open = Открыть
drive-format-open-new-tab = Открыть в новой вкладке
drive-format-retry = Повторить чтение метаданных
drive-format-unknown-format = Формат не каталогизирован
drive-format-spoofed = Расширение не соответствует содержимому файла.
drive-format-encrypted-title = Зашифрованный файл
drive-format-encrypted-detail = Файл зашифрован или защищён паролем. Предпросмотр содержимого недоступен.
drive-format-truncated-title = Файл усечён
drive-format-truncated = Файл усечён или повреждён; метаданные неполные.
drive-format-corrupt-title = Файл может быть повреждён
drive-format-corrupt = Файл выглядит повреждённым; метаданные могут быть неполными.
drive-format-empty-detail = У этого файла нет содержимого для предпросмотра.
drive-format-no-preview-title = Предпросмотр для этого формата недоступен
drive-format-no-preview-detail = Этот тип файла каталогизирован, но браузер не может отобразить его содержимое. Скачайте файл или откройте его в подходящем приложении.
drive-format-uncatalogued-title = Формат не каталогизирован
drive-format-uncatalogued-detail = Этот формат отсутствует в реестре форматов Drive. Показаны общие сведения о файле.
drive-format-partial-detail = Часть метаданных не удалось прочитать в пределах установленных ограничений.
drive-format-metadata-failed = Не удалось прочитать метаданные. Показаны общие сведения; повторите попытку или скачайте файл.
drive-format-archive-title = Метаданные архива
drive-format-archive-no-listing = Для этого формата архива список недоступен; вместо него показаны метаданные.
drive-format-archive-contents = Содержимое архива
drive-format-entries-label = элементов
drive-format-archive-name = Имя
drive-format-archive-size = Размер
drive-format-archive-compressed = Сжатый
drive-format-archive-modified = Изменён
drive-preview-reading = Чтение файла...
drive-preview-reading-metadata = Чтение метаданных файла...
drive-format-status-ok = OK
drive-format-status-partial = Частично
drive-format-status-encrypted = Зашифрован
drive-format-status-truncated = Усечён
drive-format-status-corrupt = Повреждён
drive-format-status-empty = Пусто
drive-format-status-not-catalogued = Не каталогизирован
drive-format-status-failed = Ошибка метаданных
drive-format-category-archive = Архив
drive-format-category-document = Документ
drive-format-category-spreadsheet = Таблица
drive-format-category-presentation = Презентация
drive-format-category-image = Изображение
drive-format-category-audio = Аудио
drive-format-category-video = Видео
drive-format-category-code = Код
drive-format-category-data = Данные
drive-format-category-config = Конфигурация
drive-format-category-font = Шрифт
drive-format-category-email = Почта
drive-format-category-calendar = Календарь
drive-format-category-contact = Контакт
drive-format-category-disk-image = Образ диска
drive-format-category-installer = Установщик
drive-format-category-executable = Исполняемый файл
drive-format-category-database = База данных
drive-format-category-3d = 3D-модель
drive-format-category-cad = САПР
drive-format-category-text = Текст
drive-format-category-unknown = Неизвестно
drive-format-fact-format = Формат
drive-format-fact-category = Категория
drive-format-fact-mime = MIME-тип
drive-format-fact-extension = Расширение
drive-format-fact-size = Размер
drive-format-fact-sha256 = SHA-256
drive-format-fact-detection = Определение
drive-format-fact-confidence = Надёжность
drive-format-fact-spoofed = Несовпадение расширения
drive-format-fact-entry-count = Элементы
drive-format-fact-total-uncompressed = Размер без сжатия
drive-format-fact-total-compressed = Размер со сжатием
drive-format-fact-ratio = Коэффициент сжатия
drive-format-fact-encrypted = Зашифровано
drive-format-fact-original-name = Исходное имя
drive-format-fact-top-level-names = Элементы верхнего уровня
drive-format-fact-dimensions = Размеры
drive-format-fact-color-space = Цветовое пространство
drive-format-fact-depth = Глубина цвета
drive-format-fact-animated = Анимированный
drive-format-fact-pages = Страницы
drive-format-fact-sheets = Листы
drive-format-fact-slides = Слайды
drive-format-fact-title = Заголовок
drive-format-fact-author = Автор
drive-format-fact-duration = Длительность
drive-format-fact-codec = Кодек
drive-format-fact-sample-rate = Частота дискретизации
drive-format-fact-channels = Каналы
drive-format-fact-encoding = Кодировка
drive-format-fact-line-count = Строки
drive-format-fact-valid = Действителен
drive-format-fact-format-version = Версия формата
drive-format-fact-tables = Таблицы
drive-format-fact-family = Семейство
drive-format-fact-style = Стиль
drive-format-fact-architecture = Архитектура
drive-format-fact-bits = Разрядность
drive-format-fact-page-size = Размер страницы
drive-format-fact-triangles = Треугольники
drive-format-fact-vertices = Вершины
drive-format-fact-subject = Тема
drive-format-fact-from = От
drive-format-fact-date = Дата
drive-format-fact-modified = Изменено
drive-format-preview-of = Просмотр: { $name }
drive-format-fact-blocks = Блоки
drive-format-fact-stream-check = Проверка целостности
drive-format-fact-compression-level = Уровень сжатия
drive-format-fact-container = Контейнер
drive-format-fact-volume-id = ID тома
drive-format-fact-system-id = ID системы
drive-format-fact-volume-set-id = ID набора томов
drive-format-fact-publisher = Издатель
drive-format-fact-preparer = Подготовитель данных
drive-format-fact-application = Приложение
drive-format-fact-block-count = Количество блоков
drive-format-fact-block-size = Размер блока
drive-format-fact-volume-set-size = Размер набора томов
drive-format-fact-volume-sequence = Последовательность тома
drive-format-method-magic = Магические байты
drive-format-method-text-extension = Текст + расширение
drive-format-method-sniff = Анализ содержимого
drive-format-method-text = Текстовое содержимое
drive-format-method-extension = Только расширение
drive-format-method-none = Нет
drive-format-confidence-high = Высокая
drive-format-confidence-medium = Средняя
drive-format-confidence-low = Низкая
drive-format-value-yes = Да
drive-format-value-no = Нет

# #4740 — Drive MVP fixture, archive preview/compression and localized states
drive-add-starred = Добавить в избранное
drive-archive-compress-prompt = Имя архива:
drive-archive-compressed = Создано { $name }
drive-archive-compressed-col = Сжато
drive-archive-downloaded = Архив скачан
drive-archive-empty = Этот архив пуст.
drive-archive-loading = Загрузка архива...
drive-archive-name-col = Имя
drive-archive-preview-unavailable = Предпросмотр архива недоступен для этого расположения.
drive-archive-size-col = Размер
drive-archive-truncated = Показаны первые { $count } записей.
drive-archive-unreadable = Не удалось прочитать этот архив.
drive-ask-ai-action = Спросить ИИ
drive-back-to-files = Назад к файлам
drive-building-archive = Сборка архива...
drive-building-archive-for = Сборка архива для { $name }...
drive-cached-offline = Показаны кэшированные файлы (офлайн)
drive-clipboard-copied = Скопировано элементов: { $count }
drive-clipboard-cut = Вырезано элементов: { $count }
drive-clipboard-moved = Перемещено элементов: { $count }
drive-clipboard-paste-failed = Не удалось обработать элементов: { $count }; они сохранены для повтора
drive-comments-action = Комментарии
drive-confirm-title = Подтвердить
drive-copied-to-clipboard = Скопировано в буфер обмена
drive-copy-path = Копировать путь
drive-copy-path-failed = Не удалось скопировать путь: { $error }
drive-create-link = Создать ссылку
drive-cut = Вырезать
drive-cut-to-clipboard = Вырезано в буфер обмена
drive-delete-failed = Не удалось удалить: { $error }
drive-downloaded-name = Скачано { $name }
drive-duplicate-failed = Не удалось создать копию: { $error }
drive-duplicated-as = Создана копия "{ $name }"
drive-empty-folder-desc = Загрузите файлы или создайте новую папку, чтобы начать.
drive-empty-trash = Очистить корзину
drive-empty-trash-failed = Не удалось очистить корзину: { $error }
drive-export-failed = Ошибка экспорта: { $errors }
drive-folder-created = Папка "{ $name }" создана
drive-item-restored = Элемент восстановлен
drive-link-revoked = Ссылка отозвана
drive-moved-to-trash = Перемещено в корзину
drive-new-folder-prompt = Введите имя папки:
drive-open = Открыть
drive-open-failed = Не удалось открыть файл
drive-open-folder = Открыть папку
drive-paste-into-folder = Вставить в папку
drive-path-copied = Путь скопирован
drive-preview-action = Предпросмотр
drive-recent-empty-desc = Открытые или загруженные файлы появляются здесь из любого расположения Drive.
drive-remove-starred = Убрать из избранного
drive-rename-failed = Не удалось переименовать: { $error }
drive-rename-prompt = Введите новое имя:
drive-renamed-to = Переименовано в "{ $name }"
drive-restore-failed = Не удалось восстановить: { $error }
drive-revoke = Отозвать
drive-revoke-failed = Не удалось отозвать: { $error }
drive-root-requires-org = Для вкладки «Корень» нужен бакет организации (.gborg)
drive-search-found = Найдено результатов: { $count }
drive-search-hint = Поиск охватывает имена файлов и текст внутри текстовых файлов, PDF, DOCX и XLSX.
drive-search-no-matches = Нет совпадений для "{ $query }"
drive-select-download-first = Выберите файлы или папку для скачивания
drive-share-email-to-placeholder = name@example.com, other@example.com
drive-share-expires = Срок действия ссылки
drive-share-expiry-1 = Через 1 день
drive-share-expiry-30 = Через 30 дней
drive-share-expiry-7 = Через 7 дней
drive-share-expiry-never = Никогда (не рекомендуется)
drive-share-failed-generic = Не удалось поделиться папкой.
drive-share-folder = Поделиться папкой
drive-share-folder-title = Поделиться папкой "{ $name }"
drive-share-link-action = Поделиться ссылкой
drive-share-modal-title = Поделиться "{ $name }"
drive-share-optional-message = Необязательное сообщение
drive-share-reach-host = Любой, кто может открыть { $host }, сможет перейти по этой ссылке.
drive-share-reach-local = Эту ссылку можно открыть только на этом компьютере.
drive-share-recipient-placeholder = Email или имя пользователя
drive-share-send-email-heading = Отправить ссылку по email
drive-share-send-link = Отправить ссылку
drive-share-with-person = Поделиться с человеком
drive-shared-actions-heading = Действия
drive-shared-owner-heading = Владелец
drive-shared-path-heading = Путь
drive-shared-permissions-heading = Права
drive-sharing = Отправка…
drive-star-action = В избранное
drive-star-added = Добавлено в избранное
drive-star-failed = Не удалось изменить избранное: { $error }
drive-star-removed = Убрано из избранного
drive-storage-available = Доступно { $size }
drive-storage-of = { $used } из { $total }
drive-trash-confirm-file = Переместить "{ $name }" в корзину? Его можно восстановить в течение 30 дней.
drive-trash-confirm-many = Переместить элементов ({ $count }) в корзину? Их можно восстановить в течение 30 дней.
drive-trash-days-left = Осталось дней: { $count }
drive-trash-deleted = Удалено { $date }
drive-trash-emptied = Корзина очищена
drive-trash-folder-tag = (папка)
drive-trash-moved-summary = Перемещено в корзину: { $moved } из { $total }
drive-trash-purge-due = срок удаления истёк
drive-unstar-action = Убрать из избранного
drive-upload-failed-for = Не удалось загрузить { $name }: { $error }
drive-uploaded-name = Загружено { $name }
drive-uploading-pasted = Загрузка вставленных файлов: { $count }...

# #4740 — localized Drive error states
drive-error-generic = Что-то пошло не так. Попробуйте ещё раз.
drive-error-network = Не удалось связаться с сервером. Проверьте соединение.
drive-error-unauthorized = Чтобы получить доступ, войдите в систему.
drive-error-forbidden = У вас нет разрешения на это действие.
drive-error-not-found = Файл или папка не найдены.
drive-error-unavailable = Сервер временно занят. Повторите попытку чуть позже.
drive-error-server = На сервере произошла ошибка.
