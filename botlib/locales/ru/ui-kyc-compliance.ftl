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

# -----------------------------------------------------------------------------
# KYC MVP flows: create case, review documents, signatures and certificates (#4749)
# -----------------------------------------------------------------------------
kyc-mvp-total = Всего
kyc-mvp-new-verification = Новая проверка
kyc-mvp-create-verification-title = Новый запрос проверки
kyc-mvp-legal-name = Юридическое имя
kyc-mvp-tax-id = Налоговый ID
kyc-mvp-email = Эл. почта
kyc-mvp-workflow-name = Название процесса
kyc-mvp-document-type = Тип документа
kyc-mvp-document-number = Номер документа
kyc-mvp-document-name = Название документа
kyc-mvp-document-expiry = Срок действия
kyc-mvp-document-image = Путь к доказательству
kyc-mvp-document-status = Статус документа
kyc-mvp-doc-none = Документа пока нет
kyc-mvp-doc-passport = Паспорт
kyc-mvp-doc-national-id = Национальный ID
kyc-mvp-doc-drivers-license = Водительские права
kyc-mvp-doc-proof-of-address = Подтверждение адреса
kyc-mvp-doc-selfie = Селфи
kyc-mvp-doc-business-registration = Регистрация бизнеса
kyc-mvp-doc-tax-id = Налоговый документ
kyc-mvp-doc-other = Другое
kyc-mvp-doc-contract = Договор
kyc-mvp-doc-status-pending = Ожидает
kyc-mvp-doc-status-verified = Проверен
kyc-mvp-doc-status-missing = Отсутствует
kyc-mvp-doc-status-expired = Просрочен
kyc-mvp-create = Создать
kyc-mvp-legal-name-required = Требуется юридическое имя.
kyc-mvp-required-fields = Юридическое имя и номер документа обязательны при прикреплении документа.
kyc-mvp-created = Запрос проверки создан.
kyc-mvp-create-failed = Не удалось создать запрос проверки.
kyc-mvp-add-document = Добавить документ
kyc-mvp-add-document-title = Добавить документ проверки
kyc-mvp-document-number-required = Требуется номер документа.
kyc-mvp-document-added = Документ добавлен.
kyc-mvp-document-failed = Не удалось добавить документ.
kyc-mvp-flag = Отметить
kyc-mvp-flag-prompt = Причина отметки этого дела:
kyc-mvp-flag-reason-required = Для отметки требуется причина.
kyc-mvp-flagged = Дело отмечено для проверки.
kyc-mvp-flag-failed = Не удалось отметить дело.
kyc-mvp-flagged-badge = Отмечено
kyc-mvp-flag-reason = Причина отметки
kyc-mvp-liveness-score = Оценка liveness
kyc-mvp-no-documents = Документов нет
kyc-mvp-expires = Истекает
kyc-mvp-open-evidence = Открыть доказательство
kyc-mvp-new-signature = Новый запрос подписи
kyc-mvp-create-signature-title = Новый запрос подписи
kyc-mvp-signer-name = Имя подписанта
kyc-mvp-signer-email = Эл. почта подписанта
kyc-mvp-signer-required = Требуется имя подписанта.
kyc-mvp-signature-created = Запрос подписи создан.
kyc-mvp-signature-create-failed = Не удалось создать запрос подписи.
kyc-mvp-sign = Подписать
kyc-mvp-status-pending = Ожидает
kyc-mvp-status-signed = Подписано
kyc-mvp-status-declined = Отклонено
kyc-mvp-status-valid = Действует
kyc-mvp-status-revoked = Отозвано
kyc-mvp-status-expired = Просрочено
kyc-mvp-status-rejected = Отклонено
kyc-mvp-status-failed = Ошибка
kyc-mvp-status-active = Активно
kyc-mvp-issue-certificate = Выпустить сертификат
kyc-mvp-issue-certificate-title = Выпустить сертификат
kyc-mvp-subject = Субъект
kyc-mvp-issuer = Издатель
kyc-mvp-serial = Серийный номер
kyc-mvp-issued = Выдан
kyc-mvp-valid-until = Действует до
kyc-mvp-validity-days = Срок действия (дней)
kyc-mvp-days-30 = 30 дней
kyc-mvp-days-90 = 90 дней
kyc-mvp-days-180 = 180 дней
kyc-mvp-days-365 = 365 дней
kyc-mvp-subject-required = Требуется субъект.
kyc-mvp-certificate-issued = Сертификат выпущен.
kyc-mvp-certificate-failed = Не удалось выпустить сертификат.
kyc-mvp-verify = Проверить
kyc-mvp-verify-valid = Сертификат действителен.
kyc-mvp-verify-invalid = Сертификат недействителен: {reason}
kyc-mvp-verify-failed = Не удалось проверить сертификат.
kyc-mvp-revoke = Отозвать
kyc-mvp-revoke-confirm = Отозвать этот сертификат? Он больше не будет считаться действительным.
kyc-mvp-revoked = Сертификат отозван.
kyc-mvp-revoke-failed = Не удалось отозвать сертификат.
kyc-mvp-certificate-renewed = Сертификат продлён.
kyc-mvp-certificate-renew-failed = Не удалось продлить сертификат.
kyc-mvp-reason-expired = просрочен
kyc-mvp-reason-revoked = отозван
kyc-mvp-reason-invalid = недействителен
