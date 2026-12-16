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
