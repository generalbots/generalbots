# #4001 — Vision：按任务 ID 重新打开多页扫描

vision-scan-heading = 扫描文档
vision-scan-subtitle = 按任务 ID 重新打开多页扫描，无需再次上传。
vision-scan-choose = 扫描文档
vision-scan-new = 新建扫描…
vision-scan-new-hint = 再次上传文件并在服务器上启动新任务。
vision-scan-hint = PDF、PNG、JPEG、GIF、WEBP 或 TIFF，最大 32 MB。多页扫描在服务器上运行；可按任务 ID 重新打开，无需再次上传文件。
vision-scan-reopen-label = 按 ID 重新打开任务
vision-scan-reopen-placeholder = 粘贴任务 ID
vision-scan-reopen = 重新打开
vision-scan-retry-status = 重试状态
vision-scan-recent-heading = 最近的文档任务
vision-scan-status-queued = 排队中
vision-scan-status-running = 正在扫描页面
vision-scan-status-completed = 扫描完成
vision-scan-complete-with-failures = 已完成，但有失败页面
vision-scan-status-failed = 扫描失败
vision-scan-status-expired = 已不可用
vision-scan-status-read-failed = 状态不可用
vision-scan-status-unknown = 未记录
vision-scan-status-waiting = 等待任务
vision-scan-status-submitting = 正在提交…
vision-scan-status-submit-failed = 提交失败
vision-scan-status-submit-unknown = 提交未确认
vision-scan-status-invalid-id = 无效的任务 ID
vision-scan-page-status-completed = 文本层
vision-scan-page-status-ocr-completed = OCR
vision-scan-page-status-failed = 失败
vision-scan-output-text = 文本
vision-scan-output-markdown = Markdown
vision-scan-output-json = JSON
vision-scan-pages = 第 {reported} 页，共 {total} 页
vision-scan-pages-heading = 页面
vision-scan-page = 第 {page} 页
vision-scan-page-blocks = {count} 个块
vision-scan-failed-pages = 失败页面：{pages}
vision-scan-total-pages = {count} 页
vision-scan-failed-count = {count} 个失败
vision-scan-no-outputs = 此任务尚未返回文本、Markdown 或 JSON。
vision-scan-copy = 复制
vision-scan-copied = 已复制到剪贴板
vision-scan-copy-failed = 无法复制输出
vision-scan-job-id = 任务 {id}
vision-scan-untitled = 文档
vision-scan-partial = 部分页面失败。以下输出仅涵盖成功的页面；此文档并不完整。
vision-scan-expired = 任务 {id} 已不可用。
vision-scan-expired-hint = 服务器在内存中只保留有限数量的文档任务，并在重启或队列已满时丢弃。没有自动重新处理；请选择新建扫描以重新上传文档。
vision-scan-read-failed = 无法读取任务状态。未进行新的提交。
vision-scan-waiting-hint = 提交仍在确认中。此页面会继续检查任务列表，不会再次上传文件。
vision-scan-submit-unknown-hint = 服务器确认任务前网络中断。任务可能仍在运行；重试状态会检查最近任务，不会再次上传。
vision-scan-recent-failed = 无法加载最近的文档任务。
vision-scan-empty = 未记录任何文档扫描。
vision-scan-file-type = 请选择 PDF 或图片（PNG、JPEG、GIF、WEBP、TIFF）。
vision-scan-file-size = 文件过大（最大 32 MB）。
vision-scan-file-read-failed = 无法读取文件。
vision-scan-reading = 正在读取文件…
vision-scan-invalid-id = 无效的任务 ID

# CI i18n remediation
vision-tab-barcodes = Read codes

# #4788 — Vision MVP: explicit unsupported modes and honest permission/error states
vision-mode-notice-unsupported = 此模式识别在当前服务器上尚不可用。上传图像以记录可验证的证据并明确显示不受支持的结果。
vision-analysis-sign-in = 请登录以分析图像。
vision-analysis-forbidden = 您没有分析图像的权限。
vision-analysis-invalid-image = 服务器无法将此文件读取为受支持的图像。
vision-analysis-rate-limited = 请求过多。请稍候重试。
vision-history-sign-in = 请登录以查看您的分析历史记录。
vision-history-forbidden = 您没有查看此分析历史记录的权限。
vision-review-sign-in = 请登录以重新打开此分析。
vision-review-forbidden = 您没有重新打开此分析的权限。
vision-review-not-found = 此分析运行已不再可用。
vision-review-load-failed = 无法重新打开此分析。请检查连接并重试。

# Barcode list labels (#4788)
vision-barcode-list-label = 检测到的代码
vision-barcode-empty = 图像中未找到条码
