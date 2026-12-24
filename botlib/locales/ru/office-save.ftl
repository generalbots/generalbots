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
office-save-fidelity-html = Точность: HTML-копия — без пакета Office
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
office-save-warning-html-only = Открытый файл Office не обновлён; изменена только копия в General Bots.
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
