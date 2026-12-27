timeclock-overtime-request = 残業を申請
timeclock-reason = 理由
timeclock-employee = 従業員
timeclock-requested = 残業申請を送信しました。
timeclock-send-failed = 申請を送信できませんでした。
timeclock-network-error = ネットワークエラーです。もう一度お試しください。
timeclock-refresh = 更新
timeclock-team = チーム
timeclock-reports = レポート
timeclock-timezone = タイムゾーン
timeclock-service-unavailable = サービスを利用できません
timeclock-title = 電子タイムレコーダー
timeclock-tab-records = 記録
timeclock-tab-overtime = 残業
timeclock-tab-justifications = 理由
timeclock-tab-schedule = シフト
timeclock-tab-holidays = 祝日
timeclock-tab-audit = 監査
timeclock-date = 日付
timeclock-hours = 時間
timeclock-loading-panel = ダッシュボードを読み込み中…

# semantic i18n key (#2542)
timeclock-employee-placeholder = 従業員UUID
timeclock-employee-selection-invalid = 従業員を選択するか、有効な従業員 ID を入力してください。

# -----------------------------------------------------------------------------
# #2328 — loading / empty / error state copy
# -----------------------------------------------------------------------------
timeclock-state-empty-title = まだ記録がありません
timeclock-state-empty-desc = 打刻すると、このダッシュボードに一日の勤務、残業、承認が表示されます。

# #3534 — next punch and reconciled workday timeline
timeclock-next-punch = 次の打刻
timeclock-punch-in = 出勤打刻
timeclock-punch-out = 退勤打刻
timeclock-break-start = 休憩開始
timeclock-break-end = 休憩終了
timeclock-worked-today = 今日の勤務時間
timeclock-break-today = 今日の休憩
timeclock-day-state = 今日の状態
timeclock-day-open = 勤務中
timeclock-day-closed = 退勤済み
timeclock-timeline-title = 一日のタイムライン
timeclock-timeline-empty = 今日の打刻はまだありません。
timeclock-select-employee = 次の打刻を表示するには従業員を選択してください。
timeclock-overtime-close-pending = 残業申請はまだ送信中です。閉じてもフォームが非表示になるだけです。
timeclock-overtime-sent-for = {employee} の {date} の残業申請を送信しました。
timeclock-overtime-refused-for = {employee} の {date} の残業申請は拒否されました。
timeclock-overtime-unconfirmed-for = {employee} の {date} の配信を確認できませんでした。残業を確認してください。

# #4038 — a repeated submit reuses the pending overtime request
timeclock-overtime-sending = 残業申請を送信しています。このダイアログを閉じても送信は保留されます。
timeclock-overtime-unconfirmed = 配信を確認できませんでした。再送信する前に「残業」を確認してください。

# #4782 — report generation and localized fragment surfaces
timeclock-tabs-label = タイムクロックのセクション
timeclock-report-generate = レポートを作成
timeclock-report-sending = レポートを作成中…
timeclock-report-generated = {period} のレポートを作成しました。
timeclock-report-failed = レポートを作成できませんでした: {error}
timeclock-records-empty = この期間の記録はありません。
timeclock-overtime-empty = 残業申請はありません。
timeclock-reports-empty = レポートはまだ作成されていません。
timeclock-approve = 承認
timeclock-col-status = ステータス
timeclock-col-actions = 操作
timeclock-col-period = 期間
timeclock-col-total-hours = 合計時間
timeclock-col-overtime-hours = 残業時間
timeclock-col-employees = 従業員
timeclock-col-generated-at = 作成日時
timeclock-records-count = {count} 件の記録
timeclock-status-open = 未完了
timeclock-status-complete = 完了
timeclock-status-pending = 承認待ち
timeclock-status-approved = 承認済み
timeclock-status-rejected = 却下
timeclock-clock-in-recorded = 出勤を記録しました
timeclock-clock-out-recorded = 退勤を記録しました
timeclock-break-start-recorded = 休憩開始を記録しました
timeclock-break-end-recorded = 休憩終了を記録しました
timeclock-punch-failed = 打刻に失敗しました: {error}

# #4531 — reconciled task allocations, shifts, breaks and verified identity
timeclock-allocation-title = タスク割り当て
timeclock-allocation-sign-in = タスク時間を記録するにはサインインしてください。
timeclock-allocation-cross-branch = この従業員またはタスクは現在のワークスペースでは利用できません。
timeclock-allocation-unlinked = この従業員に対してアカウントが確認されていません。勤怠は引き続き利用できますが、タスク時間は計上できません。
timeclock-allocation-ambiguous = 複数の従業員レコードがアカウントに一致します。勤怠は引き続き利用できますが、タスク時間を割り当てる前に管理者に紐付けを解決してもらってください。
timeclock-allocation-delegated = この従業員の打刻は記録できますが、タスク時間は従業員本人のアカウントに残ります。
timeclock-allocation-open = 勤務中（暫定）
timeclock-allocation-break = 休憩（労働時間に含まれません）
timeclock-allocation-confirmed = 確定
timeclock-allocation-unassigned = 未割り当て
timeclock-allocation-pending = 下流の更新が保留中です。照合を再試行してください。
timeclock-allocation-retry = 照合を再試行
timeclock-allocation-switch = タスクを切り替え
timeclock-allocation-resume = タスクを再開
timeclock-allocation-none = タスクが選択されていません。タスクを選ぶまで時間は未割り当てのままです。
timeclock-allocation-error = タスク時間を更新できませんでした。もう一度お試しください。
timeclock-allocation-stale = この勤務日は別のウィンドウで変更されました。更新して再試行してください。
timeclock-allocation-on-break = 休憩中です。休憩後、再開するタスクを選択してください。
timeclock-allocation-not-clocked-in = 出勤打刻をしてタスク時間の記録を開始してください。
timeclock-allocation-task-unavailable = このタスクは利用できなくなりました。別のタスクを選択してください。現在のタスクは停止できます。
timeclock-allocation-conflict = このタスク更新は以前のリクエストと競合しています。更新して再試行してください。
timeclock-allocation-choose-task = タスクを選択…
timeclock-allocation-start = タスクを開始
timeclock-allocation-stop = タスクを停止
timeclock-allocation-assigned = 本日の割り当て
timeclock-allocation-worked = 本日の勤務
timeclock-allocation-running = 実行中のタスク
timeclock-allocation-open-task = タスクを開く
timeclock-allocation-task = タスク
timeclock-allocation-minutes = 分
timeclock-allocation-state = 状態
timeclock-allocation-refresh = 更新
timeclock-allocation-saving = タスク時間を保存中…
timeclock-allocation-unconfirmed = 配信を確認できませんでした。同じ更新を再試行してください。
timeclock-allocation-reconciled = タスク時間を照合しました。
