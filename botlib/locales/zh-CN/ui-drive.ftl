# =============================================================================
# General Bots — zh-CN — Drive and files
#
# Split from ui.ftl (#2087). English is the source of truth: author keys in
# botlib/locales/en/ and never define the same key in two files.
# =============================================================================

# -----------------------------------------------------------------------------
# Drive / Files
# -----------------------------------------------------------------------------
drive-title = 驱动器
drive-upload = 上传
drive-new-folder = 新建文件夹
drive-empty = 还没有文件。上传一些东西！
drive-search = 搜索文件...
drive-sort-name = 名称
drive-sort-date = 日期
drive-sort-size = 尺寸
drive-sort-type = 类型
drive-view-grid = 网格视图
drive-view-list = 列表视图
drive-selected = { $计数 ->
    [one] { $count } item selected
   *[other] { $count } items selected
}
drive-file-size = { $大小->
    [bytes] { $value } B
    [kb] { $value } KB
    [mb] { $value } MB
    [gb] { $value } GB
   *[other] { $value } bytes
}
drive-drop-files = 将文件拖放到此处进行上传

# Drive translations
drive-my-drive = 我的驾驶
drive-shared = 与我分享
drive-recent = 最近
drive-starred = 已加星标
drive-trash = 垃圾
drive-loading-storage = 正在加载存储...
drive-storage-used = 已使用 { $total } 中的{ $used }
drive-empty-folder = 该文件夹是空的

# Drive → Use in chat (#2568)
drive-use-in-chat = 在对话中使用
drive-use-in-chat-preparing = 正在准备 %n…
drive-use-in-chat-attached = 已附加到对话：%n
drive-use-in-chat-failed = 无法将文件附加到对话。
drive-use-in-chat-timeout = 请打开对话以附加文件。
# 共享接收（PWA 分享目标）
drive-share-intake-title = 将共享文件保存到云盘
drive-share-intake-intro = 请查看下方共享项目，然后将其保存到您的云盘。保存前可能需要登录。
drive-share-intake-heading = 共享项目
drive-share-intake-loading = 正在加载共享项目…
drive-share-intake-auth-hint = 如果保存失败，请登录 General Bots 后重试。共享文件会临时存储在此浏览器中，直到保存或清除。
drive-share-intake-save = 保存到云盘
drive-share-intake-open-drive = 打开云盘
drive-share-intake-no-shared = 未找到共享文件。您仍可以打开云盘并手动上传。
drive-share-intake-no-files = 未共享任何文件。
drive-share-intake-text-shown = 上方显示了共享的文本/链接。
drive-share-intake-unavailable = 不可用
drive-share-intake-read-error = 无法读取共享项目。
drive-share-intake-read-failed = 无法读取共享文件。请打开云盘手动上传。
drive-share-intake-sign-in-required = 需要登录才能将文件保存到云盘。
drive-share-intake-uploading = 正在上传
drive-share-intake-saved = 文件已保存到云盘。
drive-share-intake-saved-partial = 部分文件无法保存。您可以重试。

# semantic i18n key (#2542)
drive-my-files = 我的文件
drive-root-tab = 根目录

# semantic i18n key (#2542)
drive-loading-files = 正在加载文件...

# semantic i18n key (#2542)
drive-drop-hint = 将文件或文件夹拖放到此处以上传

# semantic i18n key (#2542)
drive-search-all-placeholder = 搜索所有文件…
drive-search-all-aria-label = 按名称和内容搜索所有文件

# -----------------------------------------------------------------------------
# #2328 — loading / empty / error state copy
# -----------------------------------------------------------------------------
drive-starred-empty-title = 没有星标文件
drive-starred-empty-desc = 给文件加星或使用 ⋮ 菜单，即可一键找到。
drive-shared-empty-title = 没有共享文件
drive-shared-empty-desc = 与您共享的文件会显示在这里。共享您的文件即可开始评审。
drive-list-error-title = 无法加载此列表
drive-list-error-desc = Drive 未能及时响应。请检查网络连接后重试。
drive-file-too-big = exceeds the 75 MB per-file Drive limit
drive-upload-summary-failed = {done} uploaded, {failed} failed
drive-upload-not-completed = Upload not completed
drive-upload-target-fixed = 上传将继续保存到 { $path }。切换文件夹不会更改目标位置。
drive-close = Close

# Shared folder grant (#3033, #3100)
drive-recipient-email = 收件人电子邮件
drive-permission = 权限
drive-shared-with = 已与 { $recipient } 以 { $role } 身份共享。

# Shared folder grant roles (#3033, #3100)
drive-can-edit = 可编辑
drive-can-view = 可查看

# Attach from Drive in the composer (#3290)
assistant-attach-from-drive = 从 Drive 添加附件
drive-picker-title = 从 Drive 添加附件
drive-picker-search = 搜索此文件夹
drive-picker-loading = 正在加载…
drive-picker-empty = 此文件夹为空。
drive-picker-no-match = 没有与搜索匹配的文件。
drive-picker-list-error = 无法列出 Drive
drive-picker-attaching = 正在添加
drive-picker-attach-error = 无法添加附件
drive-picker-folder = 文件夹
drive-picker-too-big = 文件过大（每个文件上限 50 MB）
drive-picker-no-target = 消息输入框不可用。

# #3291 — inline version history and share links in the Drive views
drive-versions-failed = 无法加载版本历史。
drive-versions-restore-failed = 无法恢复此版本。
drive-version-restored = 版本已恢复
drive-link-copied = 链接已复制到剪贴板
drive-copy-failed = 无法将链接复制到剪贴板。
drive-link-failed = 无法创建分享链接。
drive-share-link-title = 分享链接

# #3730 — next bounded page of immediate children
drive-load-more = 加载更多

# #3718 — derived Office artifact classification
artifact-classification-downgrade = 已显示标签；完整水印适用于预览和导出。
artifact-classification-missing = 源文档没有分类；预览不可用。
artifact-classification-expired = 此托管预览已过期。请重新打开源文档以获取新的预览。
artifact-classification-level-public = 公开
artifact-classification-level-internal = 内部
artifact-classification-level-confidential = 机密
artifact-classification-level-restricted = 受限
artifact-classification-unknown = 无法识别源分类；未生成产物。
artifact-classification-view-denied = 您没有查看此文档的权限。
artifact-classification-expiry-missing = 临时导出需要先设置过期策略才能生成。
artifact-classification-label-missing = 缺少源分类标签；未生成产物。
artifact-classification-label-missing-alt = 请文档所有者设置分类标签后重试。
artifact-classification-search-excerpt = 搜索摘录会去除必需的标签和水印。
artifact-classification-search-excerpt-alt = 请打开带标签的预览，而不是索引摘录。
artifact-classification-reshare-policy = 源策略不允许重新共享此派生内容。
artifact-classification-reshare-audience = 源策略未记录此派生内容的已批准受众。
artifact-classification-print-denied = 打印是与查看或导出分开的权限。
artifact-classification-download-denied = 持久副本需要明确的下载权限。
artifact-classification-export-denied = 导出是与查看、打印或重新共享分开的权限。
artifact-classification-export-policy = 源分类策略未授权导出。
artifact-classification-export-policy-alt = 请向文档所有者索取已批准导出的副本。

# #4661 — Drive format registry and metadata/preview cards
drive-format-metadata = 元数据
drive-format-open = 打开
drive-format-open-new-tab = 在新标签页中打开
drive-format-retry = 重试元数据
drive-format-unknown-format = 未编目格式
drive-format-spoofed = 扩展名与文件内容不匹配。
drive-format-encrypted-title = 加密文件
drive-format-encrypted-detail = 此文件已加密或受密码保护。无法预览内容。
drive-format-truncated-title = 文件已截断
drive-format-truncated = 文件已截断或损坏；元数据不完整。
drive-format-corrupt-title = 文件可能已损坏
drive-format-corrupt = 文件似乎已损坏；元数据可能不完整。
drive-format-empty-detail = 此文件没有可预览的内容。
drive-format-no-preview-title = 此格式无法预览
drive-format-no-preview-detail = 此文件类型已编目，但浏览器无法呈现其内容。请下载或使用相应应用打开。
drive-format-uncatalogued-title = 未编目格式
drive-format-uncatalogued-detail = 此格式不在 Drive 格式注册表中。显示通用文件信息。
drive-format-partial-detail = 在元数据限制范围内无法读取部分元数据。
drive-format-metadata-failed = 无法读取元数据。已显示通用信息；请重试或下载文件。
drive-format-archive-title = 压缩包元数据
drive-format-archive-no-listing = 此压缩包格式无法列出内容；改为显示元数据。
drive-format-archive-contents = 压缩包内容
drive-format-entries-label = 个条目
drive-format-archive-name = 名称
drive-format-archive-size = 大小
drive-format-archive-compressed = 压缩后
drive-format-archive-modified = 修改时间
drive-preview-reading = 正在读取文件...
drive-preview-reading-metadata = 正在读取文件元数据...
drive-format-status-ok = OK
drive-format-status-partial = 部分
drive-format-status-encrypted = 已加密
drive-format-status-truncated = 已截断
drive-format-status-corrupt = 已损坏
drive-format-status-empty = 空
drive-format-status-not-catalogued = 未编目
drive-format-status-failed = 元数据错误
drive-format-category-archive = 压缩包
drive-format-category-document = 文档
drive-format-category-spreadsheet = 电子表格
drive-format-category-presentation = 演示文稿
drive-format-category-image = 图像
drive-format-category-audio = 音频
drive-format-category-video = 视频
drive-format-category-code = 代码
drive-format-category-data = 数据
drive-format-category-config = 配置
drive-format-category-font = 字体
drive-format-category-email = 电子邮件
drive-format-category-calendar = 日历
drive-format-category-contact = 联系人
drive-format-category-disk-image = 磁盘映像
drive-format-category-installer = 安装程序
drive-format-category-executable = 可执行文件
drive-format-category-database = 数据库
drive-format-category-3d = 3D 模型
drive-format-category-cad = CAD
drive-format-category-text = 文本
drive-format-category-unknown = 未知
drive-format-fact-format = 格式
drive-format-fact-category = 类别
drive-format-fact-mime = MIME 类型
drive-format-fact-extension = 扩展名
drive-format-fact-size = 大小
drive-format-fact-sha256 = SHA-256
drive-format-fact-detection = 检测
drive-format-fact-confidence = 置信度
drive-format-fact-spoofed = 扩展名不匹配
drive-format-fact-entry-count = 条目
drive-format-fact-total-uncompressed = 未压缩大小
drive-format-fact-total-compressed = 压缩后大小
drive-format-fact-ratio = 压缩率
drive-format-fact-encrypted = 已加密
drive-format-fact-original-name = 原始名称
drive-format-fact-top-level-names = 顶层条目
drive-format-fact-dimensions = 尺寸
drive-format-fact-color-space = 色彩空间
drive-format-fact-depth = 位深度
drive-format-fact-animated = 动画
drive-format-fact-pages = 页数
drive-format-fact-sheets = 工作表
drive-format-fact-slides = 幻灯片
drive-format-fact-title = 标题
drive-format-fact-author = 作者
drive-format-fact-duration = 时长
drive-format-fact-codec = 编解码器
drive-format-fact-sample-rate = 采样率
drive-format-fact-channels = 声道
drive-format-fact-encoding = 编码
drive-format-fact-line-count = 行数
drive-format-fact-valid = 有效
drive-format-fact-format-version = 格式版本
drive-format-fact-tables = 表
drive-format-fact-family = 字族
drive-format-fact-style = 样式
drive-format-fact-architecture = 架构
drive-format-fact-bits = 位数
drive-format-fact-page-size = 页大小
drive-format-fact-triangles = 三角形
drive-format-fact-vertices = 顶点
drive-format-fact-subject = 主题
drive-format-fact-from = 发件人
drive-format-fact-date = 日期
drive-format-fact-modified = 修改时间
drive-format-preview-of = { $name } 的预览
drive-format-fact-blocks = 块
drive-format-fact-stream-check = 完整性校验
drive-format-fact-compression-level = 压缩级别
drive-format-fact-container = 容器
drive-format-fact-volume-id = 卷 ID
drive-format-fact-system-id = 系统 ID
drive-format-fact-volume-set-id = 卷集 ID
drive-format-fact-publisher = 发布者
drive-format-fact-preparer = 数据准备者
drive-format-fact-application = 应用程序
drive-format-fact-block-count = 块数
drive-format-fact-block-size = 块大小
drive-format-fact-volume-set-size = 卷集大小
drive-format-fact-volume-sequence = 卷顺序
drive-format-method-magic = 魔数
drive-format-method-text-extension = 文本 + 扩展名
drive-format-method-sniff = 内容嗅探
drive-format-method-text = 文本内容
drive-format-method-extension = 仅扩展名
drive-format-method-none = 无
drive-format-confidence-high = 高
drive-format-confidence-medium = 中
drive-format-confidence-low = 低
drive-format-value-yes = 是
drive-format-value-no = 否

# #4740 — Drive MVP fixture, archive preview/compression and localized states
drive-add-starred = 添加到星标
drive-archive-compress-prompt = 压缩包名称：
drive-archive-compressed = 已创建 { $name }
drive-archive-compressed-col = 压缩后
drive-archive-downloaded = 压缩包已下载
drive-archive-empty = 此压缩包为空。
drive-archive-loading = 正在加载压缩包...
drive-archive-name-col = 名称
drive-archive-preview-unavailable = 此位置不支持压缩包预览。
drive-archive-size-col = 大小
drive-archive-truncated = 仅显示前 { $count } 个条目。
drive-archive-unreadable = 无法读取此压缩包。
drive-ask-ai-action = 询问 AI
drive-back-to-files = 返回文件
drive-building-archive = 正在创建压缩包...
drive-building-archive-for = 正在为 { $name } 创建压缩包...
drive-cached-offline = 正在显示缓存文件（离线）
drive-clipboard-copied = 已复制 { $count } 项
drive-clipboard-cut = 已剪切 { $count } 项
drive-clipboard-moved = 已移动 { $count } 项
drive-clipboard-paste-failed = { $count } 项失败，已保留以便重试
drive-comments-action = 评论
drive-confirm-title = 确认
drive-copied-to-clipboard = 已复制到剪贴板
drive-copy-path = 复制路径
drive-copy-path-failed = 复制路径失败：{ $error }
drive-create-link = 创建链接
drive-cut = 剪切
drive-cut-to-clipboard = 已剪切到剪贴板
drive-delete-failed = 删除失败：{ $error }
drive-downloaded-name = 已下载 { $name }
drive-duplicate-failed = 复制副本失败：{ $error }
drive-duplicated-as = 已复制为 "{ $name }"
drive-empty-folder-desc = 上传文件或创建新文件夹以开始使用。
drive-empty-trash = 清空回收站
drive-empty-trash-failed = 清空回收站失败：{ $error }
drive-export-failed = 导出失败：{ $errors }
drive-folder-created = 已创建文件夹 "{ $name }"
drive-item-restored = 项目已恢复
drive-link-revoked = 链接已撤销
drive-moved-to-trash = 已移到回收站
drive-new-folder-prompt = 输入文件夹名称：
drive-open = 打开
drive-open-failed = 无法打开文件
drive-open-folder = 打开文件夹
drive-paste-into-folder = 粘贴到文件夹
drive-path-copied = 路径已复制
drive-preview-action = 预览
drive-recent-empty-desc = 您打开或上传的文件会从 Drive 的各个位置显示在这里。
drive-remove-starred = 从星标移除
drive-rename-failed = 重命名失败：{ $error }
drive-rename-prompt = 输入新名称：
drive-renamed-to = 已重命名为 "{ $name }"
drive-restore-failed = 恢复失败：{ $error }
drive-revoke = 撤销
drive-revoke-failed = 撤销失败：{ $error }
drive-root-requires-org = 根标签页需要组织存储桶（.gborg）
drive-search-found = 找到 { $count } 个结果
drive-search-hint = 搜索涵盖文件名以及文本、PDF、DOCX 和 XLSX 文件中的内容。
drive-search-no-matches = 没有与 "{ $query }" 匹配的结果
drive-select-download-first = 请选择要下载的文件或文件夹
drive-share-email-to-placeholder = name@example.com, other@example.com
drive-share-expires = 链接过期时间
drive-share-expiry-1 = 1 天后
drive-share-expiry-30 = 30 天后
drive-share-expiry-7 = 7 天后
drive-share-expiry-never = 永不过期（不推荐）
drive-share-failed-generic = 无法共享该文件夹。
drive-share-folder = 共享文件夹
drive-share-folder-title = 共享文件夹 "{ $name }"
drive-share-link-action = 共享链接
drive-share-modal-title = 共享 "{ $name }"
drive-share-optional-message = 可选消息
drive-share-reach-host = 任何能够访问 { $host } 的人都可打开此链接。
drive-share-reach-local = 只有本机可以打开此链接。
drive-share-recipient-placeholder = 电子邮件或用户名
drive-share-send-email-heading = 通过电子邮件发送链接
drive-share-send-link = 发送链接
drive-share-with-person = 与某人共享
drive-shared-actions-heading = 操作
drive-shared-owner-heading = 所有者
drive-shared-path-heading = 路径
drive-shared-permissions-heading = 权限
drive-sharing = 正在共享…
drive-star-action = 加星标
drive-star-added = 已添加到星标
drive-star-failed = 星标操作失败：{ $error }
drive-star-removed = 已从星标移除
drive-storage-available = 可用 { $size }
drive-storage-of = { $total } 中的 { $used }
drive-trash-confirm-file = 将 "{ $name }" 移到回收站？可在 30 天内恢复。
drive-trash-confirm-many = 将 { $count } 个项目移到回收站？可在 30 天内恢复。
drive-trash-days-left = 剩余 { $count } 天
drive-trash-deleted = 删除于 { $date }
drive-trash-emptied = 回收站已清空
drive-trash-folder-tag = （文件夹）
drive-trash-moved-summary = 已将 { $total } 个项目中的 { $moved } 个移到回收站
drive-trash-purge-due = 即将永久删除
drive-unstar-action = 取消星标
drive-upload-failed-for = { $name } 上传失败：{ $error }
drive-uploaded-name = 已上传 { $name }
drive-uploading-pasted = 正在上传 { $count } 个粘贴的文件...

# #4740 — localized Drive error states
drive-error-generic = 出现了问题。请重试。
drive-error-network = 无法连接服务器。请检查您的连接。
drive-error-unauthorized = 您需要登录才能访问此项。
drive-error-forbidden = 您没有执行此操作的权限。
drive-error-not-found = 未找到该文件或文件夹。
drive-error-unavailable = 服务器暂时繁忙。请稍后重试。
drive-error-server = 服务器出现问题。
