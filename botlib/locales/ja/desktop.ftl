# General Bots — desktop shell and setup wizard (#2089)

desktop-document-title = General Bots デスクトップ
sidebar-toggle = サイドバーの表示切替
gb-frame-nav-label = ナビゲーション
sidebar-collapsed-chat = チャット
sidebar-collapsed-terminal = ターミナル
sidebar-collapsed-drive = Drive
sidebar-collapsed-settings = 設定
sidebar-collapsed-account = アカウント
setup-welcome-title = General Bots へようこそ
setup-welcome-subtitle = いくつかの簡単な手順ですぐに設定できます
setup-welcome-quick-subtitle = 2 つの簡単な手順で開始
setup-step-llm = LLM プロバイダー
setup-step-profile = ユーザープロフィール
setup-step-bot = ボット設定
setup-step-training = トレーニング
setup-step-ai-model = AI モデル
setup-step-your-name = お名前
setup-choose-provider-title = LLM プロバイダーを選択
setup-choose-provider-subtitle = ボットで使用する AI モデルプロバイダーを選択してください
setup-provider-openai-desc = GPT-4、GPT-3.5 モデル
setup-provider-nvidia-desc = NVIDIA NIM 推論
setup-provider-anthropic-desc = Claude 3、Claude 3.5 モデル
setup-provider-local-desc = llama.cpp、Ollama など
setup-profile-title = あなたに最も当てはまるものは?
setup-profile-subtitle = パーソナライズされた既定値のためにプロフィールの種類を選択してください
setup-profile-developer = 開発者
setup-profile-developer-desc = ボットの構築とデプロイ、BASIC スクリプトの作成
setup-profile-business = ビジネス
setup-profile-business-desc = ワークフローの自動化、XRM の管理
setup-profile-support = サポート
setup-profile-support-desc = カスタマーサービス、チケット管理
setup-bot-title = ボットを設定
setup-bot-subtitle = ボットに名前、目的、必要に応じてテンプレートを指定します
setup-bot-name = ボット名
setup-bot-name-placeholder = マイアシスタント
setup-bot-purpose = ボットの目的
setup-bot-purpose-placeholder = ボットに何をさせたいかを説明してください...
setup-bot-template = ボットテンプレート
setup-optional = (任意)
setup-template-scratch = — ゼロから始める —
setup-name-title = 何とお呼びすればよいですか?
setup-name-subtitle = この名前は会話の中に表示されます
setup-name-label = お名前
setup-name-placeholder = 例: Maria
setup-training-title = ボットをトレーニング
setup-training-subtitle = 初回トレーニング用に .pdf、.xls、.doc ファイルをドロップしてください。Drive にアクセスでき、後で変更できます。
setup-drop-text = ここにファイルをドロップするか、クリックして選択
setup-drop-hint = .pdf、.xls、.doc — 各最大 10MB
setup-select-files = ファイルを選択
setup-file-status-pending = 保留中
setup-file-status-uploading = アップロード中
setup-file-status-done = 完了
setup-file-status-error = エラー
setup-saving = 保存しています...
setup-complete-message = 設定が完了しました!General Bots へようこそ。
setup-failed = 設定に失敗しました: {error}
setup-unknown-error = 不明なエラー
setup-back = 戻る
setup-next = 次へ
setup-finish = 完了
setup-skip = 設定をスキップ
agent-all-apps = すべてのアプリ

# --- Desktop shell panels: versions, accessibility, sidebar, collaboration,
# --- updates, modals and usage (suite/js/*.js) — #2095

versions-component = コンポーネント
versions-version = バージョン
versions-status = 状態
versions-action = 操作
versions-up-to-date = 最新
versions-unknown = 不明
versions-check-update = 更新を確認
versions-checking = 確認しています...
versions-checked = 確認済み
versions-error = エラー
versions-update-available = 更新: { $version }
versions-could-not-load = バージョン情報を読み込めませんでした。
versions-ensure-backend = バックエンドサーバーが実行中であることを確認してください。
versions-retry = 再試行

a11y-chat-conversation = チャットの会話
a11y-chat-messages = チャットメッセージ
a11y-send-message = メッセージを送信
a11y-type-message = メッセージを入力
a11y-keyboard-shortcuts = キーボードショートカット
a11y-shortcut-focus-chat = チャット入力にフォーカス
a11y-shortcut-show-help = このヘルプを表示
a11y-shortcut-escape = モーダルを閉じる / 選択を解除
a11y-shortcut-command-palette = コマンドパレット
a11y-shortcut-privacy = プライバシー設定
a11y-shortcut-scroll-history = チャット履歴をスクロール
a11y-shortcut-navigate = 要素間を移動
a11y-shortcut-activate = フォーカス中の要素を実行
a11y-shortcut-delete-files = 選択したファイルを削除 (Drive)
a11y-shortcut-select-all = すべてのファイルを選択 (Drive)
a11y-shortcut-clipboard = ファイルのコピー / 切り取り / 貼り付け
a11y-shortcut-navigate-up = Drive で上に移動
a11y-shortcut-rename = 選択したファイルの名前を変更

sidebar-locked-conversations = ロックされた会話
sidebar-no-conversations = 会話はまだありません
sidebar-sign-in-conversations = サインインすると会話が表示されます
sidebar-history-unavailable = 履歴を利用できません
sidebar-back-to-conversations = ← 会話に戻る
sidebar-no-locked-conversations = ロックされた会話はありません
sidebar-locked-conversation = ロックされた会話
sidebar-sign-in = サインイン
sidebar-add-pin = PIN を追加

collab-collaborators = 共同編集者 ({ $count })
collab-audience-participant = 参加者
collab-no-one-else = 他の人はここにいません
collab-unavailable = コラボレーションを利用できません
collab-retry = 再試行
collab-follow-title = 共同編集者とフォロー
collab-collaborator-joined = { $name } が参加しました
collab-resync = 見逃した変更を同期しています…

update-available-title = 更新が利用可能 — v{ $version }
update-now = 今すぐ更新
update-later = 後で
update-skip-version = このバージョンをスキップ
update-platform = プラットフォーム: { $name }
update-asset = アセット: { $name }
update-check-failed = 更新の確認に失敗しました: { $error }
update-view-release-notes = リリースノートを表示
update-release-notes-title = リリースノート — v{ $version }
update-no-release-notes = リリースノートはありません。

modal-alert-title = 警告
modal-input-title = 入力

external-save-to = { $target } に保存

usage-title = 使用量とコスト
usage-last-days = 過去 { $days } 日間
usage-loading = 使用量を読み込んでいます…
usage-per-model = モデル別
usage-per-day = 日別
usage-model = モデル
usage-tokens = トークン
usage-messages = メッセージ
usage-cost = コスト
usage-day = 日
usage-days-7 = 7 日間
usage-days-30 = 30 日間
usage-days-90 = 90 日間

pin-close = 閉じる
pin-length-hint = 4〜8 桁
pin-cancel = キャンセル
pin-ok = OK

# --- Collaboration surfaces shared by every suite app: share dialog, activity
# --- trail, conflict banner and version history (suite/js/collab-*.js) — #2095

role-owner = 所有者
role-editor = 編集者
role-commenter = コメント者
role-viewer = 閲覧者

share-request-failed = リクエストに失敗しました ({ $status })
share-warning-title = 共有リンクはまだ到達可能ではありません
share-warning-body = このインストールは localhost からのみ到達可能なため、ここで作ったリンクはどこにも開きません。まず次のいずれかを設定してください:設定 → ネットワークで P2P を有効にする、または共有リンクを独自ドメインに向けます。
share-open-shared-links = 共有リンクを開く
share-open-network = ネットワークを開く
share-invite-people = メンバーを招待
share-anyone-with-link = リンクを知っている人
share-create-link = リンクを作成
share-transfer-ownership = 所有権を移譲
share-transfer = 移譲
share-new-owner-placeholder = 新しい所有者のメール
share-owner-suffix = · 所有者
share-no-people = まだ誰も追加されていません。
share-no-links = 公開リンクはまだありません。
share-copied = コピーしました
share-revoke = 無効化
share-enter-email = メールアドレスを入力
share-enter-new-owner = 新しい所有者のメールアドレスを入力
share-needs-base = 共有リンクを作成する前に、P2P または独自ドメインを設定してください。

activity-title = アクティビティ
activity-request-failed = リクエストに失敗しました ({ $status })
activity-load-more = さらに読み込む
activity-loading = 読み込んでいます…
activity-empty = アクティビティはまだありません
activity-hidden = アクティビティの詳細は文書の分類により非表示です
activity-action-create = が作成しました
activity-action-edit = が編集しました
activity-action-comment = がコメントしました
activity-action-delete = が削除しました
activity-action-resolve = のコメントを解決しました
activity-action-reopen = のコメントを再開しました
activity-action-reaction = がリアクションしました
activity-action-share = が共有しました
activity-action-restore = が復元しました
activity-action-transfer = が移譲しました

conflict-title = 編集の競合
conflict-dismiss = 閉じる
conflict-edited-concurrently = 同時に編集されました ({ $op })
conflict-keep-server = サーバーのバージョンを保持
conflict-keep-mine = 自分の変更を保持
conflict-not-started = 競合監視が開始されていません
conflict-request-failed = リクエストに失敗しました ({ $status })

versions-title = バージョン履歴
versions-loading = 読み込んでいます…
versions-empty = バージョンはまだありません — 最初の保存で作成されます。
versions-version-n = バージョン { $n }
versions-current-tag = (現在)
versions-name = 名前…
versions-restore-failed = 復元に失敗しました: { $error }
versions-rename-failed = 名前の変更に失敗しました: { $error }
versions-restore-dialog-title = バージョンを復元
versions-restore-confirm = このバージョンを復元しますか?新しい現在のバージョンが作成されます — 失われるものはありません。
versions-name-dialog-title = バージョンに名前を付ける
versions-name-prompt = このバージョンに名前を付けてください(例:「v2 — 承認済み」):
versions-request-failed = リクエストに失敗しました ({ $status })

# --- Desktop shell: snap picker, workspace tabs, virtual desktops, context
# --- menu, git panel, browser panel, widgets and data export (suite/js/*.js)

snap-title = 「{ $app }」をスナップ
snap-layout-top-left = 左上
snap-layout-top = 上半分
snap-layout-top-right = 右上
snap-layout-left = 左半分
snap-layout-full = ワークスペース全体
snap-layout-right = 右半分
snap-layout-bottom-left = 左下
snap-layout-bottom = 下半分
snap-layout-bottom-right = 右下
snap-layout-third-left = 左 1/3
snap-layout-two-thirds = 2/3
snap-layout-third-right = 右 1/3
snap-picker-help = レイアウトを選択してください。Esc キーで閉じます。
snap-status-applied = 適用したレイアウト: { $layout }
snap-status-restored = ウィンドウを元の位置とサイズに戻しました。
snap-restore-window = ウィンドウを元の位置とサイズに戻す

wstabs-close-tab = タブを閉じる
wstabs-new-tab = 新しいワークスペースタブ
wstabs-default-name = ワークスペース { $n }
wstabs-default-main = メイン
wstabs-rename-title = ワークスペースの名前を変更
wstabs-name-prompt = ワークスペース名:

vdesk-default-name = デスクトップ { $n }
vdesk-title = 仮想デスクトップ
vdesk-new = 新しいデスクトップ
vdesk-rename-title = デスクトップの名前を変更
vdesk-name-prompt = デスクトップ名:
vdesk-restore-title = セッションを復元
vdesk-restore-body = このデスクトップで前回のセッションの { $count } 個のウィンドウを再度開きますか?
vdesk-restore-body-short = 前回のセッションを復元しますか({ $count } 個のウィンドウ)?

ctxmenu-search = DuckDuckGo で検索
ctxmenu-search-prompt = DuckDuckGo で検索:
ctxmenu-wikipedia = Wikipedia の定義
ctxmenu-wikipedia-prompt = Wikipedia の定義:

git-loading-status = 状態を読み込んでいます...
git-no-changes = 変更なし
git-new-branch-prompt = 新しいブランチ名:
git-loading-diff = diff を読み込んでいます...
git-diff-failed = diff の読み込みに失敗しました
git-commit-message-required = コミットメッセージを入力してください
git-pushing = プッシュしています...
git-committed = コミットとプッシュに成功しました
git-failed = Git 操作に失敗しました

browser-session-active = ブラウザセッション { $id } が有効です。
browser-init-failed = ブラウザの初期化に失敗しました
browser-init-first = 先にブラウザを初期化してください
browser-capture = キャプチャ
browser-no-session = 有効なセッションがありません
browser-export-failed = エクスポートに失敗しました
browser-no-actions = 記録された操作はありません

widget-load-failed = ウィジェットの読み込みに失敗しました
widget-no-source = ウィジェットのソースが設定されていません
widget-open-windowed = ウィンドウで開く
widget-pin-launcher = ランチャーにピン留め

dataexport-title = データのエクスポートとバックアップ
dataexport-desc = チャット履歴、メモリ、Drive のメタデータ、設定を含むすべてのデータを JSON バックアップファイルとしてエクスポートします。
dataexport-export-all = すべてのデータをエクスポート
dataexport-import = バックアップをインポート
dataexport-exported = バックアップをエクスポートしました
dataexport-too-large = バックアップを拒否しました:ファイルが 4 MB を超えています
dataexport-invalid = 無効なバックアップファイル: { $error }
dataexport-nothing = このバックアップには復元可能な設定が含まれていません
dataexport-unknown-date = 不明な日付
dataexport-restore-confirm = { $date } のバックアップから { $count } 件の設定を復元します。資格情報とセッショントークンはインポートされません。続行しますか?
dataexport-restored = バックアップを復元しました({ $count } 件)。
dataexport-rejected = { $count } 件のエントリが許可リストにより拒否されました。
dataexport-reloading = 再読み込みしています...

comments-title = コメント
comments-request-failed = リクエストに失敗しました ({ $status })
comments-loading = コメントを読み込んでいます…
comments-load-failed = コメントの読み込みに失敗しました: { $error }
comments-empty-open = 未解決のコメントはありません。@name でメンションできます。
comments-empty-resolved = 解決済みのコメントはありません。@name でメンションできます。
comments-resolved-chip = 解決済み
comments-resolve = 解決
comments-reopen = 再開
comments-resolved-announce = コメントを解決しました
comments-reopened-announce = コメントを再開しました
comments-resolve-failed = 解決に失敗しました: { $error }
comments-added = コメントを追加しました
comments-post = 投稿
comments-post-failed = コメントに失敗しました: { $error }
comments-reaction-failed = リアクションに失敗しました: { $error }
comments-delete-failed = 削除に失敗しました: { $error }
comments-reply-failed = 返信に失敗しました: { $error }
comments-delete-title = コメントを削除
comments-delete-confirm = このコメントを削除しますか?
comments-reply-title = 返信
comments-reply-prompt = コメントに返信:
comments-filter-open = 未解決
comments-filter-all = すべて
comments-filter-resolved = 解決済み
comments-input-placeholder = コメントを追加… @name でメンション
comments-someone = 誰か
comments-mention-announce = { $author } がコメントであなたをメンションしました
sidebar-bucket-today = Today
sidebar-bucket-yesterday = Yesterday
sidebar-bucket-previous-7-days = Previous 7 Days
sidebar-bucket-older = Older
dataexport-error-not-object = the file is not a backup object
dataexport-error-version = unsupported backup version
dataexport-error-date = the backup has no valid export date
dataexport-error-section = unexpected section: { $section }

# semantic i18n key (#2542)
user-menu-help-support = ヘルプとサポート

# semantic i18n key (#2542)
user-menu-sign-out = サインアウト

# semantic i18n key (#2542)
desktop-session-management = セッション管理

# semantic i18n key (#2542)
desktop-sessions-hint = すべてのVMにわたるアクティブなリモートデスクトップセッション

# semantic i18n key (#2542)
desktop-active-sessions = アクティブなセッション

# semantic i18n key (#2542)
desktop-session-idle = アイドル

# semantic i18n key (#2542)
desktop-session-state = 状態

# semantic i18n key (#2542)
desktop-session-duration = 期間

# semantic i18n key (#2542)
desktop-no-active-sessions = アクティブなセッションはありません。

# semantic i18n key (#2542)
setup-provider-nvidia-title = NVIDIA

# semantic i18n key (#2542)
setup-bot-config-desc = ボットに名前を付け、その目的を説明してください

# semantic i18n key (#2542)
setup-media-features = メディア機能

# semantic i18n key (#2542)
git-commit-placeholder = メッセージ（Ctrl+Enter でコミット）

# --- #2921 missing keys added to every locale catalogue ---
collab-typing-one = { $name } が入力中…
collab-typing-two = { $first } と { $second } が入力中…
collab-typing-many = { $name } と他の { $count } 人が入力中…
collab-presence-viewing = 表示中: { $names }
collab-presence-typing = 入力中: { $names }
share-email-placeholder = name@example.com

docs-export-denied = このドキュメントをエクスポートする権限がありません。
docs-export-local-docx = このドキュメントには保存済みコピーがないため、エディター内容の DOCX コピーを保存しました。
docs-export-local-failed = エディター内容からエクスポートを作成できませんでした。
docs-save-denied = このドキュメントを編集する権限がありません。
docs-save-denied-not-saved = このドキュメントを編集する権限がありません — 変更は保存されていません。変更を残すにはコピーを保存してください。
docs-save-failed = 保存に失敗しました — 変更は保存されていません
docs-save-draft-kept = 保存に失敗しました — 下書きはローカルに保持されています
docs-save-merged = 別の編集者の変更を統合しました
docs-save-conflict = 競合 — 両方の版を保持しています。文書を確認してください
docs-save-version-warning = 別の編集者が先に保存しました — 下書きは保持されています
docs-save-draft-lost = 保存に失敗しました — 変更は保存されず、ローカルコピーも保持できませんでした
docs-save-retry = 再試行
docs-save-copy = コピーを保存
docs-offline-draft-saved = オフラインです — 変更はローカルに保存されています
docs-local-copy-ready = 保存に失敗しました。ローカルの下書きが利用できます。

# #3723 — local draft recovery/disposal messages
offline-draft-previous-session = 以前のセッションの未保存の変更があります
offline-draft-restore = 復元
offline-draft-expired = ローカル下書きの有効期限が切れたため削除しました。
offline-draft-legacy = 古いバージョンのローカル下書きは安全に復元できません。
offline-draft-corrupt = ローカル下書きを読み取れなかったため削除しました。
offline-draft-newer = 新しいバージョンで作成されたローカル下書きはここでは復元できません。

# #3007 — shell accessibility names (sidebar rail, feedback box, OS tray popover, Start search)
sidebar-main-apps = メインアプリ
sidebar-feedback-label = フィードバック
sidebar-feedback-submit = 課題を作成
sidebar-theme-title = UI テーマ
taskbar-os-popover = インジケーターの詳細
start-menu-search = アプリを検索

# #3007 round 2 — taskbar clock action, wizard progress, conversation-row actions
taskbar-open-calendar = カレンダーを開く
setup-progress-label = セットアップの進行状況
sidebar-conv-lock = 会話をロック
sidebar-conv-rename = 会話の名前を変更
sidebar-conv-delete = 会話を削除

# #3007 round 2 — conversation search field name
sidebar-conv-search = 会話を検索…

# #3295 — conversation list search and paging
sidebar-conv-show-more = 会話をさらに表示
sidebar-conv-load-failed = 追加の会話を読み込めませんでした
sidebar-conv-status-matches = 検索に一致した会話: {count} 件
sidebar-conv-status-match = 検索に一致した会話: {count} 件
sidebar-conv-loading = 会話を読み込み中…
sidebar-conv-no-matches = 「{query}」に一致する会話はありません
sidebar-conv-end = 会話リストの最後です

# #3422 — shared GBModal button labels
modal-accept = OK
modal-cancel = キャンセル

# #3370/#3371 share notifications
share-notify-failed = 共有は保存されましたが、アプリ内通知を送信できませんでした。
share-email-failed = 共有は保存されましたが、メールを送信できませんでした。

# #3464/#3465 — 共有の選択契約と文脈付きチャット引き継ぎ
ctxmenu-cut = 切り取り
ctxmenu-ask-chat = チャットに聞く
selection-pill-ask = チャットに聞く
selection-pill-dismiss = 選択を解除
selection-pill-label = 選択中: { $title }
selection-opened-chat = 選択内容をチャットに追加しました。ボットには何も送信されていません。
selection-unavailable = この選択を使うにはチャットを開いてください。
window-switcher-label = 開いているアプリ
window-switcher-showing = { $app } を表示中
window-switcher-open = { $app } を表示

# #3799 — task-specific Office close dialogs
office-close-discard = 保存せずに閉じる
office-close-keep = 編集を続ける
office-task-working = 処理中…
docs-close-title = 文書を閉じますか？
docs-close-unsaved = 変更は保存されていません。閉じると破棄されます。
docs-close-degraded = 文書のコピーは保存されましたが、元のファイルは更新されていません。閉じると残りの変更は破棄されます。
sheet-close-title = スプレッドシートを閉じますか？
sheet-close-unsaved = 変更を保存できませんでした。閉じると破棄されます。
modal-details = 技術的な詳細
slides-delete-title = プレゼンテーションを削除しますか？
slides-delete-body = プレゼンテーションとすべてのスライドが完全に削除されます。この操作は元に戻せません。
slides-delete-action = プレゼンテーションを削除
slides-delete-cancel = プレゼンテーションを残す
slides-delete-untitled = 無題のプレゼンテーション
slides-delete-error = プレゼンテーションを削除できませんでした。もう一度お試しください。
