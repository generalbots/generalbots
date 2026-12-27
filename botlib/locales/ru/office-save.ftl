# =============================================================================
# General Bots — ru — Результат сохранения/экспорта в офисном пакете (#3270)
# Заполнители ({path}, {count}, {reason}, {code}, {fidelity}) сохраняются.
# =============================================================================

office-save-title-saved = Сохранено
office-save-title-degraded = Сохранено с предупреждением
office-save-title-failed = Не удалось сохранить
office-save-title-exported = Экспортировано
office-save-title-export-degraded = Экспортировано с предупреждением

office-save-target-in-place = Записано в сам файл: {path}
office-save-target-copy = Записано как копия: {path} (открытый файл не изменён)
office-save-target-model-only = Сохранено только в General Bots — у этого элемента нет файла в Drive для обновления.
office-save-target-unknown = Сервер не сообщил, какой файл был записан.
office-save-export-file = Файл: {path}

office-save-fidelity-preserved = Точность: сохранена — исходный пакет оставлен без изменений
office-save-fidelity-regenerated = Точность: пересоздана — пакет собран заново из модели редактора
office-save-fidelity-regenerated-theme = Точность: пересоздана — пакет собран заново, исходная тема сохранена
office-save-fidelity-in-place = Точность: в самом файле — открытый файл был изменён
office-save-fidelity-model-only = Точность: только модель редактора
office-save-fidelity-not-written = Точность: не записано в Drive
office-save-fidelity-unknown = Точность: {fidelity}

office-save-reason = Причина: {reason}
office-save-reason-structural-change = изменилась структура слайдов
office-save-reason-text-patch-failed = не удалось изменить исходный пакет
office-save-reason-source-unreadable = не удалось прочитать исходный пакет
office-save-reason-no-source-package = исходный пакет не был сохранён
office-save-reason-write-failed = не удалось записать файл в Drive
office-save-reason-export-failed = не удалось создать экспорт
office-save-reason-bucket-not-writable = исходный бакет недоступен для записи
office-save-reason-no-snapshot = исходная книга не была сохранена
office-save-reason-non-ooxml-source = исходный файл не является пакетом OOXML

office-save-cells-preserved = Ячеек сохранено байт-в-байт: {count}
office-save-cells-reemitted = Ячеек записано заново: {count}

office-save-warning-degraded = Часть исходного форматирования может быть потеряна.
office-save-warning-not-written = Содержимое редактора сохранено, но файл в Drive не обновлён.
office-save-warning-rich-text-flattened = Форматированный текст был приведён к простому тексту.
office-save-warning-formula-structure-lost = Общая/матричная структура формулы потеряна.
office-save-warning-worksheet-not-patched = Часть листа не была изменена; её ячейки могут не совпадать с редактором.
# #3301 — a refused write-back: the untouched file, the reason and the
# change that could not be preserved.
office-save-target-untouched = Открытый файл не был изменён: {path}
office-save-reason-doc-save-fidelity-refused = не удалось перезаписать файл без потери форматирования
office-save-reason-package-not-refreshed = не удалось обновить сохранённый пакет Word
office-save-reason-not-representable = Docs может перезаписывать только файлы .docx и .html
office-save-reason-regenerate-failed = не удалось восстановить документ из текста
office-save-patch-not-preserved = Изменения, которые не удалось сохранить:
office-save-patch-paragraph-count-drift = В файле {source} абзац(ев), в редакторе {model}: сопоставление по позиции повредит файл.
office-save-patch-unpatchable-paragraph = В абзаце {paragraph} нет текста, который можно перезаписать без разрушения форматирования.
office-save-patch-package-unreadable = Не удалось прочитать сохранённый пакет ({detail}).
office-save-patch-table-style-change = Таблица {table} изменила стиль или форматирование; безопасно записать это обратно нельзя.
office-save-patch-table-structure-change = Таблица {table} изменила строки, столбцы, объединения или ячейки (включая пустые строки); безопасно записать это обратно нельзя.
office-save-patch-docx-source-read-failed = Не удалось прочитать сохранённый пакет Word ({detail}).
office-save-patch-docx-source-missing = Сохранённый пакет Word отсутствует ({detail}).
office-save-patch-docx-preservation-conflict = Изменение отсоединило бы защищённое содержимое, поэтому сохранённый пакет Word не был изменён ({detail}).
office-save-rebuild-copy-action = Сохранить пересобранную копию
office-save-rebuild-copy-detail = Открытый файл в Drive будет пересобран из текста редактора; неподдерживаемое форматирование таблиц не сохранится.
office-save-warning-unknown = Предупреждение: {code}
office-save-more-warnings = и ещё {count} предупреждений

office-save-dismiss = Закрыть уведомление о сохранении
office-save-no-report = Сервер не сообщил результат сохранения.

office-save-classification-export = Классификация: {label}
office-save-classification-downgrade = Классификация: {label} — водяной знак не применён к этому экспорту.
office-save-reason-source-conflict = открытый файл изменился на Drive после открытия
# #4690/#4691/#4693 — Sheets typed refusal reasons, next steps and localized failure.
office-save-reason-write-denied = открытый файл доступен только для чтения или не может быть перезаписан этой учётной записью
office-save-reason-derived-reference = книгу не удалось безопасно перезаписать: изменённая формула ссылается на производную или неотслеживаемую ссылку (определённое имя, структурированная таблица, диапазон разлива/массива, цикл, внешняя книга или отсутствующий лист)
office-save-reason-untraceable-reference = определённое имя или ссылку на структурированную таблицу нельзя отследить офлайн
office-save-reason-link-revoke-failed = общие ссылки файла не удалось отозвать перед обновлением
office-save-reason-storage-unavailable = хранилище книги временно недоступно
office-save-reason-access-denied = у этой учётной записи нет разрешения на это действие
office-save-reason-not-found = книга не найдена
office-save-reason-preview-incomplete = книга всё ещё является предпросмотром первого окна и загружена не полностью
office-save-reason-resource-limit = запрос превышает ограничение памяти, размера или диапазона таблицы
office-save-reason-server-busy = сервер занят другим экспортом Office
office-save-reason-destination-exists = пункт назначения копии уже существует
office-save-reason-destination-mismatch = пункт назначения копии не является каноническим соседним путём
office-save-reason-destination-unsafe = пункт назначения копии не является безопасным соседним путём
office-save-reason-copy-unavailable = Сохранение копии недоступно для этого состояния книги
office-save-reason-copy-invalid = созданная копия не является допустимой книгой OOXML
office-save-reason-worksheet-protected = лист или диапазон защищён от этого изменения
office-save-reason-calculation-not-checked = актуальность расчёта не проверена для сохранённой книги
office-save-failure-keeps-edits = Файл Drive не обновлён; ваши правки остаются в рабочей модели.
office-save-next-step = Следующий шаг: {step}
office-save-next-step-write-denied = Используйте «Сохранить копию», чтобы записать соседнюю книгу, или попросите владельца предоставить право редактирования.
office-save-next-step-derived-reference = Удалите или упростите проблемную формулу или ссылку и повторите попытку; ваши правки остаются в рабочей модели.
office-save-next-step-link-revoke-failed = Повторите сохранение; если оно продолжает сбоить, попросите администратора проверить общие ссылки файла.
office-save-next-step-source-conflict = Перезагрузите последний файл из Drive или используйте «Сохранить копию» перед повторным сохранением; ваши правки остаются в рабочей модели.
office-save-next-step-write-failed = Дождитесь автоматической повторной попытки или сохраните снова после восстановления соединения; ваши правки остаются в рабочей модели.
office-save-next-step-storage-unavailable = Повторите после восстановления соединения; ваши правки остаются в рабочей модели.
office-save-next-step-access-denied = Попросите владельца книги предоставить право редактирования или войдите под нужной учётной записью и повторите попытку.
office-save-next-step-not-found = Перезагрузите список книг или сохраните книгу снова перед повторной попыткой.
office-save-next-step-preview-incomplete = Дождитесь полной загрузки книги, затем сохраните её снова.
office-save-next-step-resource-limit = Уменьшите размер книги, число ячеек или запрошенный диапазон и повторите попытку.
office-save-next-step-server-busy = Подождите несколько секунд и повторите попытку; ваши правки остаются в рабочей модели.
office-save-next-step-destination-exists = Выберите другой пункт назначения или удалите существующий файл и повторите попытку.
office-save-next-step-destination-mismatch = Используйте канонический соседний путь .gbsheet.xlsx, предложенный в состоянии сохранения.
office-save-next-step-destination-unsafe = Используйте канонический соседний путь .gbsheet.xlsx, предложенный в состоянии сохранения.
office-save-next-step-copy-unavailable = Сохраните книгу снова и используйте действие копирования, предложенное после отказа из-за режима только для чтения.
office-save-next-step-copy-invalid = Повторите копирование; если оно продолжает сбоить, упростите книгу или обратитесь в поддержку.
office-save-next-step-worksheet-protected = Разблокируйте защищённый лист или диапазон в учётной записи владельца и повторите попытку.
office-save-next-step-generic = Проверьте ошибку, при необходимости перезагрузите последнюю версию и повторите попытку; ваши правки остаются в рабочей модели.
# #4721 Q05 — localized release-gate refusal reasons and explicit next steps.
office-save-reason-release-rollback = новый модуль записи Rust Office остановлен переключателем отката релиза
office-save-reason-release-config-invalid = конфигурация релиза Office недействительна, и новые записи Rust отклоняются в закрытом режиме
office-save-reason-release-feature-disabled = переключатель функции Rust Office для этой операции не включён
office-save-reason-release-tenant-not-opted-in = это рабочее пространство не подключено к новому модулю записи Rust Office
office-save-reason-release-shadow-read-only = теневой режим сравнивает вывод только для чтения и не может сохранять изменения
office-save-reason-release-capability-unavailable = эта новая запись Rust Office недоступна для выбранного формата или операции
office-save-reason-mpp-native-write-disabled = нативная запись Microsoft Project (.mpp) отключена
office-save-next-step-release-rollback = Ваше изменение сохранено. Используйте существующий маршрут сохранения или попросите администратора снова включить новый модуль записи; автоматически он не повторяется.
office-save-next-step-release-config-invalid = Ваше изменение сохранено. Попросите администратора исправить конфигурацию релиза; новый модуль записи не использовался.
office-save-next-step-release-feature-disabled = Ваше изменение сохранено. Используйте существующий маршрут сохранения или попросите администратора включить функцию для тестовых рабочих пространств.
office-save-next-step-release-tenant-not-opted-in = Ваше изменение сохранено. Используйте существующий маршрут сохранения или попросите администратора подключить это тестовое пространство.
office-save-next-step-release-shadow-read-only = Ваше изменение сохранено. Используйте существующий маршрут сохранения; теневой режим никогда не записывает.
office-save-next-step-release-capability-unavailable = Ваше изменение сохранено. Используйте существующий маршрут сохранения; отклонённый новый модуль записи автоматически не повторяется.
office-save-next-step-mpp-native-write-disabled = Экспортируйте Microsoft Project XML; ваше изменение сохранено, и файл .mpp не был записан.
office-save-reason-block-patch-invalid = компактное блочное изменение не соответствует сохранённой ревизии документа
office-save-next-step-block-patch-invalid = Перезагрузите последнюю ревизию и повторите изменение; локальные правки остаются в редакторе.
office-save-reason-timing-change = изменена временная диаграмма анимаций и переходов
