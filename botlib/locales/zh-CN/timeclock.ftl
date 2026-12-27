timeclock-overtime-request = 申请加班
timeclock-reason = 原因
timeclock-employee = 员工
timeclock-requested = 加班申请已发送。
timeclock-send-failed = 无法发送申请。
timeclock-network-error = 网络错误，请重试。
timeclock-refresh = 刷新
timeclock-team = 团队
timeclock-reports = 报表
timeclock-timezone = 时区
timeclock-service-unavailable = 服务不可用
timeclock-title = 电子考勤钟
timeclock-tab-records = 记录
timeclock-tab-overtime = 加班
timeclock-tab-justifications = 说明
timeclock-tab-schedule = 排班
timeclock-tab-holidays = 节假日
timeclock-tab-audit = 审计
timeclock-date = 日期
timeclock-hours = 小时
timeclock-loading-panel = 正在加载面板…

# semantic i18n key (#2542)
timeclock-employee-placeholder = 员工 UUID
timeclock-employee-selection-invalid = 请选择员工或输入有效的员工 ID。

# -----------------------------------------------------------------------------
# #2328 — loading / empty / error state copy
# -----------------------------------------------------------------------------
timeclock-state-empty-title = 还没有记录
timeclock-state-empty-desc = 打卡后，此面板会显示当天工时、加班和审批。

# #3534 — next punch and reconciled workday timeline
timeclock-next-punch = 下一次打卡
timeclock-punch-in = 上班打卡
timeclock-punch-out = 下班打卡
timeclock-break-start = 开始休息
timeclock-break-end = 结束休息
timeclock-worked-today = 今日工作时长
timeclock-break-today = 今日休息时长
timeclock-day-state = 今日状态
timeclock-day-open = 上班中
timeclock-day-closed = 已完成
timeclock-timeline-title = 工作日时间线
timeclock-timeline-empty = 今天还没有打卡记录。
timeclock-select-employee = 选择员工以查看下一次打卡。
timeclock-overtime-close-pending = 加班申请仍在发送中。关闭只会隐藏表单。
timeclock-overtime-sent-for = 已发送 {employee} 在 {date} 的加班申请。
timeclock-overtime-refused-for = {employee} 在 {date} 的加班申请被拒绝。
timeclock-overtime-unconfirmed-for = 无法确认 {employee} 在 {date} 的送达情况。请检查加班。

# #4038 — a repeated submit reuses the pending overtime request
timeclock-overtime-sending = 正在发送加班申请。关闭此对话框后，发送仍会保持待处理状态。
timeclock-overtime-unconfirmed = 无法确认送达。再次发送前请检查加班记录。

# #4782 — report generation and localized fragment surfaces
timeclock-tabs-label = 考勤分区
timeclock-report-generate = 生成报表
timeclock-report-sending = 正在生成报表…
timeclock-report-generated = 已生成 {period} 的报表。
timeclock-report-failed = 无法生成报表：{error}
timeclock-records-empty = 该期间没有记录。
timeclock-overtime-empty = 没有加班申请。
timeclock-reports-empty = 尚未生成报表。
timeclock-approve = 批准
timeclock-col-status = 状态
timeclock-col-actions = 操作
timeclock-col-period = 期间
timeclock-col-total-hours = 总工时
timeclock-col-overtime-hours = 加班工时
timeclock-col-employees = 员工
timeclock-col-generated-at = 生成时间
timeclock-records-count = {count} 条记录
timeclock-status-open = 未完成
timeclock-status-complete = 已完成
timeclock-status-pending = 待审批
timeclock-status-approved = 已批准
timeclock-status-rejected = 已拒绝
timeclock-clock-in-recorded = 已记录上班打卡
timeclock-clock-out-recorded = 已记录下班打卡
timeclock-break-start-recorded = 已记录开始休息
timeclock-break-end-recorded = 已记录结束休息
timeclock-punch-failed = 打卡失败：{error}

# #4531 — reconciled task allocations, shifts, breaks and verified identity
timeclock-allocation-title = 任务分摊
timeclock-allocation-sign-in = 请先登录再记录任务工时。
timeclock-allocation-cross-branch = 当前工作区中无法使用该员工或任务。
timeclock-allocation-unlinked = 您的账户尚未通过该员工的验证。考勤仍可使用，但任务工时无法计入。
timeclock-allocation-ambiguous = 多条员工记录与您的账户匹配。考勤仍可使用；请管理员先解决关联，再分摊任务工时。
timeclock-allocation-delegated = 您可以为该员工打卡，但任务工时仍归属员工本人账户。
timeclock-allocation-open = 开放班次（临时）
timeclock-allocation-break = 休息（不计入工作时间）
timeclock-allocation-confirmed = 已确认
timeclock-allocation-unassigned = 未分摊
timeclock-allocation-pending = 下游更新待处理；请重试核对。
timeclock-allocation-retry = 重试核对
timeclock-allocation-switch = 切换任务
timeclock-allocation-resume = 继续任务
timeclock-allocation-none = 未选择任务；在选择任务之前，时间保持未分摊。
timeclock-allocation-error = 无法更新任务工时。请重试。
timeclock-allocation-stale = 该工作日已在另一个窗口更改。请刷新后重试。
timeclock-allocation-on-break = 您正在休息。休息后请选择任务以继续。
timeclock-allocation-not-clocked-in = 请先打卡上班再开始记录任务工时。
timeclock-allocation-task-unavailable = 该任务已不可用。请选择其他任务；您仍可停止当前任务。
timeclock-allocation-conflict = 此次任务更新与之前的请求冲突。请刷新后重试。
timeclock-allocation-choose-task = 选择任务…
timeclock-allocation-start = 开始任务
timeclock-allocation-stop = 停止任务
timeclock-allocation-assigned = 今日已分配
timeclock-allocation-worked = 今日已工作
timeclock-allocation-running = 当前任务
timeclock-allocation-open-task = 打开任务
timeclock-allocation-task = 任务
timeclock-allocation-minutes = 分钟
timeclock-allocation-state = 状态
timeclock-allocation-refresh = 刷新
timeclock-allocation-saving = 正在保存任务工时…
timeclock-allocation-unconfirmed = 无法确认送达。请重试以重复同一更新。
timeclock-allocation-reconciled = 任务工时已核对。
