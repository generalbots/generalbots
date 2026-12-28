# #4001 — Vision: повторно открыть многостраничное сканирование по ID задания

vision-scan-heading = Сканировать документ
vision-scan-subtitle = Повторно откройте многостраничное сканирование по ID задания, не загружая его снова.
vision-scan-choose = Сканировать документ
vision-scan-new = Новое сканирование…
vision-scan-new-hint = Снова загружает файл и запускает новое задание на сервере.
vision-scan-hint = PDF, PNG, JPEG, GIF, WEBP или TIFF до 32 МБ. Многостраничные сканирования выполняются на сервере; повторно откройте его по ID задания, не загружая файл снова.
vision-scan-reopen-label = Открыть задание по ID
vision-scan-reopen-placeholder = Вставьте ID задания
vision-scan-reopen = Открыть
vision-scan-retry-status = Повторить проверку статуса
vision-scan-recent-heading = Недавние задания с документами
vision-scan-status-queued = В очереди
vision-scan-status-running = Сканирование страниц
vision-scan-status-completed = Сканирование завершено
vision-scan-complete-with-failures = Завершено с ошибочными страницами
vision-scan-status-failed = Сканирование не удалось
vision-scan-status-expired = Больше недоступно
vision-scan-status-read-failed = Статус недоступен
vision-scan-status-unknown = Не записано
vision-scan-status-waiting = Ожидание задания
vision-scan-status-submitting = Отправка…
vision-scan-status-submit-failed = Отправка не удалась
vision-scan-status-submit-unknown = Отправка не подтверждена
vision-scan-status-invalid-id = Неверный ID задания
vision-scan-page-status-completed = Текстовый слой
vision-scan-page-status-ocr-completed = OCR
vision-scan-page-status-failed = Ошибка
vision-scan-output-text = Текст
vision-scan-output-markdown = Markdown
vision-scan-output-json = JSON
vision-scan-pages = {reported} из {total} страниц
vision-scan-pages-heading = Страницы
vision-scan-page = Страница {page}
vision-scan-page-blocks = {count} блок(ов)
vision-scan-failed-pages = Ошибочные страницы: {pages}
vision-scan-total-pages = {count} страниц(ы)
vision-scan-failed-count = {count} с ошибкой
vision-scan-no-outputs = Для этого задания пока не возвращены текст, Markdown или JSON.
vision-scan-copy = Копировать
vision-scan-copied = Скопировано в буфер обмена
vision-scan-copy-failed = Не удалось скопировать результат
vision-scan-job-id = Задание {id}
vision-scan-untitled = Документ
vision-scan-partial = Некоторые страницы не удались. Приведённые ниже результаты охватывают только успешные страницы; документ не является полным.
vision-scan-expired = Задание {id} больше недоступно.
vision-scan-expired-hint = Сервер хранит в памяти ограниченное число заданий с документами и удаляет их при перезапуске или заполнении очереди. Ничего не было обработано повторно автоматически; выберите Новое сканирование, чтобы снова загрузить документ.
vision-scan-read-failed = Не удалось прочитать статус задания. Новая отправка не выполнялась.
vision-scan-waiting-hint = Отправка всё ещё подтверждается. Эта страница продолжает проверять список заданий, не загружая файл снова.
vision-scan-submit-unknown-hint = Сеть прервалась до того, как сервер подтвердил задание. Возможно, оно всё ещё выполняется; Повторить проверку статуса проверит недавние задания, не загружая файл снова.
vision-scan-recent-failed = Не удалось загрузить недавние задания с документами.
vision-scan-empty = Сканирования документов не записаны.
vision-scan-file-type = Выберите PDF или изображение (PNG, JPEG, GIF, WEBP, TIFF).
vision-scan-file-size = Файл слишком большой (макс. 32 МБ).
vision-scan-file-read-failed = Не удалось прочитать файл.
vision-scan-reading = Чтение файла…
vision-scan-invalid-id = Неверный ID задания

# CI i18n remediation
vision-tab-barcodes = Read codes

# #4788 — Vision MVP: explicit unsupported modes and honest permission/error states
vision-mode-notice-unsupported = Распознавание в этом режиме пока недоступно на этом сервере. Загрузите изображение, чтобы сохранить проверяемые факты и явный результат о неподдержке.
vision-analysis-sign-in = Войдите, чтобы анализировать изображения.
vision-analysis-forbidden = У вас нет прав на анализ изображений.
vision-analysis-invalid-image = Сервер не смог прочитать этот файл как поддерживаемое изображение.
vision-analysis-rate-limited = Слишком много запросов. Подождите немного и повторите попытку.
vision-history-sign-in = Войдите, чтобы просмотреть историю анализа.
vision-history-forbidden = У вас нет прав на просмотр этой истории анализа.
vision-review-sign-in = Войдите, чтобы повторно открыть этот анализ.
vision-review-forbidden = У вас нет прав на повторное открытие этого анализа.
vision-review-not-found = Этот запуск анализа больше недоступен.
vision-review-load-failed = Не удалось повторно открыть этот анализ. Проверьте подключение и повторите попытку.

# Barcode list labels (#4788)
vision-barcode-list-label = Обнаруженные коды
vision-barcode-empty = В изображении не найден штрихкод
