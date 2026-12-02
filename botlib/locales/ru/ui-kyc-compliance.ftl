# =============================================================================
# General Bots — ru — KYC & compliance review (#3080)
#
# One catalogue for the CRM contact KYC panel and the KYC app decision gate:
# risk score and its reasons, the reviewable documents, the explicit
# confirmation a decision needs, and the score column of Compliance Checks.
# =============================================================================

# -----------------------------------------------------------------------------
# Risk score and reasons
# -----------------------------------------------------------------------------

crm-kyc-heading = KYC и комплаенс
crm-kyc-risk-score = Оценка риска
crm-kyc-risk-low = Низкий
crm-kyc-risk-medium = Средний
crm-kyc-risk-high = Высокий
crm-kyc-reasons = Причины
crm-kyc-no-reasons = Сигналов риска нет
crm-kyc-reason-missing-legal-name = Не указано юридическое имя
crm-kyc-reason-missing-tax-id = Не указан налоговый номер
crm-kyc-reason-no-documents = Документ, удостоверяющий личность, не загружен
crm-kyc-reason-pending-documents = Документы ожидают проверки
crm-kyc-reason-under-review = Дело на рассмотрении
crm-kyc-reason-previous-rejection = Предыдущее дело было отклонено
crm-kyc-reason-stored-score = Сохранённая оценка повысила балл
crm-kyc-reason-unknown = Сигнал риска

# -----------------------------------------------------------------------------
# Customer facts and documents
# -----------------------------------------------------------------------------
crm-kyc-legal-name = Юридическое имя
crm-kyc-tax-id = Налоговый номер
crm-kyc-documents = Документы
crm-kyc-no-documents = Документ, удостоверяющий личность, не загружен
crm-kyc-cases = Проверки
crm-kyc-empty = Для этого контакта пока нет дела KYC
crm-kyc-request = Запросить проверку личности
crm-kyc-request-document = Ссылка на документ (необязательно)
crm-kyc-attach-image = Прикрепить изображение документа
crm-kyc-upload-hint = Изображение сохраняется в Drive бота и связывается с этим контактом.
crm-kyc-open-document = Открыть файл
crm-kyc-open-failed = Не удалось открыть файл.
crm-kyc-upload-failed = Не удалось загрузить изображение.
crm-kyc-reviewer-unknown = Проверяющий

# -----------------------------------------------------------------------------
# Decision and confirmation gate
# -----------------------------------------------------------------------------
crm-kyc-approve = Одобрить
crm-kyc-reject = Отклонить
crm-kyc-decided-by = Решение принял
crm-kyc-decision-history = История решений
crm-kyc-confirmation-note = Решение требует явного подтверждения и записывается в журнал аудита.
crm-kyc-confirm-approve = Одобрить это дело KYC? Решение будет записано в историю клиента.
crm-kyc-reason-prompt = Причина отклонения этого дела KYC:
crm-kyc-reason-required = Для отклонения нужна причина.
crm-kyc-approved = Пользователь одобрен
crm-kyc-rejected = Пользователь отклонён
crm-kyc-request-failed = Не удалось запросить проверку.
crm-kyc-decision-failed = Не удалось записать решение.
crm-kyc-loading = Загрузка данных KYC…
crm-kyc-unavailable = Данные KYC недоступны

# -----------------------------------------------------------------------------
# Compliance Checks score column
# -----------------------------------------------------------------------------
compliance-col-score = Оценка
