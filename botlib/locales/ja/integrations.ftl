# 連携 — 操作可能なテスト結果セル (#2345)
integrations-not-tested = まだテストされていません
integrations-not-tested-hint = 保存された認証情報を確認するにはテストを実行してください。
integrations-last-tested = 最終テスト
integrations-retest = 再テスト
integrations-test-now = テスト
integrations-testing = テスト中…
integrations-rotate-renew = ローテーション / 更新
integrations-rotate-unavailable = このビルドでは認証情報のローテーションは利用できません。
integrations-credential-expires-soon = 認証情報はまもなく期限切れです
integrations-credential-expired = 認証情報の期限切れ
integrations-revoke-confirm = この接続を取り消しますか？Vault の認証情報から切り離され、Vault アイテムは再利用とローテーションのために保持されます。
integrations-revoke-title = 接続を取り消す

# semantic i18n key (#2542)
integrations-connection-catalog = 接続カタログ

# semantic i18n key (#2542)
integrations-connection-catalog-desc = チャットや他のアプリを動かす信頼できる接続を確認します。アダプターを設定する前に、すべての機能と権限を確認してください。

# semantic i18n key (#2542)
integrations-loading-catalog = カタログを読み込み中

# semantic i18n key (#2542)
integrations-explore-tab = 探索

# semantic i18n key (#2542)
integrations-automations-tab = 自動化

# semantic i18n key (#2542)
integrations-search-providers-actions = プロバイダーとアクションを検索

# semantic i18n key (#2542)
integrations-availability = 可用性

# semantic i18n key (#2542)
integrations-availability-must = 必須

# semantic i18n key (#2542)
integrations-loading-providers = プロバイダーを読み込み中

# semantic i18n key (#2542)
integrations-view-cards = カード

# semantic i18n key (#2542)
integrations-view-list = リスト

# semantic i18n key (#2542)
integrations-runtime-inventory-eyebrow = ランタイムインベントリ

# semantic i18n key (#2542)
integrations-connected-services-title = 接続済みサービス

# semantic i18n key (#2542)
integrations-connected-services-desc = コネクタサービスによって報告された正常性と最近のアクティビティ。

# semantic i18n key (#2542)
integrations-refresh-connected = 接続済みを更新

# semantic i18n key (#2542)
integrations-loading-connected-services = 接続済みサービスを読み込み中

# semantic i18n key (#2542)
integrations-scheduled-execution-eyebrow = スケジュール実行

# semantic i18n key (#2542)
integrations-scheduled-execution-desc = ボールトに保護された接続を使用して、繰り返しスケジュールで統合アクションを実行します。

# semantic i18n key (#2542)
integrations-new-automation = 新しい自動化

# semantic i18n key (#2542)
integrations-provider-label = プロバイダー *

# semantic i18n key (#2542)
integrations-action-label = アクション *

# semantic i18n key (#2542)
integrations-schedule-label = スケジュール *

# semantic i18n key (#2542)
integrations-every-5-minutes = 5分ごと

# semantic i18n key (#2542)
integrations-every-15-minutes = 15分ごと

# semantic i18n key (#2542)
integrations-hourly = 毎時

# semantic i18n key (#2542)
integrations-daily = 毎日

# semantic i18n key (#2542)
integrations-weekly = 毎週

# semantic i18n key (#2542)
integrations-parameters-json = パラメーター（JSON オブジェクト）

# semantic i18n key (#2542)
integrations-create-automation = 自動化を作成

# semantic i18n key (#2542)
integrations-loading-automations = 自動化を読み込み中

# semantic i18n key (#2542)
integrations-inbound-ingestion-eyebrow = インバウンド取り込み

# semantic i18n key (#2542)
integrations-inbound-ingestion-desc = エージェントに外部コンテキストを提供する MCP サーバー、リポジトリ、モデル、メールアカウント、BYOK キー。

# semantic i18n key (#2542)
integrations-refresh-sources = ソースを更新

# semantic i18n key (#2542)
integrations-loading-data-sources = データソースを読み込み中

# semantic i18n key (#2542)
integrations-provider-detail-eyebrow = プロバイダーの詳細

# semantic i18n key (#2542)
integrations-integration-details-title = 統合の詳細
# semantic i18n key (#2542)
integrations-integration-views-aria-label = 統合ビュー
integrations-search-placeholder = AWS、メッセージング、ストレージを検索...
integrations-search-aria-label = 統合プロバイダーとアクションを検索
integrations-filter-availability-aria-label = 利用可否でフィルター
integrations-catalog-layout-aria-label = カタログのレイアウト
integrations-integration-categories-aria-label = 統合カテゴリ
integrations-close-details-aria-label = 統合の詳細を閉じる

# #2346 — catalog source transparency and provider editor
integrations-catalog-source-tab = カタログの出典
integrations-catalog-source-eyebrow = カタログの出所
integrations-catalog-source-title = プロバイダーの出典
integrations-catalog-source-desc = 各プロバイダー定義の出典を確認し、運用者やコミュニティが追加した項目を管理します。
integrations-refresh-catalog-source = 出典を更新
integrations-loading-catalog-source = カタログの出典を読み込み中
integrations-source-seeded = コンパイル済みシード
integrations-source-operator = 運用者
integrations-source-community = コミュニティ
integrations-source-unknown = 未指定
integrations-source-seeded-desc = Rust のシードデータからサーバーバイナリにコンパイルされています。変更にはコード修正と再デプロイが必要です。
integrations-source-operator-desc = 運用者がプロバイダーエディターで追加し、サーバーに保存した定義です。
integrations-source-community-desc = コミュニティによる提供です。資格情報を保存する前に操作内容を確認してください。
integrations-source-unknown-desc = カタログはこの定義の出典を報告していません。
integrations-source-id-required = プロバイダー ID と名前は必須です。
integrations-source-actions-invalid = 操作は有効な JSON 配列である必要があります。
integrations-source-saved = プロバイダーを保存しました。
integrations-source-deleted = プロバイダーを削除しました。
integrations-source-save-failed = プロバイダーを保存できませんでした。
integrations-source-delete-failed = プロバイダーを削除できませんでした。
integrations-source-delete-confirm = このプロバイダーを削除しますか？カタログからすぐに消えます。
integrations-source-delete-confirm-title = プロバイダーを削除
integrations-source-none = 利用可能なプロバイダー定義がありません。
integrations-source-col-provider = プロバイダー
integrations-source-col-category = カテゴリ
integrations-source-col-source = 出典
integrations-source-col-module = モジュール
integrations-source-actions = 操作
integrations-source-col-manage = 管理
integrations-source-id = プロバイダー ID
integrations-source-name = 名前
integrations-source-category = カテゴリ
integrations-source-module = モジュール
integrations-source-status = ステータス
integrations-source-credentials-url = 資格情報の URL
integrations-source-docs-url = 公式ドキュメントの URL
integrations-source-setup-steps = セットアップ手順（1行に1つ）
integrations-source-guidance = ガイダンス
integrations-source-new-provider = 新しいプロバイダー
integrations-source-save-provider = プロバイダーを保存
integrations-source-editor-hint = 定義はサーバーに保存されます。保存後すぐにカタログに反映されます。
integrations-source-readonly-title = 出典の透明性
integrations-source-readonly-desc = このビルドはコンパイル時に決まるカタログを提供します。定義は botserver/src/apps/integration_catalog/providers/*.rs にあり、起動時に展開されます。追加にはコード変更と再デプロイが必要です。
integrations-source-error-title = プロバイダー定義を利用できません
integrations-source-error = 定義のエンドポイントが応答しませんでした。以下の一覧はコンパイル済みカタログで、各プロバイダーの出典を表示し続けるために表示しています。
integrations-source-provider-list-title = プロバイダー定義
integrations-source-edit-provider = 編集
integrations-source-delete-provider = 削除
integrations-source-detail-title = 出典と由来
integrations-source-detail-source = ソース

integrations-automation-param-invalid = { $field } ({ $type }) の値を確認してください。
integrations-automation-param-required = { $field } は必須です。
integrations-connected-no-results = 検索条件に一致する接続済みサービスはありません。
integrations-connected-no-results-hint = より広い語句を試すか、検索フィールドをクリアしてください。
integrations-connected-search = 接続済みサービスを検索
integrations-connected-sort = 接続済みサービスの並び替え
integrations-copy-diagnostics = 診断情報をコピー
integrations-diagnostics-detail = 詳細: { $detail }
integrations-diagnostics-latency = レイテンシ: { $ms } ms
integrations-diagnostics-outcome = 結果: { $outcome }
integrations-diagnostics-provider = プロバイダー: { $slug }
integrations-diagnostics-title = 接続診断
integrations-revoke-impact = { $provider } は { $automations } 件の自動化と { $connections } 件の他の接続で使用されています。取り消すとそれらは動作しなくなります。
integrations-revoke-impact-unknown = 依存関係をここで確認できませんでした。他のものが { $provider } を使用していない場合のみ取り消してください。
integrations-source-approval-required = 承認が必要: { $count } 台のサーバー
integrations-source-approved = 登録されているすべてのサーバーが承認済みです
integrations-source-changed = 承認後に変更: { $count } 台のサーバー
integrations-source-last-sync = 最終同期: { $when }
integrations-source-sync-error = 最終同期エラー: { $error }

integrations-source-remove-confirm = MCP サーバー { $name } を削除しますか？ツールと UI リソースは利用できなくなります。
integrations-source-remove-title = MCP サーバーを削除
integrations-source-removed = MCP サーバー { $name } を削除しました
integrations-source-remove-failed = MCP サーバーの削除に失敗しました

# #3235 — provider credential fields (label, required/secret) rendered by the Integrations form.
integrations-field-secret = シークレット
integrations-field-configuration = 設定
integrations-field-required = 必須
integrations-field-optional = 任意
integrations-field-secret-placeholder = シークレット保管庫に保存されます
integrations-field-value-placeholder = 接続と一緒に保存される値
integrations-field-aria-secret = シークレット
integrations-field-aria-configuration = 設定
integrations-field-required-error = { $label } は必須です。
integrations-connect-manual-title = または認証情報を入力
integrations-connect-secure-title = 安全に接続
integrations-connect-manual-desc = 管理された OAuth アプリがないワークスペースでも同じ認証情報を手入力できます。シークレットは接続の保管庫に保存されます。
integrations-visibility-label = 公開範囲

# Files tab — provider file browser (#3141)
# Every label of the shared Google Drive / OneDrive / SharePoint browser.
integrations-files-tab = ファイル
integrations-files-eyebrow = プロバイダーのファイル
integrations-files-title = ファイル
integrations-files-desc = 接続済みアカウントのドライブ、ライブラリ、フォルダーを参照し、ファイルをプレビューして選択項目を General Bots Drive にインポートします。
integrations-files-refresh = ファイルを更新
integrations-files-provider = プロバイダー
integrations-files-search = ファイルを検索
integrations-files-search-placeholder = 名前を含む…
integrations-files-sort = ファイルを並べ替え
integrations-files-name = 名前
integrations-files-type = 種類
integrations-files-size = サイズ
integrations-files-modified = 更新日時
integrations-files-tree-aria = ドライブとフォルダー
integrations-files-breadcrumb-aria = フォルダーのパス
integrations-files-loading = ファイルを読み込み中…
integrations-files-table-aria = プロバイダーのファイル
integrations-files-select-all = このフォルダーのすべてのファイルを選択
integrations-files-more = さらにファイルを読み込む
integrations-files-destination = 保存先
integrations-files-bucket = GB バケット
integrations-files-format = エクスポート形式
integrations-files-destination-aria = 保存先フォルダー
integrations-files-reconnect = 再接続
integrations-files-import = GB にインポート
integrations-files-not-connected = 未接続
integrations-files-not-configured = 未設定
integrations-files-checking-connections = 接続済みアカウントを確認中…
integrations-files-connections-error = 接続済みアカウントを一覧表示できませんでした。
integrations-files-no-provider = このワークスペースに外部ドライブは接続されていません。
integrations-files-connection-ok = 接続済み
integrations-files-write-granted = インポート許可あり
integrations-files-read-only = 読み取り専用の権限です — 再接続してインポートを許可してください
integrations-files-loading-tree = ドライブとフォルダーを読み込み中…
integrations-files-tree-places = 場所
integrations-files-my-drive = マイドライブ
integrations-files-shared-account = 共有アイテム
integrations-files-search-sites = サイトを検索
integrations-files-sites = サイト
integrations-files-libraries = ライブラリ
integrations-files-no-libraries = このサイトには権限で読み取れるドキュメントライブラリがありません。
integrations-files-folder = フォルダー
integrations-files-google-native = Google ドキュメント
integrations-files-text = テキスト
integrations-files-error-not-connected = このワークスペースはアカウントに接続していません。
integrations-files-error-reconnect = 権限の有効期限が切れたか取り消されました — アカウントを再接続してください。
integrations-files-error-not-configured = この配置にはこのプロバイダーの OAuth クライアントがありません。
integrations-files-error-read-only = 権限は読み取り専用です — 再接続してインポートを許可してください。
integrations-files-error-rate-limited = プロバイダーがリクエストを制限しています — 後で再試行してください。
integrations-files-error-denied = 権限はこの項目を対象としていません。
integrations-files-error-not-found = 項目が存在しないか表示されません。
integrations-files-error-provider = プロバイダーがリクエストを完了できませんでした。
integrations-files-error-invalid = プロバイダーがこの要求を拒否しました。選択内容と保存先を確認してください。
integrations-files-error-mapping = 列のマッピングがこのリストと一致しません。
integrations-files-error-path = その保存先パスは許可されていません。
integrations-files-error-too-large = 選択内容が転送上限を超えています。
integrations-files-error-conflict = 読み取り後にリモート項目が変更されました。
integrations-files-error-drive = General Bots Drive リポジトリを利用できません。
integrations-files-error-csrf = セキュリティトークンがありません。ページを再読み込みして再試行してください。
integrations-files-error-generic = リクエストに失敗しました。
integrations-files-no-search-results = 現在のフォルダーにこの検索に一致するファイルはありません。
integrations-files-empty-folder = このフォルダーにファイルはありません。
integrations-files-preview-loading = プレビューを読み込み中…
integrations-files-preview-title = ファイルのプレビュー
integrations-files-folder-note = フォルダーは中身をすべてインポートします。個別のファイルを選ぶには開いてください。
integrations-files-sharepoint-preview-note = SharePoint ライブラリのファイルは SharePoint で開きます。データを GB に取り込むには、転送バーから SharePoint リストをインポートしてください。
integrations-files-preview-unsupported = この種類のファイルにはインラインプレビューがありません。
integrations-files-preview-load = プレビューを読み込む
integrations-files-open-provider = プロバイダーで開く
integrations-files-native-note = Google ドキュメントにはプレビューできるバイトがありません。インポート時にエクスポート形式を選んでください。
integrations-files-preview-unavailable = この接続ではこのプレビューを利用できません。
integrations-files-preview-too-large = このファイルはインラインプレビューには大きすぎます。インポートして全文を読んでください。
integrations-files-destination-unavailable = このアカウントで利用できる General Bots Drive の保存先がありません。
integrations-files-destination-choosing = 保存先を選択中…
integrations-files-destination-loading = フォルダーを読み込み中…
integrations-files-destination-empty = このフォルダーにサブフォルダーはありません — インポートはここに入ります。
integrations-files-kb = ナレッジベース
integrations-files-quota = { $total } 中 { $used } 使用済み（{ $percent }%）
integrations-files-selected-count = { $count } 件選択中
integrations-files-destination-to = 保存先 { $path }
integrations-files-importing = インポート中…
integrations-files-no-destination = 先に保存先フォルダーを選択してください。
integrations-files-no-selection = インポートするファイルを1つ以上選択してください。
integrations-files-sharepoint-site = SharePoint サイト
integrations-files-sharepoint-list = SharePoint リスト
integrations-files-sharepoint-note = SharePoint リストは保存先フォルダーに CSV として保存されます。ライブラリのドキュメントは SharePoint に残ります。
integrations-files-sharepoint-loading = SharePoint リストを読み込み中…
integrations-files-sharepoint-empty = このサイトには権限で読み取れるリストがありません。
integrations-files-sharepoint-site-required = 先に SharePoint サイトを選択してください。
integrations-files-sharepoint-list-required = インポートする SharePoint リストを選択してください。
integrations-files-sharepoint-site-invalid = 選択したサイト ID は無効です — サイトを選び直してください。
integrations-files-sharepoint-list-invalid = 選択したリスト ID は無効です — リストを選び直してください。
integrations-files-sharepoint-path = この保存先フォルダーとリスト名では許可されたパスになりません。
integrations-files-sharepoint-provenance = { $site } · { $list } · { $columns } 列 → { $destination }
integrations-files-sharepoint-provenance-unmapped = { $site } · { $list } → { $destination }
integrations-files-job-columns = { $count } 列
integrations-files-job-skipped = { $count } 件スキップ
integrations-files-job-retry-aria = 同じリクエストで { $name } を再試行
integrations-files-open-drive = Drive で開く
integrations-files-retry = 再試行
integrations-files-job-completed = インポート済み
integrations-files-job-partial = 一部失敗してインポート済み
integrations-files-job-failed = 失敗
integrations-files-job-running = インポート中…
integrations-files-job-progress = { $total } 中 { $done } 件 · { $failed } 件失敗
integrations-files-job-timeout = まだ実行中です — 後で転送一覧を確認してください。
integrations-files-jobs-title = インポート結果
integrations-files-refreshing = ファイルを更新中…
integrations-files-reconnect-hint = 「接続済み」でアカウントを再接続してから戻ってください。
integrations-files-provider-gdrive = Google Drive
integrations-files-provider-onedrive = OneDrive
integrations-files-provider-sharepoint = SharePoint


# Jobs tab — one-way bridge jobs (#3145)
integrations-jobs-tab = ジョブ
integrations-jobs-eyebrow = ブリッジジョブ
integrations-jobs-title = 転送ジョブ
integrations-jobs-desc = インポートとエクスポートはすべて一方向のジョブとして実行されます。進捗を確認し、項目ごとのレポートを読み、マージせずにバージョン競合を解決できます。
integrations-jobs-refresh = ジョブを更新
integrations-jobs-new = 新しいジョブ
integrations-jobs-loading = ジョブを読み込み中…
integrations-jobs-error = 転送ジョブを一覧できませんでした。
integrations-jobs-empty = 転送ジョブはまだありません。ファイルタブでインポートするか、ここで開始してください。
integrations-jobs-empty-filter = このフィルターに一致するジョブはありません。
integrations-jobs-search = ジョブを検索
integrations-jobs-search-placeholder = ソース、宛先、プロバイダー
integrations-jobs-direction = 方向
integrations-jobs-all-directions = すべての方向
integrations-jobs-direction-import = インポート
integrations-jobs-direction-export = エクスポート
integrations-jobs-direction-import-one = インポート
integrations-jobs-direction-export-one = エクスポート
integrations-jobs-all-statuses = すべての状態
integrations-jobs-status-running = 実行中
integrations-jobs-status-completed = 完了
integrations-jobs-status-partial = 一部失敗で完了
integrations-jobs-status-conflict = 競合
integrations-jobs-status-failed = 失敗
integrations-jobs-counters = インポート { $imported } · スキップ { $skipped } · 失敗 { $failed }
integrations-jobs-count = { $count } 件のジョブ
integrations-jobs-progress = { $total } 中 { $done }
integrations-jobs-progress-waiting = 選択範囲を計測中…
integrations-jobs-job-id = ジョブ
integrations-jobs-created = 作成
integrations-jobs-updated = 更新
integrations-jobs-duration = 所要時間
integrations-jobs-source = ソース
integrations-jobs-destination = 宛先
integrations-jobs-detail = ジョブの詳細
integrations-jobs-detail-loading = ジョブを読み込み中…
integrations-jobs-entry-imported = インポート済み
integrations-jobs-entry-skipped = スキップ
integrations-jobs-entry-failed = 失敗
integrations-jobs-entry-conflict = 競合
integrations-jobs-entry-planned = 予定（ドライラン）
integrations-jobs-entry-created = 作成済み
integrations-jobs-entry-updated = 更新済み
integrations-jobs-error-title = ジョブは失敗しました
integrations-jobs-error-hint = 接続済みタブでアカウントを再接続し、ジョブを再実行してください。
integrations-jobs-error-too-large = 選択範囲がジョブの上限を超えています。
integrations-jobs-error-path = このパスは許可されていません。
integrations-jobs-error-invalid = リクエストは拒否されました。
integrations-jobs-error-mapping = 列マッピングは拒否されました。
integrations-jobs-reconnect-hint = 接続済みタブでアカウントを再接続し、ジョブを再実行してください。
integrations-jobs-report = 項目ごとのレポート
integrations-jobs-report-count = { $count } 件
integrations-jobs-report-item = 項目
integrations-jobs-report-status = 状態
integrations-jobs-report-detail = 詳細
integrations-jobs-report-bytes = バイト
integrations-jobs-report-empty = 項目ごとの記録はありません。
integrations-jobs-report-truncated = レポートは 200 件までです。集計値はジョブ全体を対象とします。
integrations-jobs-stat-imported = インポート
integrations-jobs-stat-skipped = スキップ
integrations-jobs-stat-failed = 失敗
integrations-jobs-stat-bytes = バイト
integrations-jobs-conflict-title = バージョン競合 — マージは行われていません
integrations-jobs-conflict-desc = プロバイダーはこのジョブが使ったバージョンの後にファイルを変更しました。選択するまで両方の内容はそのまま残ります。
integrations-jobs-conflict-name = ファイル
integrations-jobs-conflict-local = ジョブのバージョン
integrations-jobs-conflict-remote = プロバイダーのバージョン
integrations-jobs-conflict-remote-id = プロバイダーの項目
integrations-jobs-conflict-replace = プロバイダーのコピーを置き換える
integrations-jobs-conflict-replace-hint = 上に表示されたバージョンで保護したまま、GB のコピーでプロバイダーのコピーを上書きします。
integrations-jobs-conflict-keep = プロバイダーのコピーを保持
integrations-jobs-conflict-keep-hint = プロバイダーには何も書き込みません。
integrations-jobs-conflict-kept = プロバイダーのコピーを保持しました。何も書き込んでいません。
integrations-jobs-conflict-replaced = プロバイダーのコピーを置き換える新しいエクスポートジョブを開始しました。
integrations-jobs-conflict-confirm = プロバイダーのコピーを GB のコピーで置き換えますか？プロバイダーのバージョンが表示中のものである必要があります。
integrations-jobs-conflict-unsupported = この競合はここでは解決できません。競合として記録されたレポート項目を確認してください。
integrations-jobs-rerun = 再実行
integrations-jobs-rerun-hint = 再度のインポートでは既に取り込んだファイルをスキップします。
integrations-jobs-rerun-running = 開始中…
integrations-jobs-rerun-export-hint = プロバイダーに二重のコピーを作らないため、エクスポートは再実行しません。
integrations-jobs-rerun-sharepoint-hint = 列マッピングはジョブに保存されません — 新しいジョブから開始してください。
integrations-jobs-notice-created = ジョブを開始しました: { $id }
integrations-jobs-open-files = ファイルを開く
integrations-jobs-new-eyebrow = 一方向ブリッジ
integrations-jobs-new-title = 新しいジョブ
integrations-jobs-new-desc = インポートはプロバイダーに書き込まず、エクスポートは General Bots に読み戻しません。
integrations-jobs-mode = ジョブの種類
integrations-jobs-mode-export = GB ファイルをエクスポート
integrations-jobs-mode-import = SharePoint リストをインポート
integrations-jobs-provider-empty = このジョブを実行できる接続済みプロバイダーがありません。接続済みタブで接続してください。
integrations-jobs-key = バケット内のパス
integrations-jobs-key-placeholder = reports/q3.csv
integrations-jobs-name = プロバイダー上の名前
integrations-jobs-name-hint = 空欄の場合はパスの最後の部分を使います。
integrations-jobs-pick-file = エクスポートする GB ファイル
integrations-jobs-no-file = ファイルが選択されていません
integrations-jobs-file-aria = GB バケットのパス
integrations-jobs-file-empty = このフォルダーにファイルはありません。
integrations-jobs-destination-folder = プロバイダーのフォルダー
integrations-jobs-folder-aria = プロバイダーのフォルダーパス
integrations-jobs-folder-root = ルート
integrations-jobs-folder-loading = フォルダーを読み込み中…
integrations-jobs-folder-empty = サブフォルダーはありません。
integrations-jobs-folder-error = フォルダーを一覧できませんでした。
integrations-jobs-folder-hint = 現在のフォルダーがファイルの書き込み先です。
integrations-jobs-sharepoint-site = サイト
integrations-jobs-sharepoint-list = リスト
integrations-jobs-sharepoint-loading = 読み込み中…
integrations-jobs-sharepoint-columns-empty = リストを選ぶと列が表示されます。
integrations-jobs-mapping = 列マッピング（CSV ヘッダー → リスト列）
integrations-jobs-mapping-hint = チェックを外した列は CSV に含まれません。
integrations-jobs-mapping-header = CSV ヘッダー
integrations-jobs-conflict-policy = 宛先が既に存在する場合
integrations-jobs-policy-skip = スキップ
integrations-jobs-policy-overwrite = 上書き
integrations-jobs-policy-keep-both = 両方保持
integrations-jobs-dry-run = ドライラン — 件数と検証のみ、書き込みなし
integrations-jobs-run = ジョブを開始
integrations-jobs-run-running = 開始中…
integrations-jobs-field-required = 必須項目を入力してください。

integrations-jobs-status-scheduled = スケジュール済み
integrations-jobs-status-paused = 一時停止
integrations-jobs-status-cancelled = キャンセル済み
integrations-jobs-control-running = ジョブを更新しています…
integrations-jobs-control-ok = ジョブの状態を更新しました。
integrations-jobs-pause = 一時停止
integrations-jobs-resume = 再開
integrations-jobs-cancel = キャンセル
integrations-jobs-retry = 再試行
integrations-jobs-audit = 監査トレイル
integrations-jobs-audit-loading = 監査トレイルを読み込み中…
integrations-jobs-audit-action = 操作
integrations-jobs-audit-outcome = 結果
integrations-jobs-audit-counts = 件数
integrations-jobs-audit-at = 日時
integrations-jobs-paused-revoked = 接続が取り消されました。再接続してからジョブを再開してください。
integrations-jobs-dead-letter-hint = このジョブは再試行を使い切りました。再試行すると新しい回数制限付きの試行を開始します。
integrations-jobs-dead-letter = デッドレター
integrations-jobs-schedule = スケジュール
integrations-jobs-schedule-hint = 任意。cron: 分 時 日 月 曜日、every:分、once:RFC3339。Drive と OneDrive のみ。

integrations-jobs-schedule-prompt = cron: 分 時 日 月 曜日、every:分 または once:RFC3339
integrations-jobs-scheduled-ok = ジョブをスケジュールしました。

integrations-jobs-reconcile-title = 試行間の照合
integrations-jobs-reconcile-attempts = { $count } 回の試行
integrations-jobs-reconcile-count = { $count } 行 · { $attempts } 回の試行
integrations-jobs-reconcile-filter = 表示
integrations-jobs-reconcile-filter-all = すべての結果
integrations-jobs-reconcile-filter-failing = まだ失敗
integrations-jobs-reconcile-filter-recovered = 回復済み
integrations-jobs-reconcile-filter-unverified = 未検証
integrations-jobs-reconcile-summary = インポート { $imported } · スキップ { $skipped } · 未解決 { $unresolved }
integrations-jobs-reconcile-missing = { $missing } 件はどの試行でも報告されていません。
integrations-jobs-reconcile-verification = 宛先の検証: 検証済み { $verified } · 未検証 { $unverified }
integrations-jobs-reconcile-verification-unavailable = 宛先の検証を利用できません。インポート済みの項目は未検証のままです。
integrations-jobs-reconcile-verify = 宛先を検証
integrations-jobs-reconcile-verifying = 宛先を検証しています…
integrations-jobs-reconcile-item = 項目
integrations-jobs-reconcile-revision = リビジョン
integrations-jobs-reconcile-initial = 初回の結果
integrations-jobs-reconcile-last = 最後の試行
integrations-jobs-reconcile-remaining = 残りの操作
integrations-jobs-reconcile-open = 項目を確認
integrations-jobs-reconcile-back = 照合に戻る
integrations-jobs-reconcile-reason = 最後の理由
integrations-jobs-reconcile-no-reason = 理由は記録されていません。
integrations-jobs-reconcile-unverified = 未検証
integrations-jobs-reconcile-unavailable = 利用不可
integrations-jobs-reconcile-verified-at = { $at } に検証
integrations-jobs-reconcile-action-retry = 未解決を再試行
integrations-jobs-reconcile-action-verify = 検証
integrations-jobs-reconcile-action-none = なし
integrations-jobs-reconcile-action-skipped = ポリシーによりスキップ
integrations-jobs-reconcile-action-conflict = 競合を解決
integrations-jobs-reconcile-action-planned = 待機中
integrations-jobs-reconcile-empty = この範囲には項目ごとの結果が記録されていません。
integrations-jobs-reconcile-action-previous = 置き換え済み

# Banking category (#4385/#4386)
integrations-category-banking = 銀行
integrations-banking-profile-title = 銀行アクセス
integrations-banking-read-only = 読み取り専用
integrations-banking-location = 対応地域
integrations-banking-account-types = 口座タイプ
integrations-banking-permissions = 読み取り権限
integrations-banking-not-specified = 指定なし
integrations-banking-no-permissions = 読み取り権限は宣言されていません
integrations-banking-safety-note = 詳細を開いたりフィルターを変更しても、同意、インポート、支払い、送金は開始されません。
integrations-banking-unavailable = このプロバイダーにはまだ読み取りアダプターがありません。何も要求されません。
integrations-banking-masked-accounts = マスクされた口座
integrations-banking-consent-status = 同意: { $status }
integrations-banking-last-verified = 最終検証済み同期: { $when }
integrations-banking-never-verified = まだ検証されていません
integrations-banking-no-account = 承認された口座はありません
integrations-banking-connection-title = 銀行接続
integrations-banking-institution = 金融機関
integrations-banking-consent-condition = 同意の状態
integrations-banking-data-freshness = データの鮮度
integrations-banking-freshness-fresh = 最新
integrations-banking-freshness-pending = 検証待ち
integrations-banking-freshness-stale = 古い — 更新が必要
integrations-banking-freshness-expired = 同意期限切れ
integrations-banking-freshness-revoked = アクセス取り消し済み
integrations-banking-freshness-never = まだ検証されていません
integrations-banking-next-action = 次の操作
integrations-banking-action-sync = データを更新
integrations-banking-action-renew = アクセスを更新
integrations-banking-action-reconnect = アカウントを再接続
integrations-banking-action-select-accounts = アカウントを選択
integrations-banking-action-none = 操作は不要
integrations-banking-sync-state = 同期: { $state }
integrations-banking-sync-never-synced = 未同期
integrations-banking-sync-in-progress = 進行中
integrations-banking-sync-succeeded = 成功
integrations-banking-sync-failed = 失敗
integrations-banking-sync-disconnected = 切断
integrations-banking-sync-unsupported = 未対応

# Category labels, availability and action states (#4385)
integrations-category-featured = おすすめ
integrations-category-llm = LLMプロバイダー
integrations-category-productivity = 生産性
integrations-category-developer = 開発者
integrations-category-startups = スタートアップ
integrations-category-small-business = 中小企業
integrations-category-finance = 金融
integrations-category-social-messaging = ソーシャル・メッセージング
integrations-category-lifestyle = ライフスタイル
integrations-availability-ready = アシスタントで利用可能
integrations-availability-partial = 一部実装: { $total } 件中 { $implemented } 件のアクションを実装
integrations-availability-unconfigured = 未設定
integrations-availability-unsupported = 非対応
integrations-availability-unavailable = 利用不可
integrations-action-unavailable = 利用不可

# Bank-feed import (#4387)
integrations-banking-import-title = 銀行取引のインポート
integrations-banking-import-last-attempt = 最後の試行
integrations-banking-import-last-success = 最後の成功
integrations-banking-import-never = なし
integrations-banking-import-run-state = 実行状態
integrations-banking-import-state-verified = 検証済み
integrations-banking-import-state-partial = 一部完了
integrations-banking-import-state-failed = 失敗
integrations-banking-import-state-revoked = 取り消し済み
integrations-banking-import-state-running = 実行中
integrations-banking-import-state-pending = 待機中
integrations-banking-import-state-unknown = 未実行
integrations-banking-import-counts-label = 今回の実行
integrations-banking-import-counts = 追加 { $added } · 更新 { $updated } · スキップ { $skipped } · 失敗 { $failed }
integrations-banking-import-quarantined = 確認のため隔離: { $count }
integrations-banking-import-refresh = 取引を更新
integrations-banking-import-refreshing = 銀行取引をインポート中…
integrations-banking-import-refresh-ok = インポート検証済み: 追加 { $added } · 更新 { $updated } · スキップ { $skipped } · 失敗 { $failed }
integrations-banking-import-refresh-partial = 問題付きで完了しました: 失敗 { $failed }。以前の検証済みデータは保持されました。
integrations-banking-import-refresh-failed = インポートを実行できませんでした: { $reason }
integrations-banking-import-no-run = まだインポートは実行されていません。
integrations-banking-import-revoked-note = アクセスは取り消されました。更新する前にアカウントを再接続してください。
integrations-banking-import-error-connector-unavailable = このプロバイダーにはまだ読み取りアダプターがありません。
integrations-banking-import-error-consent-inactive = 銀行の同意が有効ではありません。
integrations-banking-import-error-consent-revoked-before-commit = インポートの確定前にアクセスが取り消されました。
integrations-banking-import-error-provider-rate-limited = プロバイダーがリクエストを制限しています。しばらくしてから再試行してください。
integrations-banking-import-error-provider-unavailable = プロバイダーを利用できません。後で再試行してください。
integrations-banking-import-error-generic = インポートに失敗しました。

# Plaid institution eligibility and sync states (#4391)
integrations-banking-institution-eligibility = 金融機関の適格性
integrations-banking-eligible = 読み取り専用の取引フィードに利用可能
integrations-banking-ineligible = インポート不可: { $reason }
integrations-banking-missing-transactions-product = この金融機関では Transactions 製品が有効になっていません。
integrations-banking-missing-permission = 付与に口座・残高・取引の読み取り権限がありません。再認証して読み取りスコープを許可してください。
integrations-banking-unsupported-account = この口座タイプは読み取り専用の取引インポートに対応していません。
integrations-banking-account-not-granted = この口座は付与で選択されていません。
integrations-banking-selected-accounts = 選択した口座: { $accounts }
integrations-banking-reauthorize = 再認証
integrations-banking-sync-now = 取引を更新
integrations-banking-sync-queued = この金融機関の更新はすでに予約されています。
integrations-banking-pending-review = 変更または削除された確認済み取引は、再度適用する前にレビューが必要です。
integrations-banking-reauth-required = 取引を更新する前に再認証が必要です。
integrations-banking-institution-unavailable = 金融機関は一時的に利用できません。最後に検証済みの同期は保持されます。
integrations-banking-rate-limited = プロバイダーが更新を制限しました。しばらくしてから再試行してください。
integrations-banking-checklist-title = インポート前の確認
integrations-banking-plaid-coverage = Plaid は選択された米国・カナダの金融機関に対応します。適格性は金融機関、口座、Transactions 製品ごとに検証されます。
integrations-banking-account-separate = 金融機関、口座の識別情報、通貨は選択した口座ごとに分けて保持されます。

# Wise read-only balance statements (#4393)
integrations-banking-wise-title = Wise 残高明細
integrations-banking-wise-profile = Wise プロフィール
integrations-banking-wise-balance = Wise 残高
integrations-banking-wise-currency = 選択した通貨
integrations-banking-wise-period = 最後に検証した明細期間
integrations-banking-wise-period-start = 明細開始日
integrations-banking-wise-period-end = 明細終了日
integrations-banking-wise-last-verified = 最後に検証した明細期間: { $when }
integrations-banking-wise-never-verified = 未検証
integrations-banking-wise-not-reported = 未報告
integrations-banking-wise-load-profiles = プロフィールを読み込む
integrations-banking-wise-load-balances = 残高を読み込む
integrations-banking-wise-select-profile = プロフィールを選択
integrations-banking-wise-select-balance = 少なくとも 1 つの残高を選択
integrations-banking-wise-sync = 明細をインポート
integrations-banking-wise-syncing = Wise 明細をインポート中…
integrations-banking-wise-verified = Wise 明細を検証してインポートしました。
integrations-banking-wise-permission-missing = 明細の権限がありません: Wise トークンまたは許可は残高のみ読み取れます。以前に検証した履歴は保持されました。
integrations-banking-wise-reauthorization-required = Wise は明細を読み取る前に再認証を要求しています。
integrations-banking-wise-access-unsupported = この Wise プロフィールまたは残高は残高明細に対応していません。
integrations-banking-wise-partial-response = Wise が不完全な明細を返しました。何も確定されず、最後に検証した期間が保持されました。
integrations-banking-wise-consent-required = インポート前に、明細の読み取り権限を含む読み取り専用の銀行アクセスを承認してください。
integrations-banking-wise-account-not-authorized = 選択した残高はこの接続の承認済み残高に含まれていません。
integrations-banking-wise-sync-failed = 明細リクエストに失敗しました。
integrations-banking-wise-no-profiles = このトークンで報告された Wise プロフィールはありません。
integrations-banking-wise-no-balances = この Wise プロフィールで報告された残高はありません。
integrations-banking-wise-safety-note = 選択した残高には、範囲を限定した読み取り専用の明細期間のみをリクエストします。残高、手数料、換算行は分けて保持され、送金は決して許可されません。
integrations-banking-wise-capability-disabled = Wise の明細機能は無効です。プロフィール、残高、既存の明細履歴は変更されません。
integrations-banking-wise-capability-enabled = Wise の明細機能は有効です。
integrations-banking-wise-capability-disable = 明細を無効にする
integrations-banking-wise-capability-enable = 明細を有効にする

# Read-only banking consent lifecycle (#4386)
integrations-banking-consent-panel-title = 銀行の同意
integrations-banking-status-active = 有効
integrations-banking-status-pending = 認可待ち
integrations-banking-status-expired = 同意期限切れ
integrations-banking-status-revoked = 取り消し済み
integrations-banking-status-denied = 拒否またはキャンセル
integrations-banking-status-failed = 認可に失敗しました
integrations-banking-status-none = 未認可
integrations-banking-authorize = 読み取り専用アクセスを認可
integrations-banking-reconnect = 再接続
integrations-banking-renew = アクセスを更新
integrations-banking-revoke = アクセスを取り消す
integrations-banking-revoke-confirm = 銀行アクセスを取り消しますか？読み取り専用の許可と保存済み認証情報は削除されますが、確定済みの支払いと監査履歴は保持されます。
integrations-banking-revoke-title = 銀行アクセスを取り消す
integrations-banking-revoked = 銀行アクセスを取り消しました。
integrations-banking-revoked-pending = ローカルアクセスは取り消されました。プロバイダー側の認証情報の削除は保留中です。
integrations-banking-revoke-failed = 銀行アクセスを取り消せませんでした。変更はありません。
integrations-banking-vault-unavailable = 認証情報ボールトを利用できません。何も認可されていません。後で再試行してください。
integrations-banking-permission-denied = この銀行ワークスペースを接続する権限がありません。
integrations-banking-start-failed = 認可を開始できませんでした。アクセスは許可されていません。
integrations-banking-redirect = プロバイダーの認可へリダイレクトしています…
integrations-banking-expires = 同意の有効期限 { $when }
integrations-banking-expired = 同意期限切れ { $when }
integrations-banking-provider-revocation-pending = プロバイダー側の取り消し処理は保留中です。
integrations-banking-environment = 環境
integrations-banking-scopes = 付与された権限
integrations-banking-no-scopes = 権限は付与されていません
integrations-banking-affected-accounts = 対象口座
integrations-banking-denied-detail = プロバイダーで認可がキャンセルまたは拒否されました。有効な許可は作成されていません。
integrations-banking-failed-detail = 認可が完了せず、有効な許可は作成されていません。再試行してください。
integrations-banking-expired-detail = この同意は期限切れです。更新または再接続して再認可してください。
integrations-banking-revoked-detail = アクセスは取り消されました。読み取り専用アクセスを再許可するには再接続してください。
integrations-banking-pending-detail = プロバイダーの認可待ちです。完了するまで有効にはなりません。
integrations-banking-import-permission = 残高、明細、取引の読み取りのみです。送金、支払い、Pix は許可されません。
integrations-banking-connection-unavailable = この接続には有効な読み取り専用の同意がありません。使用するにはアクセスを認可してください。
integrations-oauth-partial = 認可は部分的な許可のみ返しました。アクセスは拡大されていません。

integrations-banking-active-detail = 選択した口座に対して読み取り専用アクセスが有効です。
integrations-banking-workspace-context = この操作にはワークスペースのコンテキストが必要です。

# Pluggy Open Finance Brazilian business account pilot (#4388)
integrations-banking-pluggy-title = Pluggy Open Finance パイロット
integrations-banking-pluggy-env-sandbox = サンドボックス
integrations-banking-pluggy-env-production = 本番 (確認待ち)
integrations-banking-pluggy-account-types = 対応口座タイプ
integrations-banking-pluggy-account-type-checking = 事業用当座預金
integrations-banking-pluggy-account-type-savings = 事業用貯蓄預金 (非対応)
integrations-banking-pluggy-account-type-unsupported = 非対応の口座タイプ
integrations-banking-pluggy-pending-approval = 承認待ち
integrations-banking-pluggy-approval-pending = 追加承認待ち
integrations-banking-pluggy-approval-complete = 追加承認なし
integrations-banking-pluggy-expiry = 同意の有効期限
integrations-banking-pluggy-expires = 同意は { $when } に期限切れ
integrations-banking-pluggy-revoked-at = 取り消し
integrations-banking-pluggy-limitation = 制限
integrations-banking-pluggy-read-only-note = 選択したブラジル事業用口座の残高と取引のみを読み取ります。送金、支払い、Pix の開始は決して要求しません。
integrations-banking-pluggy-production-pending = 契約済みの Pluggy 権限が確認されるまで本番は無効です。パイロットはサンドボックス環境を使用します。
integrations-banking-pluggy-load-matrix = サポート一覧を読み込む
integrations-banking-pluggy-matrix-title = サポート一覧
integrations-banking-pluggy-enabled = 有効
integrations-banking-pluggy-disabled = 無効
integrations-banking-pluggy-discover-institutions = 金融機関を検索
integrations-banking-pluggy-institution-select = 金融機関を選択
integrations-banking-pluggy-item-id = Pluggy アイテム ID
integrations-banking-pluggy-item-required = 先に Pluggy アイテム ID を入力または検索してください。
integrations-banking-pluggy-connector-id = コネクタ ID
integrations-banking-pluggy-consent-id = 同意 ID
integrations-banking-pluggy-check-status = プロバイダー状態を確認
integrations-banking-pluggy-status-checked = プロバイダーの認可状態を確認しました。
integrations-banking-pluggy-load-accounts = 対象口座を読み込む
integrations-banking-pluggy-accounts-title = 対象の事業用口座
integrations-banking-pluggy-no-accounts = このアイテムに対して対象の BRL 事業用口座が報告されませんでした。
integrations-banking-pluggy-activate = 読み取り専用の同意を有効化
integrations-banking-pluggy-activated = 選択した口座の読み取り専用同意を有効化しました。
integrations-banking-pluggy-refresh = 同意状態を更新
integrations-banking-pluggy-refreshed = 同意状態を更新しました。
integrations-banking-pluggy-sync = 取引をインポート
integrations-banking-pluggy-syncing = Pluggy 取引をインポート中…
integrations-banking-pluggy-sync-verified = インポート検証済み: 追加 { $added } · 更新 { $updated } · スキップ { $skipped } · 失敗 { $failed }
integrations-banking-pluggy-sync-partial = インポートは問題付きで完了しました: 失敗 { $failed }。既存の検証済みデータは保持されました。
integrations-banking-pluggy-select-account = 対象の事業用口座を少なくとも 1 つ選択してください。
integrations-banking-pluggy-revoke = Pluggy アクセスを取り消す
integrations-banking-pluggy-pilot-denied = このワークスペースは Pluggy パイロットが有効ではないか、権限がありません。
integrations-banking-pluggy-invalid-request = リクエストは受け付けられませんでした。プロバイダー ID と口座選択を確認してください。
integrations-banking-pluggy-provider-unavailable = Pluggy は現在利用できません。後でもう一度お試しください。
integrations-banking-pluggy-failed = Pluggy リクエストに失敗しました。変更はありません。
integrations-banking-pluggy-limitation-pending-authorization = プロバイダーの認可待ちです。
integrations-banking-pluggy-limitation-pending-approval = プロバイダーの追加承認が必要です。
integrations-banking-pluggy-limitation-consent-revoked = プロバイダー側でアクセスが取り消されました。
integrations-banking-pluggy-limitation-consent-expired = プロバイダー側で同意が期限切れになりました。
integrations-banking-pluggy-limitation-unsupported-account-type = パイロットでは非対応の口座タイプです。
integrations-banking-pluggy-limitation-unsupported-currency = BRL の事業用口座のみ対応しています。
integrations-banking-pluggy-limitation-production-permissions-pending = 本番権限はプロバイダー確認待ちです。
integrations-banking-pluggy-limitation-transactions-not-verified = この金融機関では取引機能が未検証です。
integrations-banking-pluggy-limitation-connector-not-reported = プロバイダーのコネクタ ID が報告されていません。
integrations-banking-pluggy-limitation-authorization-failed = プロバイダーの認可に失敗したか拒否されました。
integrations-banking-pluggy-limitation-generic = プロバイダーから制限が報告されました。

integrations-banking-truelayer-eligibility-title = TrueLayer 口座の適格性
integrations-banking-truelayer-check-eligibility = 適格性を確認
integrations-banking-truelayer-eligible = 読み取り専用のインポート対象: { $count } 件の口座
integrations-banking-truelayer-not-eligible = インポート対象外: { $reason }
integrations-banking-truelayer-needs-selection = 適格性を確認する前に、対応する金融機関と法人向け口座を選択してください。

# Plaid read-only feed controls (#4391)
integrations-banking-plaid-panel-title = Plaid 読み取り専用フィード
integrations-banking-plaid-country = 国 (US または CA)
integrations-banking-plaid-institution-id = 金融機関 ID
integrations-banking-plaid-institution-name = 金融機関名
integrations-banking-plaid-granted-accounts = 選択した口座 ID（カンマ区切り）
integrations-banking-plaid-accounts = 口座メタデータ（JSON または行: id|サブタイプ|通貨|国|マスク）
integrations-banking-plaid-business = ビジネス口座
integrations-banking-plaid-transactions-product = Transactions 製品が利用可能
integrations-banking-plaid-public-token = Link パブリックトークン
integrations-banking-plaid-check-eligibility = 利用可否を確認
integrations-banking-plaid-link = Plaid Link に進む
integrations-banking-plaid-exchange = 交換して接続
integrations-banking-plaid-sync = Plaid 取引を更新
integrations-banking-plaid-disconnect = Plaid を切断
integrations-banking-plaid-ready = インポート可能
integrations-banking-plaid-not-ready = インポート不可
integrations-banking-plaid-sync-result = インポート確認済み: 追加 { $added } · 更新 { $updated } · スキップ { $skipped } · 失敗 { $failed }

# #4577 — shared publishing contract capabilities and connection health
integrations-publishing-eyebrow = 公開先
integrations-publishing-title = 公開機能と接続
integrations-publishing-desc = 公開先ごとの型付き契約：対応メディア、上限、認証、トークン更新、接続の状態。
integrations-publishing-refresh = 公開情報を更新
integrations-publishing-loading = 公開機能を読み込み中
integrations-publishing-error = 公開機能を利用できません
integrations-publishing-loaded = {count} 件の公開先
integrations-publishing-error-title = 公開マトリクスを利用できません
integrations-publishing-error-desc = 共有公開契約がこのリクエストに応答しませんでした。
integrations-publishing-table-caption = 公開先ごとの機能マトリクスと接続状態
integrations-publishing-col-destination = 公開先
integrations-publishing-col-media = メディア
integrations-publishing-col-limits = 上限
integrations-publishing-col-auth = 認証
integrations-publishing-col-targets = 対象
integrations-publishing-col-connection = 接続
integrations-publishing-media-text = テキスト
integrations-publishing-media-image = 画像
integrations-publishing-media-video = 動画
integrations-publishing-media-link = リンク
integrations-publishing-none = なし
integrations-publishing-caption-limit = {count} 文字
integrations-publishing-async = 非同期アップロード + ポーリング
integrations-publishing-sync = 同期公開
integrations-publishing-refresh-supported = トークン更新に対応
integrations-publishing-refresh-unsupported = トークン更新なし
integrations-publishing-scopes = {count} スコープ
integrations-publishing-scopes-label = スコープ
integrations-publishing-expires = {when} に期限切れ
integrations-publishing-not-connected = 未接続
integrations-publishing-connect = 接続
integrations-publishing-no-connection = 接続不要
integrations-publishing-reconnect = 再接続
integrations-publishing-disconnect = 切断
integrations-publishing-disconnect-confirm = この公開先を切断しますか？接続は削除されますが、Vault の認証情報は再利用できる状態で残ります。
integrations-publishing-disconnected = 公開接続を切断しました
integrations-publishing-disconnect-failed = 公開接続を切断できませんでした
integrations-publishing-health-healthy = 正常
integrations-publishing-health-expiring = 期限間近
integrations-publishing-health-unverified = 未検証
integrations-publishing-health-error = テスト失敗
integrations-publishing-health-expired = 期限切れ
integrations-publishing-health-reauth = 再接続が必要
integrations-publishing-health-revoked = 取り消し済み
integrations-publishing-detail-title = 公開契約
integrations-publishing-contract-version = 契約 v{version}

# #4581 — Bluesky handle + app password connection and publishing limits
integrations-bluesky-connect-note = Bluesky のハンドルと専用のアプリパスワードで接続します。どちらも Vault に保存され、ボット設定には書き込まれません。
integrations-bluesky-publishing-note = テキスト、リッチテキスト facets 付きリンク、画像、MP4 動画に対応します。メディアは検証され、動画ジョブは処理完了までポーリングされます。
integrations-publishing-image-limit = 画像は最大 {limit}
integrations-publishing-video-limit = 動画は最大 {limit}
integrations-publishing-video-duration-limit = 動画は最大 {seconds} 秒
integrations-publishing-aspect-range = アスペクト比 {min}–{max}
integrations-publishing-link-facets = リンク + facets

# #4589 — Discord の Webhook/Bot 接続、チャンネル選択、公開制限
integrations-discord-connect-note = Discord チャンネルの Webhook URL または Bot トークンで接続します。どちらも Vault に保存されます。Bot を接続した後はチャンネル選択から権限のあるテキストまたはアナウンスチャンネルを選びます。
integrations-discord-publishing-note = テキストは最大 2000 文字、PNG/JPEG/GIF/WebP 画像と MP4/WebM 動画添付は最大 10 MiB です。権限、レート制限、チャンネル種別、ファイルサイズのエラーは別チャンネルへフォールバックせず受領ごとに報告されます。
integrations-discord-picker-title = Discord チャンネル
integrations-discord-picker-desc = 保存済みの Bot トークンでサーバーと書き込み可能なチャンネルを取得し、公開先チャンネルを保存します。
integrations-discord-picker-connect-first = サーバーを取得してチャンネルを選ぶには Discord Bot トークンを接続してください。Webhook 接続は Webhook 固定のチャンネルに投稿します。
integrations-discord-picker-guild = サーバー
integrations-discord-picker-channel = チャンネル
integrations-discord-picker-load = サーバーを読み込む
integrations-discord-picker-loading = Discord のサーバーとチャンネルを読み込み中…
integrations-discord-picker-save = チャンネルを保存
integrations-discord-picker-saving = Discord チャンネルを保存中…
integrations-discord-picker-saved = Discord チャンネルを保存しました。
integrations-discord-picker-error = Discord チャンネルの取得または選択に失敗しました。
integrations-discord-picker-webhook-fixed = この接続は Webhook を使用しており固定チャンネルへ投稿します。チャンネルを変えるには Webhook URL をローテーションしてください。
integrations-discord-picker-no-guilds = この Bot トークンでサーバーが返されませんでした。
integrations-discord-picker-no-channels = このサーバーで書き込み可能なテキストまたはアナウンスチャンネルが返されませんでした。
integrations-discord-picker-select-guild = 先にサーバーを選択してください。
integrations-discord-picker-select-channel = 保存するテキストまたはアナウンスチャンネルを選択してください。
integrations-discord-picker-selected = 選択中のチャンネル: {channel}
integrations-publishing-image-types = 画像形式: {types}
integrations-publishing-video-types = 動画形式: {types}
integrations-publishing-attachments-limit = 1 投稿あたり最大 {count} 添付

# #4587 — Mastodon インスタンス接続、アカウント確認、公開制限
integrations-mastodon-connect-note = 公開 HTTPS の Mastodon インスタンスに、read:accounts、read:statuses、write:media、write:statuses を持つアクセストークンで接続します。トークンは Vault に保存され、インスタンスのホストに紐付けられます。
integrations-mastodon-publishing-note = 最大 500 文字のステータス（公開範囲、スポイラー/CW テキスト付き）と、16 MiB までの PNG/JPEG/GIF/WebP 画像または MP4/WebM/QuickTime 動画 1 件を投稿できます。ステータス作成前に非同期メディア処理をポーリングします。
integrations-mastodon-account-label = 認証済みアカウント: {account}
integrations-mastodon-account-error = この接続の Mastodon アカウントを確認できませんでした。

# #4583 — Google Business Profile の OAuth、拠点選択、ローカル投稿の制限
integrations-google-business-connect-note = 専用の business.manage スコープで Google OAuth に接続します。アクセストークンとリフレッシュトークンは Vault に保存されます。接続後、Business Profile のアカウントと拠点を選択してください。
integrations-google-business-publishing-note = テキストは 1500 文字まで、HTTPS の公開 JPEG/PNG 写真を 1 枚（5 MB まで）、コールトゥアクションのリンクに対応します。動画のローカル投稿は明示的に拒否され、クォータや API のエラーはレシートごとに報告されます。
integrations-google-business-picker-title = Google Business Profile 拠点
integrations-google-business-picker-desc = 保存された Google トークンでアカウントと拠点を取得し、ローカル投稿に使う拠点を保存します。
integrations-google-business-picker-connect-first = Google OAuth で Google Business Profile に接続して、アカウントと拠点を選択してください。
integrations-google-business-picker-account = アカウント
integrations-google-business-picker-location = 拠点
integrations-google-business-picker-load = アカウントを読み込む
integrations-google-business-picker-loading = Google Business Profile のアカウントと拠点を読み込み中…
integrations-google-business-picker-save = 拠点を保存
integrations-google-business-picker-saving = Google Business Profile の拠点を保存中…
integrations-google-business-picker-saved = Google Business Profile の拠点を保存しました。
integrations-google-business-picker-error = Google Business Profile のアカウントまたは拠点の取得に失敗しました。
integrations-google-business-picker-no-accounts = この Google アカウントで Business Profile アカウントが返されませんでした。
integrations-google-business-picker-no-locations = この Business Profile アカウントで拠点が返されませんでした。
integrations-google-business-picker-select-account = 先にアカウントを選択してください。
integrations-google-business-picker-select-location = 保存する拠点を選択してください。
integrations-google-business-picker-selected = 選択した拠点: {location}

# #4578 — LinkedIn Organic member/page connection, author discovery and publishing limits
integrations-linkedin-organic-connect-note = LinkedIn の OAuth 2.0 アクセストークンと、任意のメンバーまたは組織ページのセレクターで接続します。トークンは Vault に保存され、メンバー ID と組織 ID は非シークレットのターゲットセレクターです。
integrations-linkedin-organic-publishing-note = テキストは最大 3000 文字、PNG/JPEG/GIF 画像は最大 10 MiB、MP4 動画は最大 5 GiB かつ 15 分です。メンバー/ページの投稿者を LinkedIn から検出し、アップロードには initializeUpload、各投稿には LinkedIn-Version ヘッダーを使用します。

# #4579 — Threads OAuth 接続、ユーザー ID 解決、公開制限
integrations-threads-connect-note = Threads API のユースケースと threads_basic、threads_content_publish スコープを持つ Meta アプリで Threads に接続します。認可トークンは Vault に保存され、ボット設定には書き込まれません。
integrations-threads-publishing-note = テキストは最大 500 文字、JPEG/PNG 画像は最大 8 MB、MP4/MOV 動画は最大 1 GB かつ 5 分です。Threads コンテナは処理完了までポーリングされ、返された投稿 ID とパーマリンクで公開されます。

# #4746 — Integrations app MVP: API キー、Webhook、コネクター、ETL フィクスチャー、同期
integrations-access-tab = API キーと Webhook
integrations-etl-tab = ETL とコネクター
integrations-fixture-load = サンプルデータを読み込む
integrations-fixture-ready = 統合のサンプルデータの準備ができました。
integrations-fixture-inserted = サンプル行を { $count } 件追加しました。
integrations-fixture-forbidden = サンプルを読み込むには管理者権限が必要です。
integrations-fixture-failed = サンプルを読み込めませんでした: { $error }
integrations-access-eyebrow = 開発者アクセス
integrations-access-title = API キーと Webhook
integrations-access-desc = 個人用 API キーの作成、Vault のシークレットで署名した Webhook の登録、テスト配信の送信、配信ログの確認ができます。
integrations-apikeys-title = API キー
integrations-apikeys-refresh = API キーを更新
integrations-apikeys-desc = 個人アクセストークンはハッシュ化して保存され、作成時に一度だけ表示されます。
integrations-apikeys-name = キー名
integrations-apikeys-name-placeholder = 例: CI デプロイ
integrations-apikeys-scopes = スコープ
integrations-apikeys-scope-user = ユーザー（セルフサービス）
integrations-apikeys-expiry = 有効日数（任意）
integrations-apikeys-create = API キーを作成
integrations-apikeys-loading = API キーを読み込み中…
integrations-apikeys-count = API キー { $count } 件
integrations-apikeys-empty = API キーはまだありません。
integrations-apikeys-created = API キーを作成しました。今すぐコピーしてください。二度と表示されません。
integrations-apikeys-rotate = ローテーション
integrations-apikeys-revoke = 取り消す
integrations-apikeys-revoked = API キーを取り消しました。
integrations-apikeys-rotated = API キーをローテーションしました。新しいシークレットを今すぐコピーしてください。
integrations-apikeys-name-required = API キーの名前を入力してください。
integrations-apikeys-failed = API キーのリクエストを完了できませんでした。
integrations-apikeys-status-active = 有効
integrations-apikeys-status-revoked = 取り消し済み
integrations-apikeys-status-expired = 期限切れ
integrations-apikeys-scopes-label = スコープ: { $scopes }
integrations-apikeys-last-used = 最終使用: { $when }
integrations-apikeys-expires = 期限: { $when }
integrations-copy-secret = シークレットをコピー
integrations-never = なし
integrations-webhooks-title = Webhook
integrations-webhooks-refresh = Webhook を更新
integrations-webhooks-desc = エンドポイントは署名付きイベントを受信します。署名シークレットは Vault に保存され、一度だけ表示されます。
integrations-webhooks-url = エンドポイント URL
integrations-webhooks-url-placeholder = https://example.com/webhook
integrations-webhooks-events = イベント（カンマ区切り、空欄で全て）
integrations-webhooks-events-placeholder = test, action.invoked, sync.completed
integrations-webhooks-create = Webhook を追加
integrations-webhooks-loading = Webhook を読み込み中…
integrations-webhooks-count = Webhook { $count } 件
integrations-webhooks-empty = Webhook はまだありません。
integrations-webhooks-created = Webhook を登録しました。署名シークレットを今すぐコピーしてください。二度と表示されません。
integrations-webhooks-url-required = HTTPS のエンドポイント URL を入力してください。
integrations-webhooks-test = テストを送信
integrations-webhooks-test-sent = テストイベントをキューに追加しました。配信ログを更新して結果を確認してください。
integrations-webhooks-delete = 削除
integrations-webhooks-deleted = Webhook を削除しました。
integrations-webhooks-failed = Webhook のリクエストを完了できませんでした。
integrations-webhooks-events-label = イベント: { $events }
integrations-webhooks-deliveries-title = Webhook 配信
integrations-webhooks-deliveries-desc = Webhook を選択して最近の配信を確認します。
integrations-webhooks-deliveries-loading = 配信を読み込み中…
integrations-webhooks-deliveries-empty = この Webhook の配信記録はありません。
integrations-webhooks-deliveries-count = 配信 { $count } 件
integrations-webhooks-col-event = イベント
integrations-webhooks-col-status = 状態
integrations-webhooks-col-code = コード
integrations-webhooks-col-attempt = 試行
integrations-webhooks-col-created = 作成日時
integrations-webhooks-col-error = エラー
integrations-etl-eyebrow = データ移動
integrations-etl-desc = テストと同期はローカルで実行され、外部サービスには接続しません。
integrations-connectors-title = コネクター
integrations-connectors-refresh = コネクターを更新
integrations-connectors-desc = ソースと宛先のコネクターはこのボットとブランチに属します。
integrations-connectors-name = コネクター名
integrations-connectors-name-placeholder = 例: 注文 REST ソース
integrations-connectors-type = コネクター種別
integrations-connectors-description = 説明
integrations-connectors-description-placeholder = このコネクターが読み書きする内容
integrations-connectors-schedule = スケジュール
integrations-connectors-schedule-placeholder = manual または @hourly
integrations-connectors-schedule-value = スケジュール: { $value }
integrations-connectors-create = コネクターを作成
integrations-connectors-loading = コネクターを読み込み中…
integrations-connectors-count = コネクター { $count } 件
integrations-connectors-empty = コネクターはまだありません。
integrations-connectors-created = コネクターを作成しました。
integrations-connectors-name-required = コネクター名を入力してください。
integrations-connectors-test = テスト
integrations-connectors-testing = テスト中…
integrations-connectors-tested = コネクターテスト: 準備完了。
integrations-connectors-sync = 同期
integrations-connectors-syncing = 同期中…
integrations-connectors-synced = 同期が完了しました。
integrations-connectors-failed = コネクターのリクエストを完了できませんでした。
integrations-connectors-last-test = 最終テスト: { $value }
integrations-connectors-last-sync = 最終同期: { $value }
integrations-connector-sync = 同期
integrations-connector-syncing = 同期中…
integrations-sync-needs-context = 同期にはワークスペースのコンテキストが必要です
integrations-sync-ready = 接続は次の同期の準備ができています。
integrations-sync-completed = 同期完了: { $detail }
integrations-sync-failed = 同期に失敗しました。保存済みの認証情報を確認して再試行してください。
integrations-etl-jobs-title = ETL ジョブ
integrations-etl-jobs-refresh = ETL ジョブを更新
integrations-etl-jobs-desc = ジョブはローカルでプレビューされます。外部にデータを送信しません。
integrations-etl-jobs-name = ジョブ名
integrations-etl-jobs-name-placeholder = 例: 注文を CSV へ
integrations-etl-jobs-source = ソースコネクター
integrations-etl-jobs-source-placeholder = ソースコネクターを選択
integrations-etl-jobs-destination = 宛先コネクター
integrations-etl-jobs-destination-placeholder = 宛先コネクターを選択
integrations-etl-jobs-schedule = スケジュール
integrations-etl-jobs-schedule-placeholder = manual, cron: 0 6 * * 1-5
integrations-etl-jobs-schedule-value = スケジュール: { $value }
integrations-etl-jobs-transform = 変換（JSON オブジェクト、任意）
integrations-etl-jobs-transform-placeholder = { "mapping": [] }
integrations-etl-jobs-transform-invalid = 変換設定は有効な JSON である必要があります。
integrations-etl-jobs-create = ETL ジョブを作成
integrations-etl-jobs-loading = ETL ジョブを読み込み中…
integrations-etl-jobs-count = ETL ジョブ { $count } 件
integrations-etl-jobs-empty = ETL ジョブはまだありません。
integrations-etl-jobs-created = ETL ジョブを作成しました。
integrations-etl-jobs-run = 今すぐ実行
integrations-etl-jobs-running = 実行中…
integrations-etl-jobs-ran = ETL ジョブが完了しました。
integrations-etl-jobs-delete = 削除
integrations-etl-jobs-deleted = ETL ジョブを削除しました。
integrations-etl-jobs-failed = ETL リクエストを完了できませんでした。
integrations-etl-jobs-name-required = ETL ジョブ名を入力してください。
integrations-etl-jobs-connectors-required = ソースと宛先のコネクターを作成して選択してください。
integrations-etl-jobs-runs = { $count } 回実行
integrations-etl-jobs-last-run = 最終実行: { $value }
integrations-etl-jobs-status = 状態: { $status }
integrations-etl-jobs-source-label = 送信元 { $source }
integrations-etl-jobs-destination-label = 宛先 { $destination }
integrations-etl-need-workspace = コネクターと ETL ジョブを管理するには、ボットのワークスペース内でこのアプリを開いてください。

# #4582 — Telegram bot-token connection, channel/group picker and publishing limits
integrations-publishing-text-limit = テキストは最大 {count} 文字
integrations-telegram-connect-note = @BotFather の Telegram ボットトークンで接続します。トークン（および任意の Webhook シークレット）は Vault に保存されます。接続後、ボットが投稿できるチャンネルまたはグループを検出して選択します。
integrations-telegram-publishing-note = テキストは最大 4096 文字、写真と動画のキャプションは最大 1024 文字、PNG/JPEG 写真は最大 10 MiB、MP4 動画は最大 50 MiB です。権限、チャット、レート制限、ファイルサイズの失敗は、別のチャットにフォールバックせずレシートごとに報告されます。
integrations-telegram-picker-title = Telegram チャンネル
integrations-telegram-picker-desc = 保存されたボットトークンでチャンネルとグループを検出し、公開先のチャットを保存します。
integrations-telegram-picker-connect-first = Telegram ボットトークンを接続して、ボットが投稿できるチャンネルとグループを検出します。
integrations-telegram-picker-chat = チャンネルまたはグループ
integrations-telegram-picker-chat-id = チャット ID または @チャンネル
integrations-telegram-picker-load = チャットを読み込む
integrations-telegram-picker-loading = Telegram チャットを読み込み中…
integrations-telegram-picker-save = チャットを保存
integrations-telegram-picker-saving = Telegram チャットを保存中…
integrations-telegram-picker-saved = Telegram チャットを保存しました。
integrations-telegram-picker-error = Telegram チャットの検出または選択に失敗しました。
integrations-telegram-picker-no-chats = このボットトークンで利用可能なチャンネルまたはグループが返されませんでした。チャット ID または @チャンネルを手動で入力してください。
integrations-telegram-picker-select-chat = 保存するチャンネルまたはグループを選択してください。
integrations-telegram-picker-selected = 選択したチャット: {chat}

# #4588 — Reddit OAuth subreddit publishing and media capability checks
integrations-reddit-connect-note = OAuth または Vault に保存したトークンで Reddit に接続します。すべてのリクエストに説明的な User-Agent を送信し、トークンはボット設定に書き込まれません。
integrations-reddit-publishing-note = テキスト/self、リンク、PNG/JPEG/GIF 画像（最大 20 MB、タイトル 300 文字）を投稿できます。Reddit は公式の動画アップロード API を公開していないため動画は拒否されます。Subreddit ルール、レート制限、未対応メディアはレシートごとにエラーになります。
integrations-reddit-picker-title = Reddit Subreddit
integrations-reddit-picker-desc = 保存した OAuth トークンで購読中の Subreddit を取得し、投稿先の Subreddit を保存します。
integrations-reddit-picker-connect-first = 購読中の Subreddit を取得するには、identity、read、submit、mysubreddits スコープで Reddit に接続してください。
integrations-reddit-picker-subreddit = Subreddit
integrations-reddit-picker-load = Subreddit を読み込む
integrations-reddit-picker-loading = Reddit の Subreddit を読み込み中…
integrations-reddit-picker-save = Subreddit を保存
integrations-reddit-picker-saving = Reddit の Subreddit を保存中…
integrations-reddit-picker-saved = Reddit の Subreddit を保存しました。
integrations-reddit-picker-error = Reddit の Subreddit 取得または選択に失敗しました。
integrations-reddit-picker-no-subreddits = このアカウントの購読 Subreddit は返されませんでした。
integrations-reddit-picker-select = 保存する Subreddit を選択してください。
integrations-reddit-picker-selected = 選択した Subreddit: {subreddit}

# Connector type option labels (#4746)
integrations-connector-type-rest-api = REST API
integrations-connector-type-csv = CSV
integrations-connector-type-postgres = PostgreSQL
integrations-connector-type-graphql = GraphQL
integrations-connector-type-shopify = Shopify
integrations-connector-type-woocommerce = WooCommerce
integrations-connector-type-google-sheets = Google スプレッドシート
integrations-connector-type-sharepoint = SharePoint
integrations-connector-type-salesforce = Salesforce

# #4540 — Vault-owned credentials picker and retained-item messaging
integrations-vault-picker-label = 認証情報の取得元
integrations-vault-credential-label = Vault 認証情報
integrations-vault-picker-new = 新しい Vault 認証情報を作成
integrations-vault-picker-loading = Vault 認証情報を読み込んでいます…
integrations-vault-picker-note = 接続は Vault アイテムを参照し、シークレットを設定にコピーしません。
integrations-vault-picker-unavailable = Vault 認証情報を一覧表示できませんでした。新しい認証情報は作成できます。
integrations-vault-picker-empty = シークレット付きの Vault 認証情報はまだありません。下で新規作成してください。
integrations-vault-picker-selected = 選択された Vault 認証情報: { $name }
integrations-vault-create-note = 新しい Vault 認証情報を作成すると、シークレットは先に Vault に保存され、この接続にリンクされます。
integrations-vault-picker-retained = 接続を取り消しても Vault 認証情報は再利用とローテーションのために保持されます。選択項目: { $name }
integrations-fixture-scope = サンプルデータを読み込むにはサンプルのワークスペースとボットを選択してください。
integrations-request-denied = この操作を実行する権限がありません。
integrations-request-limit = リクエスト上限に達しました。割り当てを確認するか、後でもう一度お試しください。
integrations-access-disabled = 無効

integrations-connected-refresh-failed = 接続サービスから応答がなかったため、一覧を表示できません。これは状態確認の失敗であり、アカウントが切断されたことを示すものではありません。
integrations-connected-refresh-cause = 報告された原因: { $cause }。
