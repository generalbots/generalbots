# Assistant shell — chrome, chat, consent, Drive and Sources (#3293)
#
# Japanese. The shell rewrites `.` to `-` before reading the catalogue
# (modules/01_state.js, A.t), so these ids are the dashed form of the
# `assistant.x` / `settings.x` keys the modules call.

# ─── Sidebar, chat header, composer

assistant-new-chat = 新しいチャット
assistant-search = 検索…
assistant-drive = Drive
assistant-settings = 設定
assistant-placeholder = どのようにお手伝いできますか?
assistant-good-morning = おはようございます
assistant-good-afternoon = こんにちは
assistant-good-evening = こんばんは
assistant-today = 今日
assistant-yesterday = 昨日
assistant-earlier = それ以前
assistant-untitled = 無題
assistant-user = ユーザー
assistant-copy = コピー
assistant-copied = コピーしました
assistant-wrap = 折り返す
assistant-code-lang = コード
assistant-text-lang = テキスト
assistant-nowrap = 折り返さない
assistant-rename = 名前を変更
assistant-delete = 削除
assistant-delete-confirm = この会話を削除しますか?
assistant-connected = 接続済み
assistant-connecting = 接続中…
assistant-disconnected = 切断済み
assistant-on-this-computer = このコンピューター上
assistant-on-your-network = ネットワーク上
assistant-external = 外部
assistant-send = 送信
assistant-stop = 生成を停止
assistant-attach = ファイルを添付
assistant-sign-out = サインアウト
assistant-drive-error = Drive を読み込めませんでした。
assistant-reasoning = 推論
assistant-thinking = 考えています…
assistant-thought-for = 思考時間
assistant-reconnecting = 再接続中…
assistant-reconnected = 接続が復元されました
assistant-scroll-bottom = 末尾へ移動
assistant-sources = ソース
assistant-details = 詳細
assistant-tool-unavailable = このエディションではツールを利用できません
assistant-save-send = 保存して送信
assistant-wait-response = 応答が終わるまでお待ちください
assistant-cancel = キャンセル
assistant-confirm-continue = 続行
assistant-export = エクスポート
assistant-export-md = Markdown でエクスポート
assistant-export-error = 会話をエクスポートできませんでした
assistant-print = 印刷 / PDF

# ─── Errors

assistant-error-generic = エラーが発生しました。もう一度お試しください。
assistant-error-model-unreachable = 言語モデルに接続できませんでした。
assistant-error-model-auth = モデルの認証情報が拒否されました。
assistant-error-model-rate-limited = モデルがリクエストを制限しています。少しお待ちください。
assistant-error-model-error = モデルがエラーを返しました。
assistant-error-timeout = リクエストがタイムアウトしました。
assistant-error-context-exceeded = この会話はモデルが一度に読める長さを超えています。新しい会話を開始するか、より小さいファイルを送信してください。
assistant-open-model-settings = モデル設定を開く
assistant-retry = 再試行
assistant-load-error = この会話を読み込めませんでした。

# ─── Consent and the Virtual Machine permission cards

assistant-consent-title = 権限のリクエスト
assistant-consent-allow = 1 回だけ許可
assistant-consent-deny = 拒否
assistant-consent-granted = 許可しました
assistant-consent-denied = 拒否しました
assistant-consent-failed = 決定を記録できませんでした
assistant-consent-expired = このリクエストは期限切れです。
assistant-consent-forbidden = この決定はここでは記録できません。
assistant-consent-open-row = 未処理のリクエスト
assistant-vm-agent-chat = アシスタント
assistant-vm-wants-file-read = { $agent } が仮想マシン内のファイルを読み取ろうとしています
assistant-vm-wants-file-write = { $agent } が仮想マシン内のファイルを変更しようとしています
assistant-vm-wants-file-delete = { $agent } が仮想マシン内のファイルを削除しようとしています
assistant-vm-wants-browser = { $agent } が仮想マシンからインターネットにアクセスしようとしています
assistant-vm-wants-network = { $agent } が仮想マシンにインターネットからパッケージをインストールしようとしています
assistant-vm-wants-drive-save = { $agent } が仮想マシン内のファイルを Drive に保存しようとしています
assistant-vm-wants-external-save = { $agent } が仮想マシン内のファイルを外部ドライブ ({ $provider }) に送信しようとしています
assistant-vm-repair = 修正版のプログラム
assistant-vm-background = バックグラウンドで実行
assistant-vm-language = 言語:
assistant-vm-packages = インターネットからのインストール:
assistant-vm-from = 送信元:
assistant-vm-protected = このリクエストはエージェントの認証情報に関わるため、1 回だけ許可できます。
assistant-vm-allow-once = 1 回だけ許可
assistant-vm-allow-conversation = この会話で許可
assistant-vm-allow-all = すべて許可
assistant-vm-deny = 拒否
assistant-vm-allowed-once = 1 回だけ許可しました
assistant-vm-allowed-conversation = この会話で許可しました
assistant-vm-allowed-all = この会話では完全に許可
assistant-vm-chip = 完全な許可: { $agent }
assistant-vm-revoke = 取り消す
assistant-vm-revoked = 完全な許可を取り消しました
assistant-vm-agent-chat-subject = アシスタント
assistant-vm-agent-subject = { $name }
assistant-vm-send-head = 確認
assistant-vm-send-confirm = 送信すると開いている権限リクエストは取り消されます。送信しますか?
assistant-vm-send-go = 送信
assistant-vm-send-back = リクエストに戻る
assistant-vm-kicker = 許可が必要です
assistant-vm-where = 場所:
assistant-vm-where-vm = 仮想マシン
assistant-vm-dest = 保存先:
assistant-vm-where-drive = あなたの Drive
assistant-vm-where-external = 外部ドライブ ({ $provider })
assistant-vm-all-note = すべて許可: この会話でのこのエージェントのすべての操作(仮想マシン内のみ)。
assistant-vm-outside-note = 仮想マシンの外に出ます。「すべて許可」はこの操作を対象としません。
assistant-vm-denied = あなたが拒否しました:何も実行されていません
assistant-vm-shown-typing = { $title }。Alt+P を押して回答してください。
assistant-vm-still-open = 権限リクエストはまだ開いています。
assistant-vm-esc-open = 権限リクエストが開いています。オプションを選択してください。「拒否」では何も実行されません。
assistant-vm-waiting-row = 許可を待っています
assistant-vm-all-scope = 仮想マシン内のみ

# ─── Settings chrome

settings-back = 会話に戻る
settings-model = モデル
settings-agent-runtime = エージェントモード
settings-current-model = 現在のモデル
settings-bg-opacity = 不透明度
settings-bg-scale = 拡大率
settings-frost = フロスト層(ぼかし)
settings-slider-reset = 既定値
settings-retry = 再試行
settings-text-small = 小
settings-text-default = 標準
settings-text-large = 大
settings-text-xlarge = 特大
settings-preview-windowed = ウィンドウ表示のスイート
settings-preview-windowed-title = ウィンドウ表示のスイート(プレビュー)
settings-preview-windowed-desc = チャットをウィンドウで開き、すべてのアプリを利用できる従来のスイートウィンドウマネージャーを開きます。アシスタントが既定のままです。
settings-preview-windowed-open = ウィンドウ表示のスイートを開く
assistant-agent-label = エージェント
assistant-agent-on-tip = エージェント有効:アシスタントはこのコンピューターでコマンドを実行できます
assistant-agent-off-tip = エージェント無効:アシスタントはテキストのみで回答します
assistant-agent-unavailable = このコンピューターではエージェントモードを利用できません。必要なものは 設定 › モデル › サブスクリプションエージェント にあります。

# ─── Drive

drive-name = 名前
drive-size = サイズ
drive-modified = 更新日時
drive-root = Drive
drive-loading = 読み込み中...
drive-empty-title = ファイルはまだありません
drive-empty-desc = 上のボタンでアップロードするか、ここにドラッグしてください。
drive-empty-search-title = 見つかりません
drive-empty-search-desc = 名前に「{ $query }」を含むファイルはありません。
drive-empty-inbox-desc = 会話で添付したファイルがここに表示されます。
drive-empty-desc-long = 上のボタンでアップロードするか、ここにドラッグしてください。その後、会話で使用できます。
drive-empty-limit = PDF · WORD · EXCEL · 画像 · 最大
drive-error-title = 読み込みに失敗しました
drive-error-desc = 接続を確認して、もう一度お試しください。
drive-uploading = アップロード中...
drive-upload-done = アップロード完了
drive-replaced = 置き換え済み
drive-upload-failed = 失敗
drive-upload-failed-title = アップロードが完了しませんでした
drive-search-empty = 結果が見つかりません
drive-folder-prompt = 新しいフォルダー名:
drive-folder-error = フォルダーを作成できませんでした
drive-folder-exists = 同じ名前の項目が既に存在します
drive-delete-confirm = 削除
drive-rename-exists = 同じ名前の項目が既に存在します
drive-rename-error = 名前を変更できませんでした
drive-download-error = ダウンロードに失敗しました
drive-preview-error = プレビューに失敗しました
drive-fetching = ファイルを読み込み中...
drive-attached = ファイルを会話に添付しました
drive-chat-attachments = チャットの添付ファイル
drive-conversation-files = 会話のファイル
drive-storage-unavailable = ストレージは現在利用できません。
drive-version-history = バージョン履歴
drive-share-link = 共有リンクをコピー
drive-copy-link = リンクをコピー
drive-versions-loading = バージョンを読み込み中...
drive-versions-empty = 以前のバージョンはありません。ファイルを上書きすると自動的に保存されます。
drive-versions-restore = 復元
drive-versions-restored = バージョンを復元しました
drive-versions-denied = このファイルの履歴を表示する権限がありません。
drive-versions-restore-denied = このバージョンを復元する権限がありません。
drive-link-creating = リンクを作成中...
drive-link-denied = このファイルを共有する権限がありません。
attach-pdf-no-preview = このブラウザーでは PDF のプレビューを利用できません。
attach-pasted-text = 貼り付けたテキスト
attach-unavailable = 内容を利用できません
panel-close = パネルを閉じる
suggestion-remove = 提案を削除
key-models-empty = プロバイダーがモデルを返しませんでした。
key-models-no-match = その名前のモデルはありません。

# ─── Sources (MCP servers and Agent Skills)

settings-sources = ソース
settings-sources-heading = サーバーとスキル
settings-sources-desc = このアシスタントがすべての会話で使用できるもの:ツールを追加する MCP サーバーと、手順を追加するエージェントスキル。
settings-sources-mcp-title = MCP サーバー
settings-sources-mcp-hint = エージェントが Model Context Protocol 経由で呼び出せるサーバー。それぞれがツールと UI リソースを追加します。
settings-sources-loading-mcp = MCP サーバーを読み込み中…
settings-sources-mcp-empty = MCP サーバーが登録されていません
settings-sources-mcp-empty-hint = 「ソース」アプリで MCP サーバーを追加すると、エージェントのツールが増えます。
settings-sources-mcp-count = %n 件設定済み
settings-sources-active = 有効
settings-sources-inactive = 無効
settings-sources-enable = 有効にする
settings-sources-disable = 無効にする
settings-sources-tool-single = %n 個のツール
settings-sources-tool-count = %n 個のツール
settings-sources-skills-title = エージェントスキル
settings-sources-skills-hint = SKILL.md パッケージを貼り付けて、このボットに再利用可能な手順を教えます。
settings-sources-skills-placeholder = SKILL.md ドキュメントを貼り付け
settings-sources-skills-import = スキルをインポート
settings-sources-loading-skills = スキルを読み込み中…
settings-sources-skills-empty = スキルがインストールされていません
settings-sources-skills-empty-hint = 上で最初の SKILL.md ドキュメントをインポートしてください。
settings-sources-skills-count = %n 件インストール済み
settings-sources-agent = エージェントから
settings-sources-importing = インポート中…
settings-sources-imported = %n 件インポートしました
settings-sources-import-failed = インポートに失敗:%n
settings-sources-paste-first = 先に SKILL.md ドキュメントを貼り付けてください
settings-sources-toggled = %n 件更新しました
settings-sources-toggle-failed = 更新に失敗:%n
settings-sources-remove = 削除
settings-sources-removed = %n 件削除しました
settings-sources-remove-failed = 削除に失敗:%n
settings-sources-remove-confirm = スキル %n を削除しますか?この操作は元に戻せません。
settings-sources-unavailable = ソースを利用できません
settings-sources-unavailable-hint = ソースサービスが応答しませんでした。
settings-sources-load-failed = 読み込めませんでした:%n

# ─── Machine, patterns and file kinds

assistant-loading = 読み込み中…
file-kind-archive = アーカイブ
file-kind-data-json = データ (JSON)
file-kind-presentation-pptx = プレゼンテーション (PPTX)
file-kind-spreadsheet-ods = 表計算 (ODS)
file-kind-spreadsheet-xlsx = 表計算 (XLSX)
file-kind-text = テキスト
file-kind-text-document-odt = テキスト文書 (ODT)
machine-configure = エージェントを設定
machine-disk-used = 使用中のディスク
machine-image = イメージ
machine-no-accounts = サブスクリプションエージェントが接続されていません。
machine-no-activity = このセッションでの操作はありません。
machine-no-snaps = 復元ポイントがありません。
machine-snap-count = 復元ポイント
machine-snaps-off = 復元ポイントを利用できません。
memory-delete = 削除
pattern-none = なし
quota-no-usage-30-days = 過去 30 日間の使用はありません。
shell-sidebar = サイドバー
stay-on-local-model = ローカルモデルのままにする
vm-reason-file-not-found = Drive にファイルが見つかりません
vm-reason-too-large = 100 MB の上限を超えるファイル
vm-verb-drive-save = Drive に保存
vm-verb-external-save = 外部ドライブに送信
vm-verb-file = ファイル

# ─── Login recovery and file naming (carried over from the original file)

login-recovery-save = 保存してサインイン
login-recovery-saving = 保存中…
login-recovery-back = サインインに戻る
download-failed = ダウンロードに失敗しました
no-file-named = 「{$q}」という名前のファイルはありません。

# ─── Shared keys with a shell-specific wording

assistant-shell-conversations = 会話
assistant-shell-machine = 仮想マシン
assistant-shell-close = 閉じる
assistant-drive-close = 閉じる
assistant-drive-folders = フォルダー

# Composer (#3293)
assistant-engine = エンジン
assistant-enter-sends = Enter で送信・Shift+Enter で改行
assistant-use-drive-file = Drive のファイルを使う

# ─── Assistant shell strings not shared with another suite feature

assistant-copy-code = コードをコピー
assistant-rename-prompt = 会話の名前を変更:
assistant-remove-file = ファイルを削除
assistant-model = モデル
assistant-auto = 自動
assistant-sign-in = サインイン
assistant-session-expired = セッションの有効期限が切れました。もう一度サインインしてください。
assistant-settings-error = 設定を読み込めませんでした。
assistant-expand-sidebar = サイドバーを展開
assistant-collapse-sidebar = サイドバーを折りたたむ
assistant-vm-cwd = フォルダー:
assistant-vm-folder = Drive フォルダー:
attach-too-big = ファイルが大きすぎます (1 ファイルあたり 50 MB まで):
attach-too-big-total = 添付ファイルの合計が 1 件のメッセージの上限 (合計 70 MB) を超えています。合計:
attach-empty-file = 空のファイル:
attach-duplicate = 添付済みのファイル:
settings-about = アプリ情報
settings-name = 名前
settings-email = メールアドレス
settings-accent-label = アクセントカラー
settings-custom-colour = カスタム
settings-preview-button = ボタン
settings-preview-link = リンクテキスト
settings-preview-selected = 選択中の行
settings-saved-server = 保存しました。
settings-saved-local = このデバイスに保存しました。
settings-model-machine = 会話はこのコンピューター上で処理されます。
settings-model-network = 会話はネットワーク内のサーバーで処理されます。
settings-model-external = 入力内容と添付ファイルは、このコンピューターの外部にある次のプロバイダーへ送信されます:
settings-unknown-host = 外部プロバイダー
settings-model-setup-note = モデルはセットアップ時に選択します。
settings-product = 製品
settings-version = バージョン
settings-build-date = ビルド日
settings-commit = コミット
settings-licence = ライセンス
settings-open-source = オープンソース
settings-model-switch = モデルを変更…
settings-bg-label = チャットの背景
settings-bg-none = なし
settings-bg-image = マトリックス
settings-bg-dots = ドット
settings-bg-microdots = 小さなドット
settings-bg-bubbles = バブル
settings-bg-grid = グリッド
settings-bg-blueprint = 設計図
settings-bg-weave = 織物
settings-bg-mosaic = モザイク
attach-open-drive = Drive で開く
attach-preview = プレビュー
assistant-regenerate = 再生成
assistant-edit = 編集
drive-back = 戻る
drive-versions-stored = Drive に保存済み
shortcut-new-chat = 新しいチャット
shortcut-search = 検索
shortcut-sidebar = サイドバーの表示を切り替え
shortcut-settings = 設定
shortcut-stop = 生成を停止
shortcut-edit-last = 直前のメッセージを編集
shortcut-title = キーボードショートカット
settings-theme-label = テーマ
settings-text-size-label = 文字サイズ
settings-text-size-hint = Ctrl+= / Ctrl+- / Ctrl+0
shortcut-text-increase = 文字を大きくする
shortcut-text-decrease = 文字を小さくする
shortcut-text-reset = 文字サイズをリセット
settings-instructions = カスタム指示
settings-instructions-desc = あなたについて、またどのように応答してほしいかをアシスタントに伝えます。
settings-instructions-enabled = カスタム指示を有効にする
settings-instructions-about = アシスタントに知っておいてほしいことは何ですか?
settings-instructions-response = アシスタントにどのように応答してほしいですか?
feedback-good = 良い回答
feedback-bad = 改善が必要な回答
feedback-comment = どこを改善できますか?
blocks-unit-chars = 文字
blocks-unit-items = 項目
blocks-unit-results = 件
blocks-unit-sources = ソース

# #3363 — suite audit: explicit empty/denied/unavailable states and mobile recovery.
assistant-auth-retry = ワークスペースに再接続しています。自動的に再試行します。接続を確認してください。

# #3363 — suite audit: explicit empty/denied/unavailable states and mobile recovery.
assistant-title = アシスタント
