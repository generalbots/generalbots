# General Bots — en — Chat turn indicator (#2098)
# One .ftl per feature; keys are identical across all ten locales.

status-sending = Отправляю...
status-slow = Поставщик медленный... все еще ждёт.
chat-slow-hint = Модель медленно отвечает — вы можете остановиться и попробовать снова.

# Engine status, external-send confirmation and author heading (#3257)
chat-engine-status-label = Модель и назначение
chat-engine-on-this-computer = на этом компьютере
chat-engine-on-your-network = в вашей сети
chat-engine-network-with-host = в вашей сети ({ $host })
chat-engine-external = внешний
chat-engine-external-with-host = внешний: { $host }
chat-external-confirm-title = Подтверждение
chat-external-confirm-body = Вы выбрали { $model }. Всё, что вы напишете и прикрепите, будет отправлено на { $host } за пределы этого компьютера. Продолжить?
chat-external-confirm-denied = Вы уже отклоняли этот хост. Продолжайте, только если действительно хотите.
chat-external-confirm-cancel = Отмена
chat-external-confirm-stay-local = Остаться на локальной модели
chat-external-confirm-continue = Продолжить
chat-author-you = Вы
chat-author-assistant = Ассистент

# Usage and limits drawer + composer Fast toggle (#3258)
# Same keys in all ten locales; values read from /api/llm/limits only.
chat-usage-trigger = Показать использование и лимиты
chat-usage-fast = Быстро
chat-usage-fast-title = Быстрее и короче ответы. Увеличивает расход.
chat-usage-title = Использование и лимиты
chat-usage-close = Закрыть
chat-usage-limits = Лимиты
chat-usage-current = Используется
chat-usage-no-model = Нет активной модели
chat-usage-refresh = Обновить
chat-usage-refreshing = Обновление…
chat-usage-refresh-failed = Не удалось обновить сейчас.
chat-usage-checked-at = Обновлено в { $time }
chat-usage-loading = Чтение лимитов…
chat-usage-unavailable = Использование и лимиты сейчас недоступны.
chat-usage-empty = Этот сервер не сообщает лимиты движков.
chat-usage-no-bars = Этот движок не сообщает ни лимиты, ни срок обновления. Уточните у поставщика.
chat-usage-local-open = Нет квоты и нет затрат. Предел — память этого компьютера.
chat-usage-local-hw = { $device } · { $vram } ГБ видеопамяти
chat-usage-unlimited = Без квоты
chat-usage-provenance = Как это получено: { $parts }
chat-usage-seen = замечено { $when }
chat-usage-refresh-note = Сейчас прочитать не удалось; показано последнее известное значение.
chat-usage-adjust = Настроить лимиты в Настройках
chat-usage-reset-unknown = Обновление не указано
chat-usage-value-left-of = осталось { $remaining } из { $limit }
chat-usage-value-left = осталось { $remaining }
chat-usage-value-limit = лимит { $limit }
chat-usage-reset-midnight = обновляется в полночь
chat-usage-reset-at = обновляется в { $time }
chat-usage-reset-on = обновляется { $when }
chat-usage-window-5h = Окно 5 часов
chat-usage-window-weekly = Недельный лимит
chat-usage-window-requests = Запросы
chat-usage-window-tokens = Токены
chat-usage-window-input = Входные токены
chat-usage-window-output = Выходные токены
chat-usage-window-daily = Дневной лимит
chat-usage-window-weekly-opus = Недельный лимит · Opus
chat-usage-window-weekly-sonnet = Недельный лимит · Sonnet
chat-usage-window-plan = Квота тарифа
chat-usage-status-within = В пределах лимита
chat-usage-status-warning = Близко к лимиту
chat-usage-status-rejected = Квота исчерпана
chat-usage-how-live = прочитано из сервиса при обновлении
chat-usage-how-answer = сообщается с каждым ответом
chat-usage-how-none = сообщает только когда квота исчерпана
chat-usage-source-session = сессия агента
chat-usage-source-service = прочитано из сервиса
chat-usage-source-turn = последний ответ агента
chat-usage-source-headers = ответ поставщика
chat-usage-silent-codex = Codex ещё не сообщил квоту. Нажмите Обновить или отправьте сообщение через Codex.
chat-usage-silent-claude = Claude Code сообщает квоту с каждым ответом и ещё не отвечал с момента запуска сервера. Её также видно на claude.ai в разделе Настройки › Использование.
chat-usage-silent-antigravity = Antigravity не сообщает лимиты здесь. Проверьте квоту в самом Antigravity с тем же аккаунтом Google.
chat-usage-silent-plan = Тариф сообщает лимиты с каждым ответом, но с момента запуска сервера ответов не было.
chat-usage-silent-api-key = Этот поставщик ещё не прислал лимиты. Они приходят с каждым ответом, если поставщик их сообщает.
