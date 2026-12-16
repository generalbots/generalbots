# 计划 JSON 导入 (#3996) — 校验、确认与拒绝。
plan-import-error-read = 无法读取该文件。请重新选择。
plan-import-error-json = 该文件不是有效的 JSON。请选择修正后的文件并重试。
plan-import-error-tasks = 计划文件必须包含任务列表。请选择修正后的文件并重试。
plan-import-error-task = 任务 {index} 无法导入：{reason}。请修正后重新选择文件。
plan-import-reason-shape = 它不是任务对象
plan-import-reason-title = 它没有标题
plan-import-reason-id = 其标识缺失或重复
plan-import-reason-dates = 其开始或结束日期无效
plan-import-reason-range = 其结束日期早于开始日期
plan-import-reason-progress = 其进度不是 0 到 100 之间的数字
plan-import-reason-status = 其状态不是看板列之一
plan-import-reason-priority = 其优先级未知
plan-import-reason-lists = 其标签或依赖不是列表
plan-import-confirm = 导入 {count} 个任务？这会替换当前计划及其 {current} 个任务。取消则保留当前计划。
plan-import-confirm-title = 替换当前计划？
plan-import-cancelled = 导入已取消。当前计划已保留。
