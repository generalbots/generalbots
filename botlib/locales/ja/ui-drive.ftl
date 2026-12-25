# =============================================================================
# General Bots — ja — Drive and files
#
# Split from ui.ftl (#2087). English is the source of truth: author keys in
# botlib/locales/en/ and never define the same key in two files.
# =============================================================================

# -----------------------------------------------------------------------------
# Drive / Files
# -----------------------------------------------------------------------------
drive-title = ドライブ
drive-upload = アップロード
drive-new-folder = 新しいフォルダー
drive-empty = まだファイルがありません。何かをアップロードしてください！
drive-search = ファイルを検索...
drive-sort-name = 名前
drive-sort-date = 日付
drive-sort-size = サイズ
drive-sort-type = 種類
drive-view-grid = グリッドビュー
drive-view-list = リストビュー
drive-selected = { $count ->
    [one] { $count } item selected
   *[other] { $count } items selected
}
drive-file-size = { $size ->
    [bytes] { $value } B
    [kb] { $value } KB
    [mb] { $value } MB
    [gb] { $value } GB
   *[other] { $value } bytes
}
drive-drop-files = ここにファイルをドロップしてアップロードします

# Drive translations
drive-my-drive = 私のドライブ
drive-shared = 私と共有しました
drive-recent = 最近の
drive-starred = スター付き
drive-trash = ゴミ箱
drive-loading-storage = ストレージを読み込み中...
drive-storage-used = { $total }中{ $used }が使用されました
drive-empty-folder = このフォルダは空です

# Drive → Use in chat (#2568)
drive-use-in-chat = 会話で使用
drive-use-in-chat-preparing = %n を準備中…
drive-use-in-chat-attached = 会話に添付しました: %n
drive-use-in-chat-failed = ファイルを会話に添付できませんでした。
drive-use-in-chat-timeout = ファイルを添付するには会話を開いてください。
# 共有受信（PWA共有ターゲット）
drive-share-intake-title = 共有ファイルをDriveに保存
drive-share-intake-intro = 以下の共有項目を確認し、Driveに保存してください。保存する前にサインインが必要な場合があります。
drive-share-intake-heading = 共有項目
drive-share-intake-loading = 共有項目を読み込み中…
drive-share-intake-auth-hint = 保存に失敗した場合は、General Botsにサインインして再試行してください。共有ファイルは保存または削除されるまで、このブラウザに一時的に保存されます。
drive-share-intake-save = Driveに保存
drive-share-intake-open-drive = Driveを開く
drive-share-intake-no-shared = 共有ファイルが見つかりませんでした。Driveを開いて手動でアップロードできます。
drive-share-intake-no-files = ファイルは共有されませんでした。
drive-share-intake-text-shown = 共有されたテキスト/リンクは上に表示されています。
drive-share-intake-unavailable = 利用不可
drive-share-intake-read-error = 共有項目を読み取れませんでした。
drive-share-intake-read-failed = 共有ファイルを読み取れませんでした。Driveを開いて手動でアップロードしてください。
drive-share-intake-sign-in-required = ファイルをDriveに保存するにはサインインが必要です。
drive-share-intake-uploading = アップロード中
drive-share-intake-saved = ファイルをDriveに保存しました。
drive-share-intake-saved-partial = 一部のファイルを保存できませんでした。再試行できます。

# semantic i18n key (#2542)
drive-my-files = マイファイル
drive-root-tab = ルート

# semantic i18n key (#2542)
drive-loading-files = ファイルを読み込み中...

# semantic i18n key (#2542)
drive-drop-hint = ここにファイルまたはフォルダをドロップしてアップロード

# semantic i18n key (#2542)
drive-search-all-placeholder = すべてのファイルを検索…
drive-search-all-aria-label = 名前と内容ですべてのファイルを検索

# -----------------------------------------------------------------------------
# #2328 — loading / empty / error state copy
# -----------------------------------------------------------------------------
drive-starred-empty-title = スター付きのファイルはありません
drive-starred-empty-desc = ファイルにスターを付けるか ⋮ メニューを使うと、ワンクリックで開けます。
drive-shared-empty-title = 共有ファイルはありません
drive-shared-empty-desc = 共有されたファイルがここに表示されます。自分のファイルを共有してレビューを始めましょう。
drive-list-error-title = この一覧を読み込めませんでした
drive-list-error-desc = Drive が時間内に応答しませんでした。接続を確認して再試行してください。
drive-file-too-big = exceeds the 75 MB per-file Drive limit
drive-upload-summary-failed = {done} uploaded, {failed} failed
drive-upload-not-completed = Upload not completed
drive-upload-target-fixed = アップロードは { $path } に続行されます。フォルダーを切り替えても保存先は変わりません。
drive-close = Close

# Shared folder grant (#3033, #3100)
drive-recipient-email = 受取人のメールアドレス
drive-permission = アクセス許可
drive-shared-with = { $recipient } と { $role } として共有しました。

# Shared folder grant roles (#3033, #3100)
drive-can-edit = 編集できます
drive-can-view = 閲覧できます

# Attach from Drive in the composer (#3290)
assistant-attach-from-drive = Drive から添付
drive-picker-title = Drive から添付
drive-picker-search = このフォルダーを検索
drive-picker-loading = 読み込み中…
drive-picker-empty = このフォルダーは空です。
drive-picker-no-match = 検索に一致するファイルはありません。
drive-picker-list-error = Drive の一覧を取得できませんでした
drive-picker-attaching = 添付中
drive-picker-attach-error = 添付できませんでした
drive-picker-folder = フォルダー
drive-picker-too-big = ファイルが大きすぎます（1 ファイル 50 MB まで）
drive-picker-no-target = メッセージ欄を利用できません。

# #3291 — inline version history and share links in the Drive views
drive-versions-failed = バージョン履歴を読み込めませんでした。
drive-versions-restore-failed = このバージョンを復元できませんでした。
drive-version-restored = バージョンを復元しました
drive-link-copied = リンクをクリップボードにコピーしました
drive-copy-failed = リンクをクリップボードにコピーできませんでした。
drive-link-failed = 共有リンクを作成できませんでした。
drive-share-link-title = 共有リンク

# #3730 — next bounded page of immediate children
drive-load-more = さらに読み込む

# #3718 — derived Office artifact classification
artifact-classification-downgrade = ラベルを表示中。完全な透かしはプレビューとエクスポートに適用されます。
artifact-classification-missing = 元の文書に分類がありません。プレビューは利用できません。
artifact-classification-expired = このホスト型プレビューは期限切れです。新しいプレビューのために元の文書を開き直してください。
artifact-classification-level-public = 公開
artifact-classification-level-internal = 社内
artifact-classification-level-confidential = 機密
artifact-classification-level-restricted = 制限
artifact-classification-unknown = 元の分類を認識できません。成果物は作成されませんでした。
artifact-classification-view-denied = この文書を表示する権限がありません。
artifact-classification-expiry-missing = 一時エクスポートには、作成前に有効期限ポリシーが必要です。
artifact-classification-label-missing = 元の分類ラベルがありません。成果物は作成されませんでした。
artifact-classification-label-missing-alt = 文書の所有者に分類ラベルを設定してもらい、再試行してください。
artifact-classification-search-excerpt = 検索抜粋では必須のラベルと透かしが失われます。
artifact-classification-search-excerpt-alt = 抜粋を索引化する代わりに、ラベル付きプレビューを開いてください。
artifact-classification-reshare-policy = 元のポリシーはこの派生品の再共有を許可していません。
artifact-classification-reshare-audience = 元のポリシーにはこの派生品の承認済み対象者が記録されていません。
artifact-classification-print-denied = 印刷は表示やエクスポートとは別の権限です。
artifact-classification-download-denied = 永続コピーには明示的なダウンロード権限が必要です。
artifact-classification-export-denied = エクスポートは表示、印刷、再共有とは別の権限です。
artifact-classification-export-policy = 元の分類ポリシーはエクスポートを許可していません。
artifact-classification-export-policy-alt = 文書の所有者にエクスポート承認済みのコピーを依頼してください。

# #4661 — Drive format registry and metadata/preview cards
drive-format-metadata = メタデータ
drive-format-open = 開く
drive-format-open-new-tab = 新しいタブで開く
drive-format-retry = メタデータを再試行
drive-format-unknown-format = 未登録の形式
drive-format-spoofed = 拡張子がファイルの内容と一致しません。
drive-format-encrypted-title = 暗号化されたファイル
drive-format-encrypted-detail = このファイルは暗号化されているかパスワードで保護されています。内容のプレビューは利用できません。
drive-format-truncated-title = ファイルが切り詰められています
drive-format-truncated = ファイルが切り詰められているか破損しています。メタデータは一部のみです。
drive-format-corrupt-title = ファイルが破損している可能性があります
drive-format-corrupt = ファイルが破損しているようです。メタデータが不完全な可能性があります。
drive-format-empty-detail = このファイルにはプレビューする内容がありません。
drive-format-no-preview-title = この形式ではプレビューを利用できません
drive-format-no-preview-detail = このファイル形式は登録されていますが、ブラウザで内容を表示できません。ダウンロードするか、専用のアプリで開いてください。
drive-format-uncatalogued-title = 未登録の形式
drive-format-uncatalogued-detail = この形式は Drive の形式レジストリにありません。一般的なファイル情報を表示します。
drive-format-partial-detail = メタデータの上限内で一部のメタデータを読み取れませんでした。
drive-format-metadata-failed = メタデータを読み取れませんでした。一般的な情報を表示しています。再試行するかファイルをダウンロードしてください。
drive-format-archive-title = アーカイブのメタデータ
drive-format-archive-no-listing = このアーカイブ形式では一覧を利用できません。代わりにメタデータを表示します。
drive-format-archive-contents = アーカイブの内容
drive-format-entries-label = 項目
drive-format-archive-name = 名前
drive-format-archive-size = サイズ
drive-format-archive-compressed = 圧縮後
drive-format-archive-modified = 更新日時
drive-preview-reading = ファイルを読み込み中...
drive-preview-reading-metadata = ファイルのメタデータを読み込み中...
drive-format-status-ok = OK
drive-format-status-partial = 一部
drive-format-status-encrypted = 暗号化
drive-format-status-truncated = 切り詰め
drive-format-status-corrupt = 破損
drive-format-status-empty = 空
drive-format-status-not-catalogued = 未登録
drive-format-status-failed = メタデータエラー
drive-format-category-archive = アーカイブ
drive-format-category-document = ドキュメント
drive-format-category-spreadsheet = スプレッドシート
drive-format-category-presentation = プレゼンテーション
drive-format-category-image = 画像
drive-format-category-audio = 音声
drive-format-category-video = 動画
drive-format-category-code = コード
drive-format-category-data = データ
drive-format-category-config = 設定
drive-format-category-font = フォント
drive-format-category-email = メール
drive-format-category-calendar = カレンダー
drive-format-category-contact = 連絡先
drive-format-category-disk-image = ディスクイメージ
drive-format-category-installer = インストーラー
drive-format-category-executable = 実行ファイル
drive-format-category-database = データベース
drive-format-category-3d = 3D モデル
drive-format-category-cad = CAD
drive-format-category-text = テキスト
drive-format-category-unknown = 不明
drive-format-fact-format = 形式
drive-format-fact-category = カテゴリ
drive-format-fact-mime = MIME タイプ
drive-format-fact-extension = 拡張子
drive-format-fact-size = サイズ
drive-format-fact-sha256 = SHA-256
drive-format-fact-detection = 検出
drive-format-fact-confidence = 信頼度
drive-format-fact-spoofed = 拡張子の不一致
drive-format-fact-entry-count = 項目
drive-format-fact-total-uncompressed = 展開後サイズ
drive-format-fact-total-compressed = 圧縮後サイズ
drive-format-fact-ratio = 圧縮率
drive-format-fact-encrypted = 暗号化
drive-format-fact-original-name = 元の名前
drive-format-fact-top-level-names = 最上位の項目
drive-format-fact-dimensions = 寸法
drive-format-fact-color-space = 色空間
drive-format-fact-depth = ビット深度
drive-format-fact-animated = アニメーション
drive-format-fact-pages = ページ
drive-format-fact-sheets = シート
drive-format-fact-slides = スライド
drive-format-fact-title = タイトル
drive-format-fact-author = 作成者
drive-format-fact-duration = 長さ
drive-format-fact-codec = コーデック
drive-format-fact-sample-rate = サンプルレート
drive-format-fact-channels = チャンネル
drive-format-fact-encoding = エンコーディング
drive-format-fact-line-count = 行数
drive-format-fact-valid = 有効
drive-format-fact-format-version = 形式バージョン
drive-format-fact-tables = テーブル
drive-format-fact-family = ファミリー
drive-format-fact-style = スタイル
drive-format-fact-architecture = アーキテクチャ
drive-format-fact-bits = ビット
drive-format-fact-page-size = ページサイズ
drive-format-fact-triangles = 三角形
drive-format-fact-vertices = 頂点
drive-format-fact-subject = 件名
drive-format-fact-from = 差出人
drive-format-fact-date = 日付
