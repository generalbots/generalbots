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
drive-format-fact-modified = 更新日時
drive-format-preview-of = { $name } のプレビュー
drive-format-fact-blocks = ブロック
drive-format-fact-stream-check = 整合性チェック
drive-format-fact-compression-level = 圧縮レベル
drive-format-fact-container = コンテナ
drive-format-fact-volume-id = ボリュームID
drive-format-fact-system-id = システムID
drive-format-fact-volume-set-id = ボリュームセットID
drive-format-fact-publisher = 発行元
drive-format-fact-preparer = データ作成者
drive-format-fact-application = アプリケーション
drive-format-fact-block-count = ブロック数
drive-format-fact-block-size = ブロックサイズ
drive-format-fact-volume-set-size = ボリュームセットサイズ
drive-format-fact-volume-sequence = ボリュームシーケンス
drive-format-method-magic = マジックバイト
drive-format-method-text-extension = テキスト + 拡張子
drive-format-method-sniff = 内容スニッフィング
drive-format-method-text = テキスト内容
drive-format-method-extension = 拡張子のみ
drive-format-method-none = なし
drive-format-confidence-high = 高
drive-format-confidence-medium = 中
drive-format-confidence-low = 低
drive-format-value-yes = はい
drive-format-value-no = いいえ

# #4740 — Drive MVP fixture, archive preview/compression and localized states
drive-add-starred = スターに追加
drive-archive-compress-prompt = アーカイブ名:
drive-archive-compressed = { $name } を作成しました
drive-archive-compressed-col = 圧縮後
drive-archive-downloaded = アーカイブをダウンロードしました
drive-archive-empty = このアーカイブは空です。
drive-archive-loading = アーカイブを読み込み中...
drive-archive-name-col = 名前
drive-archive-preview-unavailable = この場所ではアーカイブのプレビューを利用できません。
drive-archive-size-col = サイズ
drive-archive-truncated = 最初の { $count } 件を表示しています。
drive-archive-unreadable = このアーカイブを読み取れませんでした。
drive-ask-ai-action = AI に質問
drive-back-to-files = ファイルに戻る
drive-building-archive = アーカイブを作成中...
drive-building-archive-for = { $name } のアーカイブを作成中...
drive-cached-offline = キャッシュ済みファイルを表示中（オフライン）
drive-clipboard-copied = { $count } 件をコピーしました
drive-clipboard-cut = { $count } 件を切り取りました
drive-clipboard-moved = { $count } 件を移動しました
drive-clipboard-paste-failed = { $count } 件が失敗し、再試行用に保持されました
drive-comments-action = コメント
drive-confirm-title = 確認
drive-copied-to-clipboard = クリップボードにコピーしました
drive-copy-path = パスをコピー
drive-copy-path-failed = パスのコピーに失敗しました: { $error }
drive-create-link = リンクを作成
drive-cut = 切り取り
drive-cut-to-clipboard = クリップボードに切り取りました
drive-delete-failed = 削除に失敗しました: { $error }
drive-downloaded-name = { $name } をダウンロードしました
drive-duplicate-failed = 複製に失敗しました: { $error }
drive-duplicated-as = "{ $name }" として複製しました
drive-empty-folder-desc = ファイルをアップロードするか、新しいフォルダを作成して始めてください。
drive-empty-trash = ゴミ箱を空にする
drive-empty-trash-failed = ゴミ箱を空にできませんでした: { $error }
drive-export-failed = エクスポートに失敗しました: { $errors }
drive-folder-created = フォルダ "{ $name }" を作成しました
drive-item-restored = 項目を復元しました
drive-link-revoked = リンクを無効化しました
drive-moved-to-trash = ゴミ箱に移動しました
drive-new-folder-prompt = フォルダ名を入力:
drive-open = 開く
drive-open-failed = ファイルを開けませんでした
drive-open-folder = フォルダを開く
drive-paste-into-folder = フォルダに貼り付け
drive-path-copied = パスをコピーしました
drive-preview-action = プレビュー
drive-recent-empty-desc = 開いたまたはアップロードしたファイルが、Drive のすべての場所からここに表示されます。
drive-remove-starred = スターから削除
drive-rename-failed = 名前の変更に失敗しました: { $error }
drive-rename-prompt = 新しい名前を入力:
drive-renamed-to = "{ $name }" に名前を変更しました
drive-restore-failed = 復元に失敗しました: { $error }
drive-revoke = 無効化
drive-revoke-failed = 無効化に失敗しました: { $error }
drive-root-requires-org = ルートタブには組織バケット（.gborg）が必要です
drive-search-found = { $count } 件の結果が見つかりました
drive-search-hint = 検索対象はファイル名と、テキスト・PDF・DOCX・XLSX ファイル内のテキストです。
drive-search-no-matches = "{ $query }" に一致する項目はありません
drive-select-download-first = ダウンロードするファイルまたはフォルダを選択してください
drive-share-email-to-placeholder = name@example.com, other@example.com
drive-share-expires = リンクの有効期限
drive-share-expiry-1 = 1 日後
drive-share-expiry-30 = 30 日後
drive-share-expiry-7 = 7 日後
drive-share-expiry-never = なし（非推奨）
drive-share-failed-generic = フォルダを共有できませんでした。
drive-share-folder = フォルダを共有
drive-share-folder-title = フォルダ "{ $name }" を共有
drive-share-link-action = リンクを共有
drive-share-modal-title = "{ $name }" を共有
drive-share-optional-message = 任意のメッセージ
drive-share-reach-host = { $host } に到達できる人は誰でもこのリンクを開けます。
drive-share-reach-local = このマシンからのみこのリンクを開けます。
drive-share-recipient-placeholder = メールまたはユーザー名
drive-share-send-email-heading = リンクをメールで送信
drive-share-send-link = リンクを送信
drive-share-with-person = ユーザーと共有
drive-shared-actions-heading = 操作
drive-shared-owner-heading = 所有者
drive-shared-path-heading = パス
drive-shared-permissions-heading = 権限
drive-sharing = 共有中…
drive-star-action = スターを付ける
drive-star-added = スターに追加しました
drive-star-failed = スターの更新に失敗しました: { $error }
drive-star-removed = スターから削除しました
drive-storage-available = 空き { $size }
drive-storage-of = { $total } 中 { $used }
drive-trash-confirm-file = "{ $name }" をゴミ箱に移動しますか？30 日間復元できます。
drive-trash-confirm-many = { $count } 件をゴミ箱に移動しますか？30 日間復元できます。
drive-trash-days-left = 残り { $count } 日
drive-trash-deleted = 削除日 { $date }
drive-trash-emptied = ゴミ箱を空にしました
drive-trash-folder-tag = （フォルダ）
drive-trash-moved-summary = { $total } 件中 { $moved } 件をゴミ箱に移動しました
drive-trash-purge-due = 完全削除の期限
drive-unstar-action = スターを外す
drive-upload-failed-for = { $name } のアップロードに失敗しました: { $error }
drive-uploaded-name = { $name } をアップロードしました
drive-uploading-pasted = 貼り付けた { $count } 件のファイルをアップロード中...

# #4740 — localized Drive error states
drive-error-generic = 問題が発生しました。もう一度お試しください。
drive-error-network = サーバーに接続できませんでした。接続を確認してください。
drive-error-unauthorized = これにアクセスするにはサインインが必要です。
drive-error-forbidden = この操作を行う権限がありません。
drive-error-not-found = ファイルまたはフォルダーが見つかりませんでした。
drive-error-unavailable = サーバーは一時的に混み合っています。しばらくしてからもう一度お試しください。
drive-error-server = サーバーで問題が発生しました。
