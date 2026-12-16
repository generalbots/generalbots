# Импорт плана JSON (#3996) — проверка, подтверждение и отклонение.
plan-import-error-read = Не удалось прочитать этот файл. Выберите его снова.
plan-import-error-json = Файл не является корректным JSON. Выберите исправленный файл и повторите попытку.
plan-import-error-tasks = Файл плана должен содержать список задач. Выберите исправленный файл и повторите попытку.
plan-import-error-task = Задачу {index} нельзя импортировать: {reason}. Исправьте её и снова выберите файл.
plan-import-reason-shape = это не объект задачи
plan-import-reason-title = у неё нет названия
plan-import-reason-id = её идентификатор отсутствует или повторяется
plan-import-reason-dates = дата начала или окончания недействительна
plan-import-reason-range = дата окончания раньше даты начала
plan-import-reason-progress = прогресс не является числом от 0 до 100
plan-import-reason-status = статус не совпадает с колонкой доски
plan-import-reason-priority = приоритет неизвестен
plan-import-reason-lists = теги или зависимости не являются списками
plan-import-confirm = Импортировать {count} задач? Это заменит текущий план и его {current} задач. Отмена сохранит текущий план.
plan-import-confirm-title = Заменить текущий план?
plan-import-cancelled = Импорт отменён. Текущий план сохранён.
