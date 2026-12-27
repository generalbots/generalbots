# System and developer apps (about, editor, monitoring, plugins, recycle, terminal) — #2093

about-all-features-enabled = コンパイル済みのすべての機能が有効です
about-architecture = アーキテクチャ
about-architecture-desc = HTMX によるリアクティブ UI を備えた Rust ベースの高性能サーバー
about-built-with = ❤️ を込めて構築
about-cache = キャッシュ
about-compiled-features = コンパイル済み機能
about-compiled-features-desc = このビルドに含まれる機能
about-copyright = © 2026 General Bots. All rights reserved.
about-database = データベース
about-dependency-tree = 機能の依存関係ツリー
about-dependency-tree-desc = 機能同士の関係
about-disabled-features = 未コンパイル / 無効
about-disabled-features-desc = 含まれていない、または設定で無効になっている機能
about-documentation = ドキュメント
about-documentation-link = ドキュメント
about-enabled-apps = 有効なアプリ
about-enabled-apps-desc = このインスタンスで有効なアプリケーション
about-feature-matrix = 機能マトリクス
about-github = GitHub
about-license = ライセンス
about-licenses-link = サードパーティ製ライセンス
about-licenses-title = サードパーティ製ライセンス
about-licenses-desc = General Bots に同梱されるすべてのコンポーネントのライセンスとソースへのリンク。
about-licenses-path = インストール先
about-licenses-notice-title = 通知
about-licenses-record-title = コンポーネント一覧
about-licenses-loading = ライセンス情報を読み込み中...
about-licenses-unavailable = このビルドではライセンス情報を利用できません。
# #2978 — public third-party licensing disclosure
about-disclosure-title = サードパーティ製ライセンスの開示
about-disclosure-otterio = OtterIO は Apache-2.0 です。Drive はセルフホスト型オブジェクトストアとして OtterIO を使用します。
about-disclosure-others = Zitadel は AGPL-3.0-only です。発行元は商用ライセンスのオプションも提供しています。
about-disclosure-signing = サードパーティ製のバイナリは、当社が署名しなくても署名済みアプリケーションに組み込むことができます。当社の場合がこれに該当します。
about-modular = モジュール設計
about-modular-desc = バイナリサイズとリソース使用量を最小化する機能単位のコンパイル
about-multi-agent = マルチエージェント AI
about-multi-agent-desc = 複雑なタスク自動化のために専門的な役割を持つ協調型 AI エージェント
about-platform = プラットフォーム
about-resources = リソース
about-security = エンタープライズセキュリティ
about-security-desc = RBAC、SOC 2 準拠、マルチテナントアーキテクチャ
about-system-info = システム情報
about-tagline = AI OS
about-vector-db = ベクトル DB
about-version = バージョン
editor-column-number = 列 { $number }
editor-magic-apply = 変更を適用
editor-magic-connection-error = AI サービスへの接続でエラーが発生しました。
editor-magic-default-explanation = コードの構造とパターンを改善しました。
editor-magic-failed = 分析に失敗しました。もう一度お試しください。
editor-magic-no-suggestions = コードは良好です!現時点で提案はありません。
editor-magic-suggested-improvements = 改善の提案:
editor-save-failed = 保存に失敗しました
editor-saved = ファイルを保存しました
monitoring-auto-refresh = 自動更新
monitoring-export = エクスポート
monitoring-loading-data = 監視データを読み込んでいます...
monitoring-nav-alerts = アラート
monitoring-nav-dashboard = ダッシュボード
monitoring-nav-health = 状態
monitoring-nav-logs = ログ
monitoring-nav-metrics = メトリクス
monitoring-nav-monitoring = 監視
monitoring-prometheus = Prometheus メトリクス
monitoring-range-15m = 過去 15 分
monitoring-range-1h = 過去 1 時間
monitoring-range-24h = 過去 24 時間
monitoring-range-30d = 過去 30 日
monitoring-range-6h = 過去 6 時間
monitoring-range-7d = 過去 7 日
monitoring-refresh = 更新
monitoring-requests = リクエスト
monitoring-service-unavailable = サービスを利用できません
monitoring-system-operational = すべてのシステムが稼働中
plugins-loading = プラグインを読み込んでいます...
plugins-title = プラグインマネージャー
plugins-upload-manifest = マニフェストをアップロード
recycle-deleted-at = 削除日時
recycle-empty-confirm = ゴミ箱内のすべての項目を完全に削除しますか?
recycle-empty-state = ゴミ箱は空です。🎉
recycle-empty-trash = 🗑 ゴミ箱を空にする
recycle-preview-failed = 復元先を確認できませんでした。更新してもう一度お試しください。
recycle-load-failed = ゴミ箱を読み込めませんでした。
recycle-retry-load = 再試行
recycle-refresh = ↻ 更新
recycle-restore = 復元
recycle-empty-cancel = キャンセル
recycle-empty-cancelled = ごみ箱を空にする操作をキャンセルしました。何も削除されていません。
recycle-empty-confirm-many = ごみ箱の { $count } 件を完全に削除しますか？カウントダウンが終わるまで何も削除されません。
recycle-empty-confirm-one = この項目を完全に削除しますか？カウントダウンが終わるまで何も削除されません。
recycle-empty-countdown = まだ何も削除されていません。{ $seconds } 秒後に空にします…
recycle-empty-dismiss = 閉じる
recycle-empty-done = { $count } 件を完全に削除しました。
recycle-empty-nothing = 削除する項目はありません。
recycle-empty-now = 今すぐ削除
recycle-empty-partial = { $count } 件を削除できず、ごみ箱に残っています。
recycle-empty-progress = { $total } 件中 { $done } 件を削除中…
recycle-empty-retry = 失敗した { $count } 件を再試行
recycle-empty-stopped = 停止しました。ごみ箱に { $remaining } 件残っています。
recycle-restore-conflict = 「{ $name }」を復元すると { $path } の現在の項目が置き換わります。置き換えられた版はファイル履歴に残ります。
recycle-restore-conflict-badge = 既存を置き換え
recycle-restore-conflict-folder = 「{ $name }」を { $path } に復元すると、同じ名前のファイルが置き換わります。置き換えられた版はファイル履歴に残ります。
recycle-restore-confirm = 「{ $name }」を { $path } に復元しますか？
recycle-restore-to = 復元先: { $path }
recycle-restored = ファイルを復元しました。
recycle-title = ゴミ箱
terminal-clear = クリア
terminal-connected = 接続済み
terminal-connecting = 接続しています...
terminal-context-changed = プロジェクトが変更されました — 再接続を選択してください。
terminal-disconnected = 切断済み
terminal-error-agent-vm-unavailable = ターミナルにはエージェント VM が必要ですが、このビルドでは利用できません。
terminal-error-api-missing = このビルドではターミナルを利用できません(ターミナル API がコンパイルされていません)。
terminal-error-desktop-build = ターミナルにはエージェント VM が必要ですが、このデスクトップビルドでは利用できません。
terminal-error-forbidden = ターミナルはワークスペース VM にアクセスできません。Incus の権限を確認してください。
terminal-error-incus-unavailable = ターミナルには Incus が必要ですが、このマシンにはインストールされていないか利用できません。
terminal-error-no-workspace-vm = 実行中のワークスペース VM がありません。チャットでメッセージを送信してワークスペースを起動し、ターミナルを再度開いてください。
terminal-error-unavailable = このビルドではターミナルを利用できません。
terminal-error-unavailable-detail = ターミナルを利用できません
terminal-error-vm-stopped = ワークスペース VM が実行されていません。チャットでメッセージを送信して起動し、ターミナルを再度開いてください。
terminal-find = 検索
terminal-find-shortcut = 検索 (Ctrl+Shift+F)
terminal-help-action = ターミナル { $action }
terminal-help-new-tab = 新しいターミナルタブを開く (Ctrl+T)
terminal-help-vm = このシェルで使用するワークスペースまたはプロジェクト VM を選択
terminal-hint-chat-still-works = チャットとファイル出力は引き続き動作します。ターミナルにはデスクトップ版のエージェント VM が必要です。
terminal-hint-no-workspace-vm = お使いのアカウントで利用できるワークスペース VM がありません。
terminal-hint-start-vm = チャットでメッセージを送信してワークスペース VM を起動し、ターミナルを再度開いてください。
terminal-metric-size = サイズ
terminal-metric-size-title = ターミナルサイズ(列 x 行)
terminal-metric-tabs = タブ
terminal-metric-tabs-title = 開いているターミナルタブ
terminal-metric-ws-title = ターミナル WebSocket の状態
terminal-new-tab = 新しいタブ
terminal-no-vm = VM なし
terminal-ready = 準備完了
terminal-reconnecting = 接続が閉じられました。3 秒後に再接続します…
terminal-resolving-vm = VM を解決しています…
terminal-vm-resolution-timeout = VM の詳細を読み込めませんでした。「再接続」を選択してもう一度お試しください。
terminal-service-unavailable = サービスを利用できません
terminal-start-failed = ターミナルの起動に失敗しました
terminal-switching-vm = VM を切り替えています — 新しいシェル
terminal-transport-connected = トランスポート接続済み。VM シェルを待機しています…
terminal-tab-label = ターミナル { $number }
terminal-unavailable = 利用不可
terminal-vm-label = VM:
terminal-vm-loading = VM を読み込んでいます…
terminal-vm-picker-title = ワークスペースまたはプロジェクト VM 内のシェル
terminal-vm-workspace = ワークスペース VM
terminal-ws-connected = 接続済み
terminal-ws-disconnected = 切断済み
terminal-ws-error = エラー
terminal-ws-timeout = タイムアウト
monitoring-logs-search-label = 検索
monitoring-logs-search-placeholder = ログを検索...
monitoring-logs-service = サービス
monitoring-logs-all-services = すべてのサービス
monitoring-logs-time-range = 期間
monitoring-logs-live = ライブ
monitoring-logs-fatal = 致命的
monitoring-logs-pause = 一時停止
monitoring-logs-clear = クリア
monitoring-logs-download = ダウンロード
monitoring-logs-total = 合計
monitoring-logs-waiting = ログを待機しています...
monitoring-logs-placeholder-hint = ログがここにリアルタイムで表示されます
monitoring-alerts-all-severities = すべての重大度
monitoring-alerts-critical = 重大
monitoring-alerts-warning = 警告
monitoring-alerts-info = 情報
monitoring-alerts-all-status = すべての状態
monitoring-alerts-firing = 発報中
monitoring-alerts-pending = 保留中
monitoring-alerts-acknowledged = 確認済み
monitoring-alerts-no-active = 有効なアラートはありません
monitoring-alerts-all-normal = すべてのシステムは正常に稼働しています
monitoring-alerts-all-rules = すべてのルール
monitoring-alerts-enabled = 有効
monitoring-alerts-disabled = 無効
monitoring-alerts-all-categories = すべてのカテゴリ
monitoring-alerts-all-outcomes = すべての結果
monitoring-alerts-resolved-state = 解決済み
monitoring-alerts-expired = 期限切れ
monitoring-alerts-loading-history = 履歴を読み込んでいます...


# semantic i18n key (#2542)
monitoring-active-alerts-section = アクティブなアラート

# semantic i18n key (#2542)
monitoring-search-alerts = アラートを検索...

# semantic i18n key (#2542)
monitoring-alert-rules-section = アラートルール

# semantic i18n key (#2542)
monitoring-alert-history-section = アラート履歴

# semantic i18n key (#2542)
monitoring-loading-rules = ルールを読み込み中...

# semantic i18n key (#2542)
monitoring-search-services = サービスを検索...

# semantic i18n key (#2542)
monitoring-service-status-list = サービスステータス一覧

# semantic i18n key (#2542)
monitoring-health-check-endpoints = ヘルスチェックエンドポイント

# semantic i18n key (#2542)
monitoring-search-metrics = メトリクスを検索...

# semantic i18n key (#2542)
monitoring-all-metrics = すべてのメトリクス


# semantic i18n key (#2542)
monitoring-metric-name = メトリクス名
monitoring-metric-type = 種類
monitoring-metric-value = 値
monitoring-metric-category = カテゴリ
monitoring-metric-description = 説明
monitoring-metric-actions = 操作
monitoring-metrics-loading = メトリクスを読み込み中...

# semantic i18n key (#2542)
monitoring-loading-services = サービスを読み込み中...

# semantic i18n key (#2542)
system-versions-title = システムバージョン

# semantic i18n key (#2542)
system-versions-desc = コンポーネントのバージョンと更新の有無

# semantic i18n key (#2542)
system-versions-loading = バージョン情報を読み込み中...

# semantic i18n key (#2542)
monitoring-log-details = ログ詳細

# semantic i18n key (#2542)
monitoring-scroll-to-top = 上にスクロール

# semantic i18n key (#2542)
monitoring-scroll-to-bottom-auto = 下にスクロール（自動スクロール）

# semantic i18n key (#2542)
monitoring-log-stream = ログストリーム

# semantic i18n key (#2542)
monitoring-log-level-info-badge = INFO

# semantic i18n key (#2542)
monitoring-log-service-placeholder = サービス名

# semantic i18n key (#2542)
monitoring-log-message-placeholder = ログメッセージの内容がここに表示されます

# semantic i18n key (#2542)
monitoring-all-status-filter = すべてのステータス

# semantic i18n key (#2542)
monitoring-service-details = サービス詳細

# semantic i18n key (#2542)
monitoring-service-name-label = サービス名

# semantic i18n key (#2542)
monitoring-service-description-placeholder = サービスの説明がここに表示されます

# semantic i18n key (#2542)
monitoring-cpu-usage = CPU使用率

# semantic i18n key (#2542)
monitoring-cores-detail = -- コア @ -- GHz

# semantic i18n key (#2542)
monitoring-memory-usage = メモリ使用率

# semantic i18n key (#2542)
monitoring-gb-detail = -- GB / -- GB

# semantic i18n key (#2542)
monitoring-disk-usage = ディスク使用率

# semantic i18n key (#2542)
monitoring-network-io = ネットワークI/O

# semantic i18n key (#2542)
monitoring-connections-active = -- 接続中

# semantic i18n key (#2542)
monitoring-last-sync-placeholder = 最終同期: --

# semantic i18n key (#2542)
monitoring-avg-latency = 平均レイテンシ

# semantic i18n key (#2542)
monitoring-active-users = アクティブユーザー

# semantic i18n key (#2542)
monitoring-request-rate = リクエスト率

# semantic i18n key (#2542)
monitoring-chart-type-line = 線

# semantic i18n key (#2542)
monitoring-chart-type-area = 面

# semantic i18n key (#2542)
editor-save-as = 名前を付けて保存

# semantic i18n key (#2542)
editor-undo = ↩️ 元に戻す

# semantic i18n key (#2542)
editor-redo = ↪️ やり直し

# semantic i18n key (#2542)
editor-magic = ✨ マジック

# semantic i18n key (#2542)
editor-add-column = ➕ 列

# semantic i18n key (#2542)
editor-ai-improvements-title = ✨ AIによる改善

# semantic i18n key (#2542)
editor-analyzing-code = コードを分析中...

# semantic i18n key (#2542)
editor-files-header = ファイル

# semantic i18n key (#2542)
editor-no-project-selected = プロジェクトが選択されていません。

# semantic i18n key (#2542)
editor-plain-text = 📄 プレーンテキスト

# semantic i18n key (#2542)
editor-ln-col-initial = 1行, 1列

# semantic i18n key (#2542)
editor-loading = エディターを読み込み中…

# semantic i18n key (#2542)
editor-unavailable = エディターを利用できません

# semantic i18n key (#2542)
monitoring-all-health-checks-passing = すべてのヘルスチェックに合格しています

# semantic i18n key (#2542)
monitoring-uptime-30-days = 稼働時間（30日間）

# semantic i18n key (#2542)
monitoring-last-incident = 最後のインシデント

# semantic i18n key (#2542)
monitoring-avg-response-time = 平均応答時間

# semantic i18n key (#2542)
monitoring-last-check = 最終確認

# semantic i18n key (#2542)
monitoring-dependency-openai-api = OpenAI API

# semantic i18n key (#2542)
monitoring-dependency-openai-url = api.openai.com

# semantic i18n key (#2542)
monitoring-dependency-whatsapp-api = WhatsApp Business API

# semantic i18n key (#2542)
monitoring-dependency-whatsapp-url = graph.facebook.com

# semantic i18n key (#2542)
monitoring-dependency-email-service = メールサービス

# semantic i18n key (#2542)
monitoring-dependency-email-url = smtp.sendgrid.net

# semantic i18n key (#2542)
monitoring-no-recent-incidents = 最近のインシデントはありません

# semantic i18n key (#2542)
monitoring-system-stable = システムは安定しています

# -----------------------------------------------------------------------------
# #2328 — loading / empty / error state copy
# -----------------------------------------------------------------------------
plugins-state-empty-title = プラグインがインストールされていません
plugins-state-empty-desc = プラグインはこのボットにツールとチャネルを追加します。マニフェストをアップロードしてインストールします。
plugins-state-empty-action = マニフェストをアップロード

# #2328 — plugin upload error states
plugins-upload-failed = アップロードに失敗しました
plugins-upload-bad-response = アップロード応答が無効です

# --- #2921 missing keys added to every locale catalogue ---
about-dependency-tree-missing = 依存関係ツリーは使用できません

# -----------------------------------------------------------------------------
# Editor toolbar
# -----------------------------------------------------------------------------
editor-save = 保存

# #3363 — suite audit: explicit empty/denied/unavailable states and mobile recovery.
about-version-unavailable = バージョンを取得できません（サービスが報告していません）。
about-built-date = ビルド日 { $date }
about-commit = コミット { $hash }

# #3383 plugin lifecycle · #3385 telemetry provenance
plugins-signing-missing-title = プラグイン署名が設定されていません
plugins-signing-missing-desc = サーバーに署名鍵が設定されるまで、アップロードと有効化の変更はブロックされます。ローカルで鍵を生成し、botserver の起動前に設定してください:
plugins-signing-missing-note = 鍵は環境変数またはシークレットストアに保管してください。リポジトリにコミットしないでください。
plugins-status-enabled = 有効
plugins-status-disabled = 無効
plugins-meta-auth = 認証
plugins-meta-functions = 関数
plugins-meta-permissions = 権限
plugins-functions-title = 公開関数
plugins-action-enable = 有効化
plugins-action-disable = 無効化
plugins-action-remove = 削除
plugins-usage-title = 実行時の使用状況
plugins-usage-calls = 起動後の呼び出し
plugins-usage-last-call = 最後の呼び出し
plugins-usage-last-error = 最後のエラー
plugins-usage-bots = ボット
plugins-usage-functions = 呼び出された関数
plugins-usage-unused = インストールと署名済み、サーバー起動後の呼び出しなし
plugins-usage-unknown = 不明 — このサーバープロセスに登録されていません
plugins-toggle-failed = プラグインの状態を変更できませんでした
plugins-remove-failed = プラグインを削除できませんでした
plugins-signing-required = サーバーでプラグイン署名が設定されていません
plugins-toggle-done = プラグインの状態を保存しました
plugins-remove-done = プラグインを削除しました
plugins-action-reload = 再読み込み
plugins-reload-done = プラグインレジストリを再読み込みしました
plugins-reload-failed = プラグインレジストリを再読み込みできませんでした
plugins-reload-unsupported = このビルドではプラグインを再検出できません
plugins-audit-title = 最近の操作
monitoring-telemetry-waiting = テレメトリを待っています…
monitoring-telemetry-live = ライブテレメトリ
monitoring-telemetry-stale = 古いデータ — 最後のサンプルを表示
monitoring-telemetry-offline = テレメトリを利用できません
monitoring-telemetry-unknown = サンプルはまだありません
monitoring-telemetry-retry = 再試行
monitoring-telemetry-updated = 更新
monitoring-telemetry-no-traffic = ライブトラフィックは記録されていません
monitoring-telemetry-sessions = アクティブセッション
monitoring-telemetry-messages = メッセージ
monitoring-telemetry-avg-response = 平均応答
monitoring-telemetry-cpu = CPU
monitoring-telemetry-memory = メモリ
monitoring-telemetry-disk = ディスク
monitoring-telemetry-gpu = GPU
monitoring-telemetry-running = 実行中
monitoring-telemetry-stopped = 停止
monitoring-telemetry-stale-label = 古い
monitoring-telemetry-never = なし
monitoring-telemetry-probe = プローブ
monitoring-telemetry-not-probed = 未プローブ
monitoring-telemetry-view-title = ライブシステム表示
plugins-install-done = プラグインをインストールしました
plugins-runtime-title = ランタイムレジストリ
plugins-usage-last-success = 最後の成功
monitoring-telemetry-window = 鮮度ウィンドウ
monitoring-tile-title = 読み取り履歴
monitoring-tile-open = 読み取り履歴を開く
monitoring-tile-close = 読み取り履歴を閉じる
monitoring-tile-summary = 概要
monitoring-tile-readings = 読み取り
monitoring-tile-transitions = 状態の変化
monitoring-tile-trace = ソースの追跡
monitoring-tile-count = 読み取り
monitoring-tile-min = 最小
monitoring-tile-max = 最大
monitoring-tile-avg = 平均
monitoring-tile-window = ウィンドウ
monitoring-tile-empty = 読み取りはまだ記録されていません
monitoring-tile-none = このウィンドウに状態の変化はありません
monitoring-tile-unavailable = このタイルを支えるプローブはありません
monitoring-tile-load-failed = 読み取り履歴を読み込めませんでした
monitoring-tile-action-retry = 今すぐ再試行
monitoring-tile-action-logs = サービスログを開く
monitoring-tile-action-diagnostics = 診断を開く
monitoring-tile-status-live = ライブ
monitoring-tile-status-stale = 古い
monitoring-tile-status-unknown = 不明
monitoring-tile-status-offline = オフライン
monitoring-tile-status-sampled = サンプル
monitoring-tile-stage-observe = 観測済み
monitoring-tile-stage-classify = 分類済み
monitoring-tile-stage-error = エラー
monitoring-tile-stage-history = 履歴
monitoring-tile-stage-scope = スコープ
monitoring-tile-stage-next = 次のステップ

# #3491-#3495: terminal find/tabs, preview siblings, memory review,
# explorer destination preview/undo and editor change navigation.
terminal-tabs-label = ターミナルセッション
terminal-toolbar-label = ターミナル操作
terminal-toolbar-hint = Ctrl+T 新規 · Ctrl+PageDown 次のセッション · Ctrl+F 検索 · Esc 閉じる
terminal-new-tab-shortcut = 新しいターミナル (Ctrl+T)
terminal-close-tab = タブを閉じる
terminal-close-tab-confirm-title = ターミナルタブを閉じる
terminal-close-tab-confirm = このタブを閉じてシェルセッションを終了しますか？出力は破棄されます。
terminal-title = ターミナル
terminal-ask-assistant = アシスタントに聞く
terminal-ask-question = このターミナルツールバーは何をしますか？
terminal-find-title = 出力を検索 (Ctrl+F)
terminal-find-placeholder = 出力内を検索
terminal-find-prev = 前の一致 (Shift+F3)
terminal-find-next = 次の一致 (F3)
terminal-find-close = 検索を閉じる (Esc)
terminal-find-none = 一致なし
terminal-return-live = ライブ出力に戻る
terminal-new-lines = 新着 { $count }
terminal-disconnect = 切断
terminal-disconnect-shortcut = このタブを切断 (Ctrl+Shift+D)
terminal-reconnect = 再接続
terminal-disconnected-hint = 切断されました。入力は無効です。再接続で新しいシェルを開始します。
terminal-reconnect-new-shell = 新しいシェルを開始します。以前のコマンドは再送されません。
terminal-state-connected = 接続済み
terminal-state-connecting = 接続中
terminal-state-disconnected = 切断
terminal-state-unavailable = 利用不可
terminal-state-error = エラー
terminal-unavailable-agent-vm = Terminal requires the agent VM, which is not available in this build.
terminal-unavailable-incus = Terminal needs Incus, but it is not available on this machine.
terminal-unavailable-forbidden = The terminal cannot access the workspace VM. Check the Incus permissions.
terminal-unavailable-build = Terminal is not available in this build.
terminal-error-http = Request failed ({ $status })
terminal-error-resolve-vm = Could not resolve your VM. Please try again.
terminal-connecting-to = Connecting to VM { $vm }…
terminal-session-failed = Terminal session failed — { $error }
terminal-connected-to = Connected to VM terminal ({ $vm })
terminal-container-line = Container: { $vm }
terminal-error-line = Error: { $message }
terminal-connection-error = Connection error.
terminal-library-missing = Terminal library not found.
terminal-context-no-vm = このプロジェクトには { $env } VM がありません。実行して開始してから、ターミナルを再び開いてください。
terminal-context-vm-failed = このプロジェクトの { $env } VM を開始できませんでした。実行して再試行してから、ターミナルを再び開いてください。
terminal-context-vm-stopped = このプロジェクトの { $env } VM は停止しています。実行して開始してから、ターミナルを再び開いてください。
terminal-context-vm-not-running = このプロジェクトの { $env } VM は実行されていません ({ $status })。実行して開始してから、ターミナルを再び開いてください。
terminal-context-vm-unavailable = このプロジェクトの { $env } VM プロバイダーは利用できません。実行して復旧してから、ターミナルを再び開いてください。
terminal-context-vm-busy = このプロジェクトの VM 操作がすでに進行中です。完了してから再試行してください。
terminal-context-forbidden = このプロジェクトの { $env } VM へのアクセス権がありません。
terminal-context-lookup-failed = このプロジェクトの { $env } VM を確認できませんでした。実行して開始するか、再試行してください。
terminal-shell-attach-failed = VM シェルに接続できませんでした (終了コード { $code })。実行して VM を開始してから、再接続を選択してください。
terminal-shell-exited = ターミナルシェルが終了しました (コード { $code })。再接続を選択して新しいシェルを開始してください。
terminal-vm-unavailable = ワークスペース VM を利用できません。実行して開始してから、再接続を選択してください。
terminal-vm-busy = VM 操作がすでに実行中です。完了してから再試行してください。
editor-unsaved-changes = 未保存の変更
editor-close-file = ファイルを閉じる
editor-change-count = { $count } 行変更
editor-change-line = { $line } 行目
editor-change-index = 変更 { $index } / { $count }
editor-no-changes = 変更なし
editor-previous-change = 前の変更
editor-next-change = 次の変更
editor-compare = 比較
editor-compare-title = 保存版と現在のバッファ
editor-conflict-title = ディスク上のファイルが変更されました
editor-disk-version = ディスクに保存済み
editor-my-version = あなたの版
editor-use-disk = ディスク版を使用
editor-keep-mine = 自分の版を保持
editor-decide-later = 後で決める
editor-changed-files = 変更ファイル
editor-save-before-close = このファイルを閉じる前に変更を保存または破棄してください。
editor-concurrent-change = ディスク上のファイルが変更されました。保存前に両方を比較してください。
editor-file-load-failed = { $path } を開けませんでした。
editor-file-saved = 保存しました。
editor-save-failed-inline = 保存に失敗: { $error }。下書きは保持されています。
editor-save-timeout = 保存がタイムアウトしました。
editor-save-invalid-response = サーバーが保存を確認しませんでした。
editor-ask-assistant = アシスタントに聞く
editor-ask-question = この変更を説明してください。
editor-use-change-context = パスと行範囲をコンテキストとして使用
editor-ask-context-line = { $path } · line { $line }
editor-ask-context-range = { $path } · lines { $start }-{ $end }
editor-project-load-failed = プロジェクトのワークスペースを読み込めませんでした。
editor-workspace-empty = ワークスペースは空です。エージェントを実行するか、ファイルを作成してください。
terminal-ask-action-question = { $action } は何をしますか？
monitoring-compare-open = 更新を比較
monitoring-compare-title = 一時停止中の変化
monitoring-compare-times = 一時停止したサンプル: { $before } · 最新サンプル: { $latest }
monitoring-compare-before = 前
monitoring-compare-latest = 最新
monitoring-compare-change = 変化
monitoring-compare-empty = これらのサンプルに比較可能な測定値はありません。
monitoring-compare-missing = 最新サンプルにありません
monitoring-compare-new = 一時停止サンプルにありません
monitoring-compare-unit-changed = 単位が変更されました ({ $from } → { $to })
monitoring-compare-unavailable = 利用不可
monitoring-compare-unchanged = 変化なし
monitoring-compare-changed = 変更あり
monitoring-compare-offline = 最新サンプルは利用できません — テレメトリがオフラインです。

terminal-runtime-unavailable = エージェントランタイムを利用できません: { $reason }
terminal-runtime-unavailable-generic = このホストではエージェントランタイムを利用できません。Incus (DEPENDENCIES.sh) をインストールしてターミナルを開き直してください。
terminal-error-auth-required = ターミナルを使うには再度サインインしてください。
terminal-error-csrf = セッションのセキュリティトークンが期限切れです。ページを再読み込みしてもう一度お試しください。
terminal-history-open = 履歴
terminal-history-title = セッションとコマンド監査
terminal-history-loading = 履歴を読み込み中…
terminal-history-empty = 保存されたセッションやコマンド監査の記録はまだありません。
terminal-history-unavailable = ターミナルの履歴は一時的に利用できません。
terminal-history-saved-sessions = 保存されたセッション
terminal-history-commands = コマンド監査
terminal-history-close = 閉じる
terminal-history-retry = 更新
terminal-history-live = 有効
terminal-history-read-failed = コマンドの詳細を読み込めませんでした。
terminal-history-session-column = セッション
terminal-history-command-column = コマンド
terminal-history-decision-column = 判断
terminal-history-when-column = 日時
terminal-history-exit-column = 終了
terminal-history-output = 出力
recycle-empty-failed = 空にできませんでした。
recycle-restore-failed = 復元に失敗しました。
