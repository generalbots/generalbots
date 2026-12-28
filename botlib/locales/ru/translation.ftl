# =============================================================================
# General Bots — ru — пространство перевода (#3096)
#
# English is the source of truth: botlib/locales/en/translation.ftl owns the
# keys; this file only translates them, never invents one.
# =============================================================================

# -----------------------------------------------------------------------------
# Структура
# -----------------------------------------------------------------------------
translation-title = Перевод
translation-subtitle = Переведите документ, проверьте каждый фрагмент и утвердите версию.
translation-refresh = Обновить
translation-new-draft = Новый черновик
translation-review = Проверка
translation-drafts = Черновики
translation-drafts-empty = Черновиков пока нет.
translation-segments = Фрагменты
translation-segments-empty = В этом черновике нет фрагментов.
translation-segments-count = Фрагментов: { $count }
translation-review-empty = Создайте черновик или выберите его из списка.
translation-versions = Версии
translation-versions-empty = Утверждённых версий пока нет.
translation-export-empty = Пока нечего экспортировать.

# -----------------------------------------------------------------------------
# Панель ввода
# -----------------------------------------------------------------------------
translation-field-title = Название
translation-field-title-placeholder = Черновик без названия
translation-field-source = Исходный текст
translation-field-source-placeholder = Вставьте текст для перевода
translation-field-source-language = Исходный язык
translation-field-target-language = Целевой язык
translation-field-strategy = Стратегия
translation-field-mode = Режим
translation-field-glossaries = Глоссарии
translation-field-glossary-name = Название глоссария
translation-field-glossary-terms = Термины
translation-field-glossary-terms-placeholder = Один термин в строке: исходный = целевой
translation-mode-fast = Быстрый
translation-mode-faithful = Точный
translation-mode-hint = Быстрый переводит за один проход. Точный применяет глоссарий к каждому фрагменту.
translation-glossary-new = Добавить терминологию
translation-glossary-none = Глоссариев пока нет.
translation-glossary-required = Точному режиму нужен глоссарий или хотя бы один термин.
translation-glossary-skipped = Пропущено строк: { $count }
translation-source-lang-auto = Определять автоматически

# -----------------------------------------------------------------------------
# Действия
# -----------------------------------------------------------------------------
translation-action-detect = Определить язык
translation-action-start = Создать черновик
translation-action-translate = Перевести
translation-action-cancel = Отменить запуск
translation-action-approve = Утвердить версию
translation-action-save = Сохранить
translation-action-restore = Восстановить
translation-action-create-glossary = Сохранить глоссарий
translation-action-export-csv = Экспорт в CSV
translation-action-export-text = Экспорт текста

# -----------------------------------------------------------------------------
# Проверка
# -----------------------------------------------------------------------------
translation-col-position = Позиция
translation-col-source = Исходный
translation-col-target = Целевой
translation-col-status = Состояние
translation-detected = Определено: { $language } ({ $confidence }%)
translation-detected-none = Язык ещё не определён.
translation-approve-note = Примечание к утверждению
translation-approve-note-placeholder = Что изменилось, для журнала
translation-meta-pair = { $source } на { $target }
translation-meta-version = Версия { $version }
translation-meta-cost = Стоимость: { $cost } { $unit }
translation-unit-usd = USD

# -----------------------------------------------------------------------------
# Бюджет
# -----------------------------------------------------------------------------
translation-budget-unlimited = Бюджет: не ограничен
translation-budget-left = Остаток бюджета: { $amount }
translation-budget-reached = Бюджет исчерпан

# -----------------------------------------------------------------------------
# Состояния фрагментов и запусков
# -----------------------------------------------------------------------------
translation-status-pending = В ожидании
translation-status-translated = Переведено
translation-status-edited = Изменено
translation-status-draft = Черновик
translation-status-approved = Утверждено
translation-run-queued = В очереди
translation-run-running = Выполняется
translation-run-done = Готово
translation-run-failed = Ошибка
translation-run-cancelled = Отменено

# -----------------------------------------------------------------------------
# Уведомления и отказы
# -----------------------------------------------------------------------------
translation-notice-started = Черновик создан.
translation-notice-translating = Идёт перевод. Каждый фрагмент появляется сразу после готовности.
translation-notice-translated = Перевод завершён.
translation-notice-approved = Версия утверждена.
translation-notice-restored = Версия восстановлена.
translation-notice-saved = Фрагмент сохранён.
translation-notice-glossary = Глоссарий сохранён.
translation-empty-source = Сначала вставьте текст для перевода.
translation-empty-glossary = Из этого текста не удалось прочитать ни одной пары терминов.
translation-error-generic = Не удалось выполнить этот запрос.
translation-error-access-denied = У вас нет доступа к этому рабочему пространству перевода.
translation-error-no-provider = Для этого бота не настроен поставщик перевода.
translation-error-budget = Бюджет перевода для этого запуска исчерпан.
translation-error-nothing-pending = Все фрагменты этого черновика уже переведены.

# -----------------------------------------------------------------------------
# Проверка глоссария (#3544)
# -----------------------------------------------------------------------------
translation-glossary-differences = Расхождения с глоссарием
translation-glossary-difference = { $source } должно быть { $target }
translation-action-resolve = Применить термин
translation-notice-resolved = Термин глоссария применён.
translation-error-difference = Это расхождение с глоссарием больше не актуально.

# ---------------------------------------------------------------------------
# #3533-#3547 utility app interaction improvements
# ---------------------------------------------------------------------------
translation-next-unreviewed = Следующий непроверенный
translation-direction = { $source } → { $target }
translation-estimate-done = Платных операций не ожидается.
translation-estimate-usage = Ожидаемый расход: ~{ $tokens } токенов на { $count } сегмент(ов)
translation-review-complete = Проверка завершена. Непроверенных фрагментов не осталось.
translation-review-wrap = Достигнут конец проверки. Возврат к первому непроверенному фрагменту.
