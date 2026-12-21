# =============================================================================
# General Bots — ru — KYC & compliance review (#3080)
#
# One catalogue for the XRM contact KYC panel and the KYC app decision gate:
# risk score and its reasons, the reviewable documents, the explicit
# confirmation a decision needs, and the score column of Compliance Checks.
# =============================================================================

# -----------------------------------------------------------------------------
# Risk score and reasons
# -----------------------------------------------------------------------------

xrm-kyc-heading = KYC и комплаенс
xrm-kyc-risk-score = Оценка риска
xrm-kyc-risk-low = Низкий
xrm-kyc-risk-medium = Средний
xrm-kyc-risk-high = Высокий
xrm-kyc-reasons = Причины
xrm-kyc-no-reasons = Сигналов риска нет
xrm-kyc-reason-missing-legal-name = Не указано юридическое имя
xrm-kyc-reason-missing-tax-id = Не указан налоговый номер
xrm-kyc-reason-no-documents = Документ, удостоверяющий личность, не загружен
xrm-kyc-reason-pending-documents = Документы ожидают проверки
xrm-kyc-reason-under-review = Дело на рассмотрении
xrm-kyc-reason-previous-rejection = Предыдущее дело было отклонено
xrm-kyc-reason-stored-score = Сохранённая оценка повысила балл
xrm-kyc-reason-stored-risk-score = Сохранённая оценка повысила балл
xrm-kyc-reason-unknown = Сигнал риска

# -----------------------------------------------------------------------------
# Customer facts and documents
# -----------------------------------------------------------------------------
xrm-kyc-legal-name = Юридическое имя
xrm-kyc-tax-id = Налоговый номер
xrm-kyc-documents = Документы
xrm-kyc-no-documents = Документ, удостоверяющий личность, не загружен
xrm-kyc-cases = Проверки
xrm-kyc-empty = Для этого контакта пока нет дела KYC
xrm-kyc-request = Запросить проверку личности
xrm-kyc-request-document = Ссылка на документ (необязательно)
xrm-kyc-attach-image = Прикрепить изображение документа
xrm-kyc-upload-hint = Изображение сохраняется в Drive бота и связывается с этим контактом.
xrm-kyc-open-document = Открыть файл
xrm-kyc-open-failed = Не удалось открыть файл.
xrm-kyc-upload-failed = Не удалось загрузить изображение.
xrm-kyc-reviewer-unknown = Проверяющий

# -----------------------------------------------------------------------------
# Decision and confirmation gate
# -----------------------------------------------------------------------------
xrm-kyc-approve = Одобрить
xrm-kyc-reject = Отклонить
xrm-kyc-decided-by = Решение принял
xrm-kyc-decision-history = История решений
xrm-kyc-confirmation-note = Решение требует явного подтверждения и записывается в журнал аудита.
xrm-kyc-confirm-approve = Одобрить это дело KYC? Решение будет записано в историю клиента.
xrm-kyc-reason-prompt = Причина отклонения этого дела KYC:
xrm-kyc-reason-required = Для отклонения нужна причина.
xrm-kyc-approved = Пользователь одобрен
xrm-kyc-rejected = Пользователь отклонён
xrm-kyc-request-failed = Не удалось запросить проверку.
xrm-kyc-decision-failed = Не удалось записать решение.
xrm-kyc-loading = Загрузка данных KYC…
xrm-kyc-unavailable = Данные KYC недоступны

# -----------------------------------------------------------------------------
# Compliance Checks score column
# -----------------------------------------------------------------------------
compliance-col-score = Оценка
xrm-kyc-history = История решений
xrm-kyc-history-empty = По этому делу решения не зафиксированы.
