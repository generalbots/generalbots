# =============================================================================
# General Bots — ja — Chat
#
# Split from ui.ftl (#2087). English is the source of truth: author keys in
# botlib/locales/en/ and never define the same key in two files.
# =============================================================================

# -----------------------------------------------------------------------------
# Chat
# -----------------------------------------------------------------------------
chat-title = チャット
chat-placeholder = メッセージを入力してください...
chat-send = 送信
chat-new-conversation = 新しい会話
chat-history = チャット履歴
chat-clear = チャットをクリアする
chat-export = チャットのエクスポート
chat-typing = { $name } が入力中です...
chat-online = オンライン
chat-offline = オフライン
chat-last-seen = 最後に見たもの { $time }
chat-mention-title = 参照エンティティ
chat-mention-placeholder = メッセージ... (メンションするには @ を入力してください)
chat-mention-search = エンティティを検索...
chat-mention-no-results = 結果が見つかりませんでした
chat-mention-type-hint = 入力: 検索するには

# Additional Chat translations
chat-camera = カメラ
chat-camera-title = 写真を撮る
chat-camera-capture = 撮影
chat-camera-cancel = キャンセル
chat-camera-sent = 写真を送信しました。
chat-camera-denied = カメラの許可が拒否されました。写真を撮るには、システム設定でデスクトップアプリのカメラアクセスを許可してください。
chat-camera-missing = このデバイスにカメラが見つかりません。
chat-camera-error = カメラを起動できませんでした。
chat-camera-unsupported = このデスクトップアプリはカメラへのアクセスを提供していません。
voice-mode-title = 音声会話
voice-mode-listening = 聞き取り中… 自然に話してください
voice-mode-thinking = 考え中…
voice-mode-speaking = 話しています…
voice-mode-idle = 音声会話
voice-mode-end = 音声会話を終了
chat-message-placeholder = メッセージ...

# Chat message controls and notices
chat-copy-message = メッセージをコピー
chat-copied = コピーしました
chat-message-copied = メッセージをコピーしました
chat-copy-failed = コピーに失敗しました
chat-listen-tts = 読み上げ (TTS)
chat-listen-message = このメッセージを読み上げる
chat-image-unavailable = 画像を利用できません
chat-open = 開く
chat-expand = 展開
chat-collapse = 折りたたむ
chat-preview = プレビュー
chat-consent-affected-count = 影響を受けるレコード
chat-consent-project = プロジェクト
chat-consent-scope = スコープ
chat-consent-operation = 操作
chat-consent-intent = 意図
chat-consent-vibe-declined = 拒否されました — このプロジェクトの実行は開始されていません。
chat-consent-vibe-expired = この同意リクエストの期限が切れたため、実行は開始されていません。再試行するにはもう一度リクエストしてください。
chat-consent-vibe-not-approved = このリクエストを承認できませんでした（期限切れの可能性があります）。実行は開始されていません。
chat-consent-vibe-project-changed = レビュー後に選択プロジェクトが変更されたため、実行は開始されていません。
chat-consent-vibe-missing-intent = レビューされたリクエストに意図がないため、実行は開始されていません。
chat-consent-vibe-chat-unavailable = 実行を確認するためにチャットを利用できないため、実行は開始されていません。
chat-consent-vibe-run-checking = 実行 #{ $id } — 状態を確認中…
chat-consent-vibe-run-queued = 実行 #{ $id } — キュー待ち
chat-consent-vibe-run-waiting = 実行 #{ $id } — 同意待ち
chat-consent-vibe-run-running = 実行 #{ $id } — 実行中
chat-consent-vibe-run-completed = 実行 #{ $id } — 完了
chat-consent-vibe-run-failed = 実行 #{ $id } — 失敗
chat-consent-vibe-run-cancelled = 実行 #{ $id } — キャンセル済み
chat-consent-vibe-run-unknown = 実行 #{ $id } — 状態を取得できません。Run Logger を開いてください
chat-consent-vibe-run-stale = 実行 #{ $id } — 状態を取得できません。Run Logger を開いてください
chat-consent-open-run-logger = Run Logger を開く
chat-close-preview = プレビューを閉じる
chat-preview-load-failed = プレビューを読み込めませんでした。
chat-attachment-owner-unrecorded = このファイルは添付ファイルの所有者が記録される前にアップロードされたため、プレビューもダウンロードもできません。もう一度アップロードして開いてください。
chat-show-more = もっと見る
chat-show-less = 表示を減らす
chat-tool = ツール
chat-param = パラメータ
chat-params = パラメータ
chat-tool-result = ツール結果
chat-retry = 再試行
chat-open-as-document = ドキュメントとして開く
chat-show-more-history = さらに表示…
chat-disconnected-reconnecting = チャットが切断されました。再接続中...
chat-connect-retrying = チャットサーバーに接続できません。再試行中...
chat-connection-lost = 接続が失われました。再接続を試みています...
chat-attachment-sent = 添付ファイルを送信しました: 
chat-attachments-sent = 添付ファイルを送信しました: 
chat-message-not-delivered = メッセージが配信されませんでした — 再接続中
chat-attachment-read-failed = 添付ファイルを読み取れませんでした。もう一度添付してください。
chat-attachment-queued = まもなく接続が戻ります — 添付ファイルをキューに追加しました
chat-reconnecting-queued = 再接続中 — 接続が戻るとメッセージが送信されます。
chat-bot-private-signin = このボットは非公開です — 続行するにはサインインしてください
chat-approved-plan = 承認されたプラン: 
chat-retrying-attachment = 添付ファイルを再試行中
chat-expanded-preview = 拡大プレビュー

# #2362 — chat code/artifact control labels
chat-code-show-all = Show all
chat-code-lines = lines
chat-artifact-save-drive = Save to Drive
chat-artifact-download-svg = Download SVG
chat-artifact-download-png = Download PNG
chat-artifact-open-canvas = Open in Canvas
chat-artifact-folder = Folder (optional)
chat-artifact-kind-markdown = Markdown document
chat-artifact-kind-html = HTML page
chat-artifact-kind-code = Code
chat-artifact-words = words

# #2362 — attachment action label
chat-open-in-app = Open in app
# Assistant-look chat: transcript export and answer feedback
chat-export-actions = 会話の操作
chat-export-md = 会話をMarkdownでエクスポート
chat-export-print = 印刷またはPDFとして保存
chat-export-done = 会話をエクスポートしました
chat-export-empty = まだエクスポートする内容がありません
chat-export-untitled = 会話
chat-export-user = あなた
chat-export-assistant = アシスタント
chat-feedback-label = 回答への評価
chat-feedback-good = 良い回答
chat-feedback-bad = 良くない回答
chat-feedback-comment = どこを改善できますか？
chat-feedback-send = 送信
chat-staged-files = 添付ファイル
chat-staged-close = プレビューを閉じる
chat-camera-waiting = Waiting for the camera to start…
chat-camera-waiting-frames = Permission granted; waiting for video frames
chat-camera-ready = Camera ready. Take the photo or cancel.
chat-camera-started = Camera started — tap Take photo.
chat-camera-no-device = no video device
chat-camera-device = video device
chat-camera-no-frames = The camera preview did not start. Choose a photo from the system picker instead.
chat-camera-timeout = The camera did not answer. Choose a photo from the system picker instead.

# Chat engineer status strip (#2342)
chat-status-bot = ボット
chat-status-session = セッション
chat-status-model = モデル
chat-status-state = 状態
chat-status-no-session = —
chat-status-copy-session = セッションIDをコピー
chat-status-copied = コピーしました
chat-status-idle = 待機中
chat-status-streaming = ストリーミング
chat-status-thinking = 思考中
chat-status-error = エラー
chat-status-stopped = 停止

chat-response-ready = 応答の準備ができました
chat-response-started = アシスタントが応答しています
chat-tool-result-ready = ツールの結果を利用できます

# semantic i18n key (#2542)
chat-no-suggestions-available = 利用可能な提案はありません

# #4734 — deterministic sample chat fixture suggestions (no external model)
chat-fixture-suggestion-notes = サンプルメモを要約する
chat-fixture-suggestion-tool = サンプルワークスペースのツールを実行する
chat-fixture-tool-description = 外部モデルを使わずに、決定論的なサンプルワークスペースツールがローカルで応答することを確認します。

# semantic i18n key (#2542)
chat-start-conversation = 会話を開始

# semantic i18n key (#2542)
chat-empty-hint = 下にメッセージを入力するか音声入力を使用してください

# semantic i18n key (#2542)
chat-no-conversations-yet = まだ会話はありません

# semantic i18n key (#2542)
chat-context-label = コンテキスト:

# semantic i18n key (#2542)
chat-select-context = コンテキストを選択...

# semantic i18n key (#2542)
chat-no-contexts-configured = 設定されたコンテキストはありません

# semantic i18n key (#2542)
projector-title = コンテンツビューア

# semantic i18n key (#2542)
projector-loading-content = コンテンツを読み込み中...

# semantic i18n key (#2542)
projector-slide-info = スライド 1 / 1

# semantic i18n key (#2542)
projector-code-info = code.rs

# Projector viewer control (#2542)
chat-projector-rotate = 回転
projector-input-destination = コンテンツビューア

# -----------------------------------------------------------------------------
# #2328 — loading / empty / error state copy
# -----------------------------------------------------------------------------
chat-empty-title = 会話を始めましょう
chat-empty-desc = 下にメッセージを入力するか、ボットの候補から選んでください。
chat-empty-action = 最初のメッセージを書く

chat-empty-plan = 目標を計画
chat-plan-goal-title = 目標を計画
chat-plan-goal-context = 目標計画
chat-plan-goal-prompt = 目標を具体的な手順に分解しましょう
chat-plan-goal-question = どの目標を分解しますか？
chat-plan-goal-open = Chat で計画
chat-plan-goal-unavailable = 現在 Chat で目標計画を利用できません。下書きは保持されています。

# -----------------------------------------------------------------------------
# #2342 — chat engineer UX: slash commands, help, inspect/copy-markdown
# -----------------------------------------------------------------------------
chat-cmd-menu-title = Commands
chat-cmd-help = Show keyboard shortcuts
chat-cmd-new = Start a new conversation
chat-cmd-clear = Clear this conversation
chat-cmd-stop = Stop generating
chat-stop = 停止
chat-cmd-failed = Command failed
chat-help = Keyboard shortcuts
chat-inspect = Inspect
chat-inspect-title = Message details
chat-inspect-sender = Sender
chat-inspect-id = Message id
chat-inspect-no-id = none
chat-inspect-length = Characters
chat-copy-markdown = Copy as Markdown
chat-copied-markdown = Copied as Markdown

# Model attribution on each bot answer
chat-model-written-by = 回答を作成したモデル:

# Assistant parity in chat
assistant-parity-block-allow = 許可する
assistant-parity-block-allowed = 許可しました
assistant-parity-block-api-command = API コマンド
assistant-parity-block-attachment-read = 添付ファイルを読み取り
assistant-parity-block-chars = 文字
assistant-parity-block-command = コマンド
assistant-parity-block-decision-failed = 決定を記録できませんでした
assistant-parity-block-denied = 拒否しました
assistant-parity-block-deny = 拒否する
assistant-parity-block-detail = 詳細
assistant-parity-block-drive-list = ドライブ一覧
assistant-parity-block-drive-read = ドライブのファイルを読み取り
assistant-parity-block-drive-search = ドライブ検索
assistant-parity-block-elapsed = 経過時間
assistant-parity-block-error = エラー
assistant-parity-block-file = ファイル
assistant-parity-block-kb-search = ナレッジ検索
assistant-parity-block-notice = お知らせ
assistant-parity-block-path = パス
assistant-parity-block-permission = 権限を要求しました
assistant-parity-block-query = クエリ
assistant-parity-block-read = 読み取り
assistant-parity-block-reason = 理由
assistant-parity-block-result = 結果
assistant-parity-block-retry = 再試行
assistant-parity-block-seconds = 秒
assistant-parity-block-size = サイズ
assistant-parity-block-status-done = 完了
assistant-parity-block-status-failed = 失敗
assistant-parity-block-status-needs-you = あなたの操作が必要です
assistant-parity-block-status-running = 実行中
assistant-parity-block-step = 手順
assistant-parity-block-thinking = 考え中
assistant-parity-block-tool = ツール
assistant-parity-block-tool-run = ツール実行
assistant-parity-block-total = 合計
assistant-parity-block-truncated = 切り詰め
assistant-parity-block-type = 種類
assistant-parity-block-yes = はい
chat-parity-attach-title = 添付ファイルのプレビュー
chat-parity-attach-unavailable = 内容を表示できません。ダウンロードして開いてください。
chat-parity-attach-download-failed = 添付ファイルをダウンロードできませんでした。
chat-parity-model-tiers = 自動と段階
chat-parity-model-accounts = プロバイダーアカウント
chat-parity-model-local = ローカルと無料
chat-drive-parity-attaching = 添付中...
chat-drive-parity-cancel = キャンセル
chat-drive-parity-close = 閉じる
chat-drive-parity-copy-failed = リンクをクリップボードにコピーできませんでした。
chat-drive-parity-delete = 削除
chat-drive-parity-deleted = 削除しました
chat-drive-parity-delete-failed = ファイルを削除できませんでした。
chat-drive-parity-delete-question = このファイルを削除しますか？
chat-drive-parity-delete-title = ファイルの削除
chat-drive-parity-deleting = 削除中...
chat-drive-parity-download = ダウンロード
chat-drive-parity-download-failed = ファイルをダウンロードできませんでした。
chat-drive-parity-downloading = ダウンロード中...
chat-drive-parity-link-copied = リンクをクリップボードにコピーしました
chat-drive-parity-link-creating = リンクを作成しています...
chat-drive-parity-link-denied = このファイルを共有する権限がありません。
chat-drive-parity-link-failed = 共有リンクを作成できませんでした。
chat-drive-parity-more = その他の操作
chat-drive-parity-new-name = 新しい名前
chat-drive-parity-preview = プレビュー
chat-drive-parity-preview-failed = ファイルをプレビューできませんでした。
chat-drive-parity-previewing = プレビューを開いています...
chat-drive-parity-rename = 名前を変更
chat-drive-parity-renamed = 名前を変更しました
chat-drive-parity-rename-failed = ファイルの名前を変更できませんでした。
chat-drive-parity-rename-title = ファイル名の変更
chat-drive-parity-renaming = 名前を変更中...
chat-drive-parity-share-link = 共有リンクをコピー
chat-drive-parity-unavailable = この導入ではこの操作は利用できません。
chat-drive-parity-use-in-chat = 会話で使用
chat-drive-parity-versions = バージョン履歴
chat-drive-parity-versions-denied = このファイルの履歴を表示する権限がありません。
chat-drive-parity-versions-empty = 以前のバージョンはありません。上書きするとバージョンが保存されます。
chat-drive-parity-versions-failed = バージョン履歴を読み込めませんでした。
chat-drive-parity-versions-loading = バージョンを読み込んでいます...
chat-drive-parity-versions-restore = 復元
chat-drive-parity-versions-restore-denied = このバージョンを復元する権限がありません。
chat-drive-parity-versions-restore-failed = このバージョンを復元できませんでした。
chat-drive-parity-versions-restored = バージョンを復元しました
chat-drive-upload = アップロード
chat-drive-upload-done = { $count } 件のファイルを Drive にアップロードしました。
chat-drive-upload-error-forbidden = このフォルダーには書き込めません。所有者に編集権限を依頼してください。
chat-drive-upload-error-network = サーバーに接続できませんでした。接続を確認して、もう一度お試しください。
chat-drive-upload-error-read = このコンピューターはファイルを読み取れませんでした。
chat-drive-upload-error-rejected = サーバーがファイルを拒否しました: { $detail }
chat-drive-upload-error-server = サーバーがファイルを保存できませんでした。しばらくしてからもう一度お試しください。
chat-drive-upload-error-too-large = サーバーがファイルを拒否しました: Drive のアップロード上限を超えています。
chat-drive-upload-error-unauthorized = セッションの有効期限が切れました。ファイルをアップロードするには再度サインインしてください。
chat-drive-upload-failed = { $count } 件のファイルをアップロードできませんでした:
chat-drive-upload-partial = { $total } 件中 { $done } 件をアップロードしました。未アップロード:
chat-drive-upload-progress = { $done } / { $total } をアップロード中: { $name }
chat-drive-upload-rejected = { $name } は { $size } です。Drive の上限は 1 ファイル { $max } MB です。
chat-parity-agent-does = エージェントが実行します
chat-parity-back = 戻る
chat-parity-checked-now = たった今確認しました
chat-parity-close = 閉じる
chat-parity-coming-soon = 近日公開
chat-parity-cost-contract = 契約によります
chat-parity-cost-free = 無料
chat-parity-cost-free-limit = 無料（利用制限あり）
chat-parity-cost-sub = サブスクリプション
chat-parity-cuda-no = 適切なGPUが見つかりません
chat-parity-cuda-yes = グラフィックカードを検出
chat-parity-depends-agent = エージェントに依存
chat-parity-driver = ドライバー
chat-parity-engine = 使用中のエンジン
chat-parity-feature-docs = ドキュメント
chat-parity-feature-ocr = 画像内の文字
chat-parity-feature-photos = 写真とグラフ
chat-parity-feature-web = ウェブ検索
chat-parity-features = 有効な機能
chat-parity-gains = メリット
chat-parity-go-agent = エージェントの提供者へ
chat-parity-go-ext = 外部プロバイダーへ
chat-parity-go-net = 組織内ネットワークに残る
chat-parity-go-server = 設定したサーバーへ
chat-parity-guide = どれを選べばよいですか？
chat-parity-guide-sub = 2つの質問に答えてください。
chat-parity-in-use = 使用中
chat-parity-load-failed = 情報を読み込めませんでした。
chat-parity-loading = 読み込み中...
chat-parity-machine = このコンピューター
chat-parity-machine-ok = このコンピューター: %d、%v GB
chat-parity-machine-slow = 適切なグラフィックカードがありません。動作は遅くなります
chat-parity-need-acp = エージェントをインストールしてサインインしてください
chat-parity-need-free = 不要
chat-parity-need-local = 6GB以上のグラフィックカードと4〜6GBのダウンロード
chat-parity-need-own = サーバーアドレスとキー
chat-parity-no-read = 読み取りません
chat-parity-no-work = 動作しません
chat-parity-none-found = 見つかりません
chat-parity-not-yet = まだ
chat-parity-only-net = ネットワーク内のサーバーのみ
chat-parity-optional = 任意。オンにすると有効
chat-parity-pick = オプションを選択してください
chat-parity-priv-ext = 会話は外部ホスト（%h）に送信されます。
chat-parity-priv-local = 会話はこのコンピューター内に留まります。
chat-parity-priv-net = 会話は組織のサーバー（%h）に送信されます。
chat-parity-privacy = プライバシー
chat-parity-q1 = 書いた内容はこのコンピューター外に出てもよいですか？
chat-parity-q1-help = 機密情報や個人情報を考えてください。
chat-parity-q1-no = いいえ、ここに残す必要があります
chat-parity-q1-no-desc = ローカル処理のみ許容されます。
chat-parity-q1-yes = はい、外出してもよい
chat-parity-q1-yes-desc = 外部サービスで処理される可能性があります。
chat-parity-q2-no = いいえ、またはわかりません
chat-parity-q2-no-desc = 会社のサーバーやキーがありません。
chat-parity-q2-open = 組織はAIサーバーまたはキーを提供していますか？
chat-parity-q2-open-help = わからなければITに確認してください。
chat-parity-q2-secret = 組織は外部AIを許可していますか？
chat-parity-q2-secret-help = 一部のポリシーでは外部サービスが禁止されています。
chat-parity-q2-secret-no-desc = 外部AIは許可されていません。
chat-parity-q2-secret-yes-desc = 外部AIは許可されています。
chat-parity-q2-yes = はい
chat-parity-q2-yes-desc = 会社のサーバーやキーがあります。
chat-parity-reads = 読み取り
chat-parity-ready = 準備完了
chat-parity-rec-free = 無料モデルから始めましょう。設定不要です。機密性の高い内容はローカルを選んでください。
chat-parity-rec-local = このコンピューターを使ってください。情報は外に出ず、GPUもあります。
chat-parity-rec-local-slow = ローカルモデルに適したGPUがありません。組織内のサーバーを使用してください。
chat-parity-rec-local-tight = ローカルモデルは動作しますが、このGPUでは遅い可能性があります。
chat-parity-rec-own = 組織のサーバーまたはキーを使用してください。コストと制限は契約によります。
chat-parity-rec-own-net = データを守るため、組織内ネットワークのサーバーを使用してください。
chat-parity-restart = 最初からやり直す
chat-parity-retry = 再試行
chat-parity-row-cost = コスト
chat-parity-row-docs = ドキュメント
chat-parity-row-needs = 必要なもの
chat-parity-row-ocr = 画像内の文字
chat-parity-row-offline = オフライン
chat-parity-row-photos = 写真とグラフ
chat-parity-row-privacy = あなたのテキスト
chat-parity-row-web = ウェブ検索
chat-parity-rule = ルール
chat-parity-show-me = 有効化方法を見る
chat-parity-stay-here = このコンピューターに残る
chat-parity-step = 質問 %n / 2
chat-parity-sub-acp = エージェントのサブスクリプション
chat-parity-sub-free = すぐ使える
chat-parity-sub-local = プライベートでオフライン
chat-parity-sub-own = 組織のもの
chat-parity-suggested = 推奨
chat-parity-system-memory = システムメモリ
chat-parity-verdict-bad-gpu = 適切なグラフィックカードなし
chat-parity-verdict-bad-gpu-long = CUDA対応のNVIDIA GPUが見つかりません。ローカルモデルはCPUで動作し、回答に数分かかることがあります。情報をネットワーク内に保つには組織のサーバーをご利用ください。
chat-parity-verdict-capacity = このGPUは最大%vのVRAMを必要とするモデルを実行できます。
chat-parity-verdict-good = 快適
chat-parity-verdict-low-vram = VRAMが不足したGPU（%v）
chat-parity-verdict-low-vram-long = このGPUのVRAMは%vですが、最小のローカルモデルは%m必要です。
chat-parity-verdict-mid = 余裕は少ないが利用可
chat-parity-verdict-none = このコンピューターを確認できませんでした
chat-parity-video-memory = VRAM
chat-parity-where = エンジンを選択
chat-parity-where-acp = エージェント (ACP)
chat-parity-where-free = 無料モデル
chat-parity-where-local = このコンピューター上
chat-parity-where-own = 独自サーバーまたはキー
chat-parity-where-sub = アシスタントの4つの利用方法を比較できます。クリックすると詳細と有効化方法を表示します。
chat-parity-works = 動作します
chat-parity-workshop = アシスタント工房
chat-parity-workshop-lead = アシスタントがどこでどのように考えるかを調整します。
chat-parity-workshop-title = アシスタント工房
chat-parity-graphics-card = グラフィックカード

# --- #2921 missing keys added to every locale catalogue ---
chat-confirm-title = 操作を確認
chat-confirm-unavailable = 確認を利用できません
chat-copy = コピー
chat-delete = 削除
chat-delete-message-confirm = このメッセージを会話から削除しますか？
chat-delete-title = メッセージを削除
chat-edit = 編集
chat-edit-answer = メッセージを編集
chat-edit-cancel = キャンセル
chat-edit-save = 保存
chat-edit-saved = 回答を更新しました
chat-edit-undo = 元に戻す
chat-edit-unavailable = ここでは編集できません
chat-message-actions = メッセージの操作
chat-regenerate = 再生成
chat-regenerate-no-source = 再生成する以前のユーザーメッセージがありません
chat-regenerate-unavailable = このターンは再生成できません
chat-voice-capture-silent = 音声が検出されませんでした
chat-voice-duplex-audio = 音声
chat-voice-duplex-closed = 音声セッションが終了しました
chat-voice-duplex-connect = 音声を接続
chat-voice-duplex-connected = 音声が接続されました
chat-voice-duplex-disabled = 音声が無効です
chat-voice-duplex-error = 音声エラー
chat-voice-duplex-fallback = テキストに切り替えます
chat-voice-duplex-live = ライブ音声
chat-voice-duplex-lost = 接続が失われました
chat-voice-duplex-timeout = 音声セッションがタイムアウトしました
chat-voice-duplex-unavailable = 音声を利用できません
chat-voice-mic-failed = マイクを利用できません
chat-web-title = ウェブ検索
voice-mode-connecting = 接続中...
voice-mode-fallback-idle = 待機中
voice-mode-fallback-listening = 聞き取り中
voice-mode-fallback-speaking = 話している
voice-mode-fallback-thinking = 考え中
voice-mode-live-listening = 聞き取り中
voice-mode-live-ready = 準備完了
voice-mode-live-speaking = 話している

# gbgov assistant parity: busy-send and actionable engine refusals (#2563)
chat-busy-send-head = 回答を作成中です
chat-busy-send-text = 回答が完了するまで待つか、停止して今すぐメッセージを送信してください。
chat-busy-send-wait = 待ち続ける
chat-busy-send-stop = 停止して送信
chat-engine-error-not-linked = %label アカウントが接続されていません。別のモデルを選ぶか、設定でアカウントを接続してください。
chat-engine-error-switch-off = この会話では %label のエージェント切り替えをオンにする必要があります。
chat-engine-error-unavailable = サブスクリプション エージェントはこのコンピューターでは利用できません。別のモデルを選んでください。
chat-engine-error-model-unavailable = モデル %model は %label では利用できません。別のモデルを選んでください。
chat-engine-error-workspace-failed = エージェントの仮想マシンを起動できませんでした。状態を確認して、もう一度お試しください。
chat-engine-error-account-model-off = モデル %model は %label で有効になっていません。別のモデルを選んでください。
chat-engine-error-free-unavailable = 無料モデルは現在利用できません。しばらくしてから再試行するか、別のモデルを選んでください。
chat-engine-error-limit-reached = %label のプラン使用量の上限に達しました。%when 別のモデルを選んでください。
chat-engine-error-unsafe-version = %label (%version) は操作前に許可を求めなかったためブロックされました。別のモデルを選んでください。
chat-engine-error-choose-model = 別のモデルを選ぶ
chat-engine-error-back-at = %when に戻ります。

# #3007 — region name for the chat composer
chat-message-composer = メッセージ入力欄

# -----------------------------------------------------------------------------
# Connect a provider from the conversation (#3289)
# -----------------------------------------------------------------------------
chat-connect-title = 連携を接続
chat-connect-title-name = { $name } を接続
chat-connect-loading = プロバイダーの項目を読み込んでいます…
chat-connect-unsupported = このプロバイダーはまだチャットから接続できません。設定には「連携」アプリを開いてください。
chat-connect-no-workspace = 有効なボットを持つワークスペースがまだないため、認証情報の保存先がありません。
chat-connect-unavailable = 連携カタログが応答しませんでした。続けるには「連携」アプリを開いてください。
chat-connect-invalid = 値が拒否されました。項目を確認して再試行してください。
chat-connect-expired = セッションの有効期限が切れました。もう一度サインインして再試行してください。
chat-connect-forbidden = このワークスペースではこのプロバイダーを接続できません。
chat-connect-exists = このプロバイダーはすでに接続されています。
chat-connect-vault = 認証情報の保管庫が利用できません。何も保存されていません。しばらくしてから再試行してください。
chat-connect-missing = 入力してください: { $list }
chat-connect-storing = 認証情報を保存しています…
chat-connect-display-name = { $name } の接続
chat-connect-failed = 接続を作成できませんでした。再試行してください。
chat-connect-submit = 安全に接続
chat-connect-submit-done = 接続済み
chat-connect-done = 接続しました。接続 { $id } は準備完了です。
chat-connect-done-plain = 接続して準備完了。
chat-connect-oauth = このプロバイダーは独自の同意画面で接続します。ここにキーは入力しません。
chat-connect-authorize = { $name } を認可
chat-connect-cancel = キャンセル
chat-connect-cancelled = 接続のセットアップをキャンセルしました。何も保存されていません。
chat-connect-forbidden-role = あなたのロール（{ $role }）では、このワークスペースで連携を接続できません。管理者に依頼してください。
chat-connect-verifying = 接続を確認しています…
chat-connect-verified = 接続を作成しました。最後のテスト状態: { $status }。
chat-connect-verify-failed = 確認に失敗しました（{ $status }）。何も保持されていません。もう一度お試しください。
chat-connect-verify-unavailable = 接続は作成されましたが、確認を実行できませんでした。チャットで続行してください。
chat-connect-unverified = 未確認
chat-connect-continue = { $name } の接続の準備ができました（確認: { $status }）。元のリクエストを続行してください: { $request }
chat-connect-continue-plain = { $name } の接続の準備ができました（確認: { $status }）。次のステップに進んでください。
chat-connected-status = 接続済み

# #3228 — conversational AutoTask draft consent card (chat-goals.js).
chat-autotask-draft-title = AutoTask の下書き
chat-autotask-draft-goal = 紐付け先
chat-autotask-draft-program = プログラムのソース
chat-autotask-draft-actions = 下書きの操作
chat-autotask-draft-approve = 承認
chat-autotask-draft-edit = 編集
chat-autotask-draft-discard = 破棄
chat-autotask-draft-save = 下書きを更新
chat-autotask-draft-cancel-edit = 編集をキャンセル
chat-autotask-draft-editor-hint = プログラムを編集します。保存すると新しい下書きになります。
chat-autotask-draft-edit-hint = 新しい下書きです。紐付けるには再度承認してください。
chat-autotask-draft-approved = プログラムを承認して紐付けました。最初のチェックポイントが予定されています。
chat-autotask-draft-saved = プログラムを承認して保存しました。
chat-autotask-draft-discarded = 下書きを破棄しました。保存されたものはありません。
chat-autotask-draft-expired = この下書きは期限切れです。承認する前に新しい下書きを依頼してください。
chat-autotask-draft-bound = この主要な結果にはすでに実行中の AutoTask があります。
chat-autotask-draft-refused = プログラムは拒否されました。解析できません。
chat-autotask-draft-forbidden = この主要な結果にプログラムを紐付ける権限がありません。
chat-autotask-draft-repo-required = このボットにはリポジトリがないため、プログラムを保存できません。
chat-autotask-draft-failed = 承認を送信できませんでした。もう一度お試しください。
chat-autotask-draft-open-runs = 「実行」タブを開く
chat-drive-parity-share-link-title = 共有リンク
chat-drive-parity-copy-link = リンクをコピー

# -----------------------------------------------------------------------------
# OAuth return banner (#3289): provider connection outcome
# -----------------------------------------------------------------------------
chat-oauth-connected = プロバイダーへの接続に成功しました。
chat-oauth-not-completed = プロバイダーへの接続が完了しませんでした。
chat-oauth-retry = 再試行

# #3465 — 送信も下書きの消失もせずに選択内容をチャットへ引き継ぐ
selection-context-label = { $app } · { $type } · { $title }
selection-context-remove = コンテキストを削除
selection-context-announce = コンテキストを追加しました: { $title }。下書きは保持されています。
selection-context-cleared = コンテキストを削除しました。
selection-prefill-line = [コンテキスト: { $app } · { $type } · { $title } · #{ $id }]
selection-type-text = テキスト
selection-type-item = 項目

# #3490 — ask about a message without losing the draft
chat-ask-about = このメッセージについて質問
chat-ask-about-context = {author} について:「{excerpt}」
chat-ask-about-unavailable = このメッセージは利用できません。
chat-ask-about-audience = 対象: {audience}
chat-ask-about-jump = メッセージに戻る
chat-ask-about-remove = 引用を削除
chat-ask-about-insert = 質問を挿入
chat-ask-about-removed = 引用を削除しました。
chat-ask-about-added = 引用を追加しました。下書きは保持されています。
chat-ask-about-reply = 返信の引用を追加しました。下書きは保持されています。
chat-ask-about-question = このメッセージはどういう意味ですか？

chat-ask-about-notes-included = Speaker notes included
chat-ask-about-notes-remove = Remove speaker notes
chat-ask-about-notes-remove-short = Remove
chat-ask-about-notes-removed = Speaker notes removed.
chat-ask-about-notes-added = Speaker notes added to the draft. Nothing is sent.
chat-reply = 返信
chat-you = あなた
chat-assistant = アシスタント
chat-this-conversation = この会話
chat-message = メッセージ
chat-ask-about-notes-label = Speaker notes (private draft):
chat-controls-web-hint = 最新情報の取得にウェブ検索を使用

# #3707 — チャット応答オプション
chat-controls-options = オプション
chat-controls-summary-web = ウェブ
chat-controls-summary-agent = エージェント
chat-controls-summary-live = ライブ
chat-controls-summary-fast = 高速
chat-controls-model-section = モデルと送信先
chat-controls-model-change = モデルを変更
chat-controls-model-unknown = モデル未読み込み
chat-controls-response-section = 回答設定
chat-controls-web-label = ウェブ検索
chat-controls-agent-label = エージェント（VM）
chat-controls-agent-hint = ワークスペース/VM での実行を許可
chat-controls-live-label = ライブ生成
chat-controls-live-hint = UI ヒントでアプリ（ドキュメント/キャンバス）内に生成
chat-controls-media-label = メディアの種類
chat-controls-media-hint = 希望する出力/成果物
chat-controls-usage-section = 使用量と速度
chat-controls-tools-section = その他のツール

# Chat header / app chrome (#3987)
chat-conversation-untitled = タイトルなしの会話
chat-conversation-active = アクティブな会話: { $title }
chat-conversation-clear = コンテキストをクリア
chat-conversation-cleared = 会話のコンテキストをクリアしました
chat-conversation-copy-link = リンクをコピー
chat-conversation-delete = 削除
chat-conversation-delete-confirm = この会話を削除しますか？
chat-conversation-delete-failed = 会話を削除できませんでした
chat-conversation-delete-title = 会話を削除
chat-conversation-delete-unavailable = 確認ダイアログを利用できません
chat-conversation-deleted = 会話を削除しました
chat-conversation-export-json = トランスクリプトをエクスポート (.json)
chat-conversation-export-md = トランスクリプトをエクスポート (.md)
chat-conversation-exported = 会話をエクスポートしました
chat-conversation-link-copied = 会話のリンクをコピーしました
chat-conversation-link-copy-failed = リンクをコピーできませんでした
chat-conversation-menu = 会話メニュー
chat-conversation-rename = 名前を変更
chat-conversation-rename-failed = 会話の名前を変更できませんでした
chat-conversation-renamed = 会話の名前を変更しました
chat-conversation-title = 会話のタイトル
chat-parity-where-browser = ブラウザー拡張 · 無料 AI
chat-parity-sub-browser = ペア設定済みのブラウザー拡張
chat-parity-browser-title = ブラウザー拡張 · 無料 AI
chat-parity-browser-desc = ブラウザー拡張が無料プロバイダーを接続します。認証情報はブラウザーに残り、プロンプトは選択したプロバイダーにのみ送られます。
chat-parity-browser-connected = ブラウザー拡張が接続されています。
chat-parity-browser-unpaired = このアカウントではブラウザー拡張が接続されていません。
chat-parity-browser-connect = 設定 → AI アカウントを開く
chat-parity-browser-no-models = ブラウザー拡張から有効なプロバイダーやモデルが通知されていません。
chat-parity-browser-use = チャットで使用
chat-parity-browser-used = チャットはブラウザー拡張のモデル {model} を使用します。
chat-parity-browser-error = ブラウザー拡張を確認できませんでした: {error}
chat-parity-browser-auto = 自動（拡張が選択）
chat-parity-need-browser = 有効なプロバイダーを持つペア設定済みの General Bots ブラウザー拡張
chat-parity-go-browser = ブラウザー拡張で有効なプロバイダーに送信されます

# #4302 — deterministic Tasks deadline chat turns.
tasks-chat-no-date = No deadline
tasks-chat-read-only = Read-only: 0 sends, 0 writes, 0 AutoTask executions.
tasks-chat-status-title = Overdue tasks ({count}) — {scope}
tasks-chat-status-empty = No matching tasks.
tasks-chat-open-task = Open task
tasks-chat-has-more = More tasks exist; narrow the scope to see the rest.
tasks-chat-ambiguous-project = More than one project matches ({names}). Which project should I use? No change was made.
tasks-chat-scope-required = Select a task, project or owner before listing deadlines. I will not default to the whole branch. No change was made.
tasks-chat-scope-mine = my tasks
tasks-chat-scope-project = project tasks
tasks-chat-ambiguous-task = Several tasks match that title ({count}). Select or name the task by ID; nothing was changed.
tasks-chat-select-task = Select a task first (or include its task ID). No follow-up policy or transfer was created.
tasks-chat-preview-title = Follow-up preview — no message sent yet
tasks-chat-preview-owner = Affected owner: {owner}
tasks-chat-unassigned = unassigned
tasks-chat-preview-mode = Mode: {mode} (no transfer)
tasks-chat-preview-timezone = Time zone: {timezone}
tasks-chat-preview-grace = Grace period: {minutes} minutes
tasks-chat-preview-escalation = Escalation path: {path}
tasks-chat-preview-no-escalation = owner, then lead review
tasks-chat-preview-stop = Stop date: {stop}
tasks-chat-preview-no-expiry = until paused or cancelled
tasks-chat-preview-stats = Preview writes: {writes}; sends: {sends}
tasks-chat-preview-actions = Reply "aprovar" to approve this preview, "cancelar" to discard it, or "pausar" to pause later. Approval schedules at most one follow-up for this preview.
tasks-chat-redistribute-title = Redistribution preview — nothing transferred
tasks-chat-redistribute-questions = Unresolved conditions: which task/scope, the backup candidate, and whether a transfer is allowed. Default rule: follow up the current owner first; no automatic transfer without explicit approval.
tasks-chat-redistribute-rule = Proposed rule: trigger {trigger}; grace {grace} business day(s); transfer mode {mode}.
tasks-chat-redistribute-result = Proposed owner: {owner}; eligible backups: {count}; requires approval: {approval}; capacity before → after: {before} → {after}; writes: {writes}; transfers: {transfers}
tasks-chat-none = none
tasks-chat-yes = yes
tasks-chat-no = no
tasks-chat-paused = Follow-up paused. Pending sends are suppressed and the pause is visible in Tasks. No transfer was executed.
tasks-chat-no-preview = No follow-up preview is waiting for approval. No change was made.
tasks-chat-already-approved = This preview is already approved with the same request ID; no duplicate follow-up was scheduled.
tasks-chat-approved = Follow-up policy approved (status: {status}, mode: {mode}). Only this one follow-up rule is bound to request {request}. Confirmed by the service; no transfer was executed.
tasks-chat-cancelled-preview = Preview cancelled. No policy was approved, no message was sent and no transfer was made.
tasks-chat-not-handled = I can list overdue/due-soon tasks read-only, preview a follow-up, or preview redistribution. No change was made.
tasks-chat-failed = The task service did not confirm the operation ({detail}). No success is claimed and nothing was changed.
tasks-chat-working = Checking Tasks…

# #3680 work item / narrow / review strings
chat-conversation-search-label = 会話を検索
chat-conversation-search-placeholder = 会話を検索…
chat-conversation-search-loading = 会話を検索中…
chat-conversation-search-empty = 「{query}」に一致する会話はありません
chat-conversation-search-failed = 会話の検索に失敗しました
chat-conversation-search-open = 会話を開く: {title}
