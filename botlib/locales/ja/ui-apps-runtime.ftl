# =============================================================================
# General Bots — ja — App runtime strings
#
# Split from ui.ftl (#2087). English is the source of truth: author keys in
# botlib/locales/en/ and never define the same key in two files.
# =============================================================================

# Dashboards widget editing
dashboards-edit-widget = ウィジェットの編集
dashboards-widget-title = タイトル
dashboards-widget-title-placeholder = ウィジェットのタイトル
dashboards-widget-type = 種類
dashboards-width = 幅
dashboards-height = 高さ
dashboards-data-source = データソース
dashboards-x-axis = X軸フィールド
dashboards-y-axis = Y軸フィールド

# Office app chrome labels (i18n)
slides-sorter = スライドの並べ替え
slides-title = スライド
slides-undo-save-style-failed = スタイルの変更を保存できませんでした
slides-undo-delete-failed = 削除を保存できませんでした
slides-undo-restore-failed = 要素を復元できませんでした
collab-undo-skipped = 共同編集者がこの要素を変更したため、元に戻しませんでした。
collab-undo-other-worksheet = この変更は別のワークシートにあります。そのシートで元に戻してください。
collab-undo-cell-gone = そのセルはシートに存在しません。元に戻しませんでした。
collab-undo-other-slide = この変更は別のスライドにあります。そのスライドを開いて元に戻してください。
collab-undo-element-gone = その要素はスライドに存在しません。元に戻しませんでした。
collab-undo-other-deck = この変更は別のプレゼンテーションにあります。それを開いて元に戻してください。
collab-undo-partial = 自分の変更のみ元に戻しました: 共同編集者が変更した { $count } 件は保持されます。
collab-offline-queued = オフライン — 変更は再接続時に同期されます。
collab-offline-synced = オンラインに復帰 — オフラインの変更 { $count } 件を統合しました。
docs-files = ファイル
docs-panels = パネル
docs-outline = アウトライン
docs-styles = スタイル
docs-footnotes = 脚注
docs-endnotes = 文末脚注
docs-toc = 目次
docs-ai-panel = AIパネル
sheet-files = ファイル
sheet-panels = パネル
sheet-font-family = フォント
sheet-font-size = フォントサイズ
docs-font-family = フォント
docs-font-size = フォントサイズ
slides-font-family = フォント
slides-font-size = フォントサイズ
slides-font-identity-any = フォント
slides-font-identity-heading = 見出し
slides-font-identity-body = 本文
slides-font-identity-mono = 等幅
docs-no-documents-yet = まだドキュメントがありません。+ 新規 をクリックしてください。
# #3866 — Docs startup: the file area announces progress and offers a way back.
docs-loading = ドキュメントを読み込んでいます…
docs-auth-required = ドキュメントを開くには、もう一度サインインしてください。
docs-sign-in = サインイン
docs-load-failed = ドキュメントを読み込めませんでした。
docs-retry = 再試行
docs-open-failed = ドキュメントを開けませんでした。
docs-references = 参照
docs-reference-numbered = 参照 { $number }
docs-no-references-yet = 参照はまだありません。下に追加してから引用を挿入してください。
docs-presenting = プレゼンテーション

# semantic i18n key (#2542)
templates-channel-notification = 通知

# semantic i18n key (#2542)
templates-create = テンプレートを作成

# semantic i18n key (#2542)
templates-name-label = テンプレート名

# semantic i18n key (#2542)
templates-channel-label = チャネル

# semantic i18n key (#2542)
templates-subject-label = 件名（メール用）

# semantic i18n key (#2542)
templates-ai-prompt-label = AIプロンプト（任意）

# semantic i18n key (#2542)
templates-available-variables = 利用可能な変数

# semantic i18n key (#2542)
templates-preview-title = テンプレートプレビュー

# semantic i18n key (#2542)
project-loading-projects = プロジェクトを読み込み中...

# semantic i18n key (#2542)
project-list-empty = プロジェクトが見つかりません

# semantic i18n key (#2542)
project-list-load-failed = プロジェクトを読み込めませんでした

# semantic i18n key (#2542)
project-list-error = プロジェクトの読み込みエラー

# semantic i18n key (#2542)
project-list-retry = 再試行

# semantic i18n key (#2542)
project-list-session-expired = セッションの有効期限が切れました。サインインしてプロジェクトを表示してください。

# semantic i18n key (#2542)
project-list-sign-in = サインイン

# semantic i18n key (#2542)
project-select-project-title = プロジェクトを選択

# semantic i18n key (#2542)
project-no-project-selected-status = プロジェクトが選択されていません

# semantic i18n key (#2542)
project-no-project-selected-title = プロジェクトが選択されていません

# semantic i18n key (#2542)
project-status-planning = 計画中

# semantic i18n key (#2542)
project-status-not-started = 未開始

# semantic i18n key (#2542)
project-progress-label = 進捗:

# semantic i18n key (#2542)
project-action-comments = 💬 コメント

# semantic i18n key (#2542)
project-action-open = 📂 開く

# semantic i18n key (#2542)
project-action-export = ⬇ エクスポート

# semantic i18n key (#3698)
project-import-mpp-unsupported = ネイティブの Microsoft Project (.mpp) ファイルはここでは読み取れません。Microsoft Project で [ファイル] > [名前を付けて保存] > XML を選択し、もう一度 [開く] を選択してください。プロジェクトは作成されていません。
project-import-choose-xml = XML を選択
project-import-mpp-action = Microsoft Project (.mpp)
project-import-mpp-help = Microsoft Project 2010 以降は直接開けます。以前のバージョンは [ファイル] > [名前を付けて保存] > XML を使用してください。
project-export-mpp-unavailable = このビルドでは Microsoft Project (.mpp) のネイティブ保存は利用できません。代わりにプロジェクトを XML (.xml) としてエクスポートしてください。何も上書きされていません。
project-export-xml-action = プロジェクトを XML としてエクスポート
project-export-unsupported-fields = {count} 個のフィールドは完全な忠実度で保存できません: {fields}。コピーを保存するか、プロジェクトを XML としてエクスポートしてください。
# #4088 — リソース過負荷シミュレーション
project-load-title = リソース負荷
project-load-hint = 一時的なプレビュー — 保存されません
project-load-total-over = 総過負荷
project-load-over-days = 容量超過日数
project-load-missing = 見積もり不足
project-load-hours = { $hours } 時間
project-load-resource = リソース
project-load-day = 日
project-load-assigned = 割り当て
project-load-available = 利用可能
project-load-over = 超過
project-load-tasks = タスク
project-load-empty = シミュレーションする日付付き工数がありません。割り当てに時間を追加すると負荷が表示されます。
project-load-table-caption = 担当者別・日別の負荷
project-load-reason-holiday = 休日
project-load-reason-time-off = 休暇
project-load-reason-weekend = 非稼働日
project-load-candidate = 対象の割り当て
project-load-target = 移動先
project-load-preview-action = 移動をプレビュー
project-load-discard = プレビューを破棄
project-load-select-empty = 移動できる過負荷の割り当てがありません
project-load-status-feasible = 実行可能
project-load-status-overload = まだ過負荷です
project-load-status-blocked = 依存関係によりブロック
project-load-status-delay = マイルストーンを遅延
project-load-status-unknown = 不明 — 見積もり不足
project-load-status-cycle = 依存関係の循環によりブロック
project-load-status-invalid = プレビューできません
project-load-preview-title = 一時的な移動
project-load-milestone = マイルストーン
project-load-load-line = 影響日の過負荷
project-load-violation = { $task } は { $requested } に開始できません: { $predecessor } は { $required } に終了します。
project-load-snapped = 対象日は稼働日ではありません。最も近い稼働日を使用しました。
project-load-critical-changed = クリティカルパスが変わりました。
project-load-impacted = 影響を受けるタスク
project-load-task = タスク
project-load-before = 変更前
project-load-after = 変更後
project-load-stale = プロジェクトが変更されたため、このプレビューは破棄されました。

# #4292 — whole-schedule resource leveling
project-load-level-action = リソースを平準化
project-load-level-allow-reassign = 再割り当てを許可
project-load-level-allow-overtime = 残業を許可
project-load-level-allow-splitting = 分割を許可
project-load-level-preserve-deadlines = 期限を維持
project-load-level-title = 平準化の提案
project-load-level-before-total = 前の超過
project-load-level-after-total = 後の超過
project-load-level-moves = 提案された移動
project-load-level-none = 平準化する過負荷はありません。
project-load-level-pinned = 固定済み
project-load-level-pin = 固定
project-load-level-reject = 却下
project-load-level-task = タスク
project-load-level-owner = 担当者
project-load-level-original = 元
project-load-level-proposed = 提案
project-load-finish = 完了
project-load-level-daily-hours = 1日の時間
project-load-level-float = 余裕
project-load-level-reason = 理由
project-load-level-unresolved = 未解決のボトルネック
project-load-level-scarce-role = 不足している役割: { $role }
project-load-level-feasible = 過負荷を解消
project-load-level-infeasible = 実行不可能と証明
project-load-level-limit = 時間制限で探索を停止
project-load-level-shift-reason = { $float }日の余裕内で { $date } に移動し、{ $day } の { $hours } の過負荷を解消しました。
project-load-level-reassign-reason = 日付を変えずに、有資格の { $resource } に再割り当てして { $day } の { $hours } の過負荷を解消しました。
project-load-level-unresolved-reason = { $resource } は { $start }..{ $end } に { $hours } の容量超過が残っています。
project-load-level-alt-unlock = ロックされたタスクを解除するか、残業・有資格容量の追加・期限延長を検討してください。
project-load-level-alt-role = 不足している役割: { $role }。
project-load-level-explanation = 超過 { $before } → { $after }、{ $count } 件の移動。
project-load-level-explanation-unresolved = 超過 { $before } → { $after }、{ $count } 件の未解決ボトルネック。
project-import-mpp-version-unsupported = このファイルは {version} です。直接読み取れるのは Microsoft Project 2010 以降のみです。Microsoft Project で [ファイル] > [名前を付けて保存] > XML を選択してください。プロジェクトは作成されていません。
project-import-mpp-password = この Microsoft Project (.mpp) ファイルはパスワードで保護されているため、内容を読み取れません。Microsoft Project でパスワードを解除して再試行するか、XML として保存してください。プロジェクトは作成されていません。

# semantic i18n key (#2542)
project-zoom-quarter = 四半期

# semantic i18n key (#2542)
project-fit-to-screen = 画面に合わせる

# semantic i18n key (#2542)
project-col-task-name = タスク名

# semantic i18n key (#2542)
project-col-duration = 期間

# semantic i18n key (#2542)
project-col-progress = 進捗

# semantic i18n key (#2542)
project-col-assignee = 担当者

# semantic i18n key (#2542)
project-select-to-view-tasks = タスクを表示するプロジェクトを選択してください

# semantic i18n key (#2542)
project-no-tasks-to-display = 表示するタスクはありません

# semantic i18n key (#2542)
project-select-to-view-timeline = タイムラインを表示するプロジェクトを選択してください

# semantic i18n key (#2542)
project-select-from-sidebar = サイドバーからプロジェクトを選択するか、新しいプロジェクトを作成してください

# semantic i18n key (#2542)
project-select-task-details = 詳細を表示するタスクを選択してください

# semantic i18n key (#2542)
campaign-wizard-step-channel = チャネル

# semantic i18n key (#2542)
campaign-wizard-audience = オーディエンス

# semantic i18n key (#2542)
campaign-wizard-schedule = スケジュール

# semantic i18n key (#2542)
campaign-wizard-review = 確認

# semantic i18n key (#2542)
campaign-wizard-choose-channels = チャネルを選択

# semantic i18n key (#2542)
campaign-wizard-channels-hint = マルチチャネル配信はチャネルごとに並行して送信されます。

# semantic i18n key (#2542)
campaign-wizard-channel-push = プッシュ

# semantic i18n key (#2542)
campaign-wizard-campaign-name = キャンペーン名

# semantic i18n key (#2542)
campaign-wizard-saved-list = 保存済みリスト

# semantic i18n key (#2542)
campaign-wizard-dynamic-segment = 動的セグメント

# semantic i18n key (#2542)
campaign-wizard-tag-filter = タグフィルター

# semantic i18n key (#2542)
campaign-wizard-list-segment = リスト / セグメント

# semantic i18n key (#2542)
campaign-wizard-all-contacts = すべての連絡先

# semantic i18n key (#2542)
campaign-wizard-vip-customers = VIP 顧客

# semantic i18n key (#2542)
campaign-wizard-recent-leads = 最近のリード

# semantic i18n key (#2542)
campaign-wizard-estimated-reach = 推定リーチ

# semantic i18n key (#2542)
campaign-wizard-estimated-contacts = — 件の連絡先

# semantic i18n key (#2542)
campaign-wizard-generate-copy-ai =  AI でコピーを生成

# semantic i18n key (#2542)
campaign-wizard-ai-image-instagram =  AI 画像（Instagram）

# semantic i18n key (#2542)
campaign-wizard-ai-video-script =  AI 動画スクリプト

# semantic i18n key (#2542)
campaign-wizard-manual-template =  手動 / テンプレート

# semantic i18n key (#2542)
campaign-wizard-ai-prompt = AI プロンプト

# semantic i18n key (#2542)
campaign-wizard-template = テンプレート

# semantic i18n key (#2542)
campaign-wizard-template-promo = プロモーション

# semantic i18n key (#2542)
campaign-wizard-template-newsletter = ニュースレター

# semantic i18n key (#2542)
campaign-wizard-template-event-invite = イベント招待

# semantic i18n key (#2542)
campaign-wizard-mode = モード

# semantic i18n key (#2542)
campaign-wizard-send-now = 今すぐ送信

# semantic i18n key (#2542)
campaign-wizard-at-specific-time = 指定した時間に

# semantic i18n key (#2542)
campaign-wizard-drip-sequence = ドリップシーケンス

# semantic i18n key (#2542)
campaign-wizard-when = いつ

# semantic i18n key (#2542)
campaign-wizard-timezone-sao-paulo = アメリカ/サンパウロ

# semantic i18n key (#2542)
campaign-wizard-timezone-new-york = アメリカ/ニューヨーク

# semantic i18n key (#2542)
campaign-wizard-timezone-lisbon = ヨーロッパ/リスボン

# semantic i18n key (#2542)
campaign-wizard-channels = チャネル

# semantic i18n key (#2542)
campaign-wizard-launch-campaign = キャンペーンを開始

# semantic i18n key (#3376)
campaign-new = 新しいキャンペーン

# semantic i18n key (#3376)
campaigns-all = モニター

# semantic i18n key (#3376)
campaigns-lists = リスト

# semantic i18n key (#3376)
campaigns-templates = テンプレート

# semantic i18n key (#3376)
campaigns-title = キャンペーンスタジオ

# semantic i18n key (#3376)
templates-title = メッセージテンプレート

# semantic i18n key (#2542)
campaigns-loading = キャンペーンを読み込み中…

# semantic i18n key (#2542)
campaigns-unavailable = キャンペーンを利用できません

# semantic i18n key (#2542)
campaigns-email-filter = 📧 メール

# semantic i18n key (#2542)
campaigns-instagram-filter = 📸 Instagram

# semantic i18n key (#2542)
campaigns-facebook-filter = 📘 Facebook

# semantic i18n key (#2542)
campaigns-table-campaign = キャンペーン

# semantic i18n key (#2542)
campaigns-table-delivered = 配信済み

# semantic i18n key (#2542)
campaigns-table-opened = 開封済み

# semantic i18n key (#2542)
campaigns-table-clicked = クリック済み

# semantic i18n key (#2542)
campaigns-table-replied = 返信済み

# semantic i18n key (#2542)
campaigns-new-list = 新しいリスト

# semantic i18n key (#2542)
campaigns-loading-lists = リストを読み込み中...

# semantic i18n key (#2542)
campaigns-new-template = 新しいテンプレート

# semantic i18n key (#2542)
campaigns-loading-templates = テンプレートを読み込み中...

# semantic i18n key (#2542)
campaigns-publish-campaign-title = 🚀 キャンペーンを公開

# semantic i18n key (#2542)
campaigns-recipient-list = 受信者リスト

# semantic i18n key (#2542)
campaigns-instagram-feed-post =  📸 Instagram（フィード投稿）

# semantic i18n key (#2542)
campaigns-publishing = 公開中…

# semantic i18n key (#2542)
campaigns-publish-btn = 🚀 公開
# #3078 — publish totals must name every counter, not only sent/failed.
campaigns-edit-title = キャンペーンを編集
campaigns-create-title = キャンペーンを作成
campaigns-published-totals = 公開しました: { $channels } で送信 { $sent }、失敗 { $failed }、スキップ { $skipped }。
campaigns-published-errors = プロバイダーがありません: { $channels }。これらのチャネルでは何も送信されていません。

# semantic i18n key (#2542)
campaigns-ai-image-generator = 🖼 AI 画像ジェネレーター

# semantic i18n key (#2542)
campaigns-prompt = プロンプト

# semantic i18n key (#2542)
campaigns-style = スタイル

# semantic i18n key (#2542)
campaigns-no-style = スタイルなし

# semantic i18n key (#2542)
campaigns-photorealistic = フォトリアル

# semantic i18n key (#2542)
campaigns-minimalist = ミニマル

# semantic i18n key (#2542)
campaigns-vibrant = 鮮やか

# semantic i18n key (#2542)
campaigns-generating = 生成中…

# semantic i18n key (#2542)
campaigns-generate-image-btn = 🖼 生成

# semantic i18n key (#2542)
campaigns-ai-content-writer = ✨ AI コンテンツライター

# semantic i18n key (#2542)
campaigns-goal = 目標

# semantic i18n key (#2542)
campaigns-persuasive = 説得力のある

# semantic i18n key (#2542)
campaigns-length = 長さ

# semantic i18n key (#2542)
campaigns-short = 短い

# semantic i18n key (#2542)
campaigns-long = 長い

# semantic i18n key (#2542)
campaigns-generating-with-ai = AI で生成中…

# semantic i18n key (#2542)
campaigns-generate-btn = ✨ 生成

# semantic i18n key (#2542)
campaigns-list-name = リスト名

# semantic i18n key (#2542)
campaigns-static = 静的

# semantic i18n key (#2542)
campaigns-dynamic-query-based = 動的（クエリベース）

# semantic i18n key (#2542)
campaigns-segment-query-optional = セグメントクエリ（任意）

# semantic i18n key (#2542)
campaigns-create-list = リストを作成

# semantic i18n key (#2542)
hr-management-title = 人事管理

hr-dashboard-cycle = 評価サイクル
hr-dashboard-source-updated = 元データの更新日時
hr-dashboard-on-leave = 休暇中
hr-sync-incomplete = 人事ダッシュボードの応答が不完全です。
hr-cycle-unconfigured = 有効な評価サイクルがありません（未設定）
hr-refreshed-label = 確認済み
hr-sync-denied-data = アクセスが拒否されました — 最後に承認されたデータを表示しています。
hr-sync-denied = アクセスが拒否されました — HR データには承認されたロールが必要です。
hr-sync-stale = 古いデータ — 更新に失敗しました。最後に読み込まれたデータを表示しています。
hr-sync-error = 利用不可 — HR データを読み込めませんでした。
hr-sync-partial = 一部のみ — 一部の HR データを読み込めませんでした。合計が不完全な可能性があります。

# semantic i18n key (#2542)
hr-tab-recruitment = 採用

# semantic i18n key (#2542)
hr-tab-attendance = 勤怠

# semantic i18n key (#2542)
hr-tab-payroll = 給与

# semantic i18n key (#2542)
hr-tab-benefits = 福利厚生

# semantic i18n key (#2542)
hr-stat-headcount = 人員数

# semantic i18n key (#2542)
hr-stat-on-leave-today = 本日休暇中

# semantic i18n key (#2542)
hr-stat-open-requisitions = 募集中の求人

# semantic i18n key (#2542)
hr-stat-pending-reviews = 保留中のレビュー

# semantic i18n key (#2542)
hr-stat-turnover-90d = 離職率（90日）

# semantic i18n key (#2542)
hr-employee-directory = 従業員ディレクトリ

# semantic i18n key (#2542)
hr-add-employee = 従業員を追加

# semantic i18n key (#2542)
hr-filter-all-departments = すべての部署

# semantic i18n key (#2542)
hr-dept-engineering = エンジニアリング

# semantic i18n key (#2542)
hr-status-on-leave = 休暇中

# semantic i18n key (#2542)
hr-status-terminated = 退職済み

# semantic i18n key (#2542)
hr-filter-all-locations = すべての勤務地

# semantic i18n key (#2542)
hr-location-remote = リモート

# semantic i18n key (#2542)
hr-field-hire-date = 入社日

# semantic i18n key (#2542)
hr-field-employment-type = 雇用形態

# semantic i18n key (#2542)
hr-employment-full-time = フルタイム

# semantic i18n key (#2542)
hr-employment-part-time = パートタイム

# semantic i18n key (#2542)
hr-employment-contractor = 契約社員

# semantic i18n key (#2542)
hr-employment-intern = インターン

# semantic i18n key (#2542)
hr-job-postings = 社内募集

# semantic i18n key (#2542)
hr-post-job = 社内募集を追加

# semantic i18n key (#2542)
hr-pipeline-overview = パイプライン概要

# #4441 — internal vacancies and truthful pipeline states
hr-internal-vacancies = 社内募集
hr-add-internal-vacancy = 社内募集を追加
hr-internal-vacancies-empty = 保存された社内募集はまだありません。
hr-vacancies-unavailable = 社内募集を読み込めませんでした。
hr-vacancy-internal = 社内
hr-vacancy-candidates = 候補者 { $count } 名
hr-vacancy-view-details = 求人を表示: { $title }
hr-vacancy-opened = 開始日: { $date }
hr-vacancy-opened-label = 開始日
hr-vacancy-status-open = 募集中
hr-vacancy-status-closed = 終了
hr-vacancy-details = 社内募集の詳細
hr-vacancy-visibility = 公開範囲
hr-vacancy-public-posting = 公開掲載
hr-vacancy-public-unavailable = 利用できません。この画面は社内募集のみを保存し、公開求人ページはありません。
hr-vacancy-applications = 応募パイプライン
hr-vacancy-applications-unavailable = 利用できません。社内募集では応募段階が保存されません。インポートされた連絡先やレビュー判断は応募として数えません。
hr-internal-vacancy-note = 社内の人事管理用にのみ保存されます。公開求人ページや外部通知は作成されません。
hr-vacancy-title-label = 募集職種名
hr-vacancy-select-department = 部署を選択
hr-vacancy-title-required = 募集職種名を入力してください。
hr-vacancy-department-required = 部署を選択してください。
hr-save-internal-vacancy = 社内募集を保存
hr-vacancy-saved = 社内募集を保存しました。
hr-vacancy-save-failed = 社内募集を保存できませんでした。
hr-vacancy-not-found = 募集の詳細は利用できません。一覧を再読み込みしてください。
hr-pipeline-applied = 応募
hr-pipeline-screening = 書類選考
hr-pipeline-interview = 面接
hr-pipeline-hired = 採用
hr-pipeline-unavailable-note = 社内募集では応募段階が保存されません。インポートされた連絡先やレビュー判断は応募として数えません。
hr-pipeline-partial-note = 保存データのない段階は利用不可として表示されます。
hr-pipeline-load-failed-note = 採用データを読み込めなかったため、パイプラインの件数は利用できません。
hr-dept-hr = 人事

# semantic i18n key (#2542)
hr-todays-attendance = 本日の出勤状況

# semantic i18n key (#2542)
hr-col-employee = 従業員

# semantic i18n key (#2542)
hr-col-clock-in = 出勤

# semantic i18n key (#2542)
hr-col-clock-out = 退勤

# semantic i18n key (#2542)
hr-col-hours = 時間

# semantic i18n key (#2542)
hr-department-summary = 部署別サマリー

# semantic i18n key (#2542)
hr-review-cycles = 評価サイクル

# semantic i18n key (#2542)
hr-start-new-cycle = 新しいサイクルを開始

# semantic i18n key (#2542)
hr-goal-completion = 目標達成

# semantic i18n key (#2542)
hr-payroll-runs = 給与計算実行

# semantic i18n key (#2542)
hr-run-payroll = 給与計算を実行

# semantic i18n key (#2542)
hr-col-period = 期間

# semantic i18n key (#2542)
hr-col-gross = 総支給額

# semantic i18n key (#2542)
hr-col-taxes = 税金

# semantic i18n key (#2542)
hr-benefits-enrollment = 福利厚生登録

# semantic i18n key (#2542)
hr-col-plan = プラン

# semantic i18n key (#2542)
hr-col-enrolled = 登録済み

# semantic i18n key (#2542)
hr-col-monthly-cost = 月額費用

# semantic i18n key (#2542)
hr-training-certifications = 研修と認定資格

# semantic i18n key (#2542)
hr-add-course = + コースを追加

# semantic i18n key (#2542)
hr-col-course = コース

# semantic i18n key (#2542)
hr-col-duration = 期間

# semantic i18n key (#2542)
hr-col-assigned = 割り当て済み

# semantic i18n key (#2542)
hr-analytics-title = 人事分析

# semantic i18n key (#2542)
hr-report-headcount-by-department = 部署別人員数

# semantic i18n key (#2542)
hr-report-attrition-12m = 離職率（12か月）

# semantic i18n key (#2542)
hr-report-time-to-hire = 採用までの期間

# semantic i18n key (#2542)
hr-report-compensation-distribution = 報酬分布

# semantic i18n key (#2542)
templates-search-placeholder = テンプレートを検索...
templates-name-placeholder = 例: ウェルカムメール
templates-subject-placeholder = 例: {{company}}へようこそ！
templates-body-placeholder = ここにメッセージを入力してください。{{contact.name}}、{{company}} などを使用できます。
templates-ai-prompt-placeholder = AIがコンテンツを生成する方法を説明してください...

# semantic i18n key (#2542)
project-search-placeholder = プロジェクトを検索...

# semantic i18n key (#2542)
docs-font-size-placeholder = 12 pt

# semantic i18n key (#2542)
hr-search-employees-placeholder = 従業員を検索...
hr-manager-placeholder = マネージャーの名前またはメール

# semantic i18n key (#2542)
dashboards-loading = ダッシュボードを読み込み中

# semantic i18n key (#2542)
dashboards-query-results = クエリ結果
# semantic i18n key (#2542)
campaign-wizard-campaign-name-placeholder = 2026年春セール
campaign-wizard-ai-prompt-placeholder = キャンペーンの目標、トーン、主要オファーを説明してください…
campaigns-img-prompt-placeholder = 例: モダンなカフェの内装、暖かい光、木製テーブル上の商品、Instagram向け4:5縦構図
campaigns-ai-goal-placeholder = 例: 今週末、リピーター向けに20%割引を告知する
campaigns-ai-audience-placeholder = 例: テクノロジーに関心のある25〜40歳の既存顧客
campaigns-list-name-placeholder = 例: ニュースレター購読者
campaigns-segment-query-placeholder = 例: status = 'active' AND country = 'BR'
# semantic i18n key (#2542)
dashboards-width-placeholder = 4
dashboards-height-placeholder = 2
dashboards-x-axis-placeholder = 日付
dashboards-y-axis-placeholder = 値
# semantic i18n key (#2542)
campaigns-list-name-required = リスト名は必須です
campaigns-failed-save-list = リストの保存に失敗しました
campaigns-delete-list-confirm = このリストを削除しますか？
campaigns-failed-delete-list = リストの削除に失敗しました
campaigns-no-lists-yet = リストはまだありません — 最初のリストを作成してください。
campaigns-members = メンバー
campaigns-failed-load-lists = リストの読み込みに失敗しました
campaigns-template-name-required = テンプレート名は必須です
campaigns-failed-save-template = テンプレートの保存に失敗しました
campaigns-delete-template-confirm = このテンプレートを削除しますか？
campaigns-failed-delete-template = テンプレートの削除に失敗しました
campaigns-no-templates-yet = テンプレートはまだありません — 最初のテンプレートを作成してください。
campaigns-failed-load-templates = テンプレートの読み込みに失敗しました
# semantic i18n key (#2542)
dashboards-widget-kpi-card = KPIカード
dashboards-widget-map = マップ
dashboards-widget-embed = 埋め込み
dashboards-widget-filter = フィルター
dashboards-widget-date-range = 日付範囲
# semantic i18n key (#2542)
sheet-formula-placeholder = 値または数式を入力

# semantic i18n key (#2542)
slides-files = ファイル

canvas-clear = キャンバスをクリア

project-dependency-lag-days = 遅延日数
project-critical-task = クリティカル
project-dependency-lag = 遅延 { $days }

project-more-actions = その他の操作
project-action-details = 詳細
project-view-label = 表示
project-view-gantt = ガント
project-view-timeline = タイムライン
project-view-list = リスト
project-view-board = ボード
project-view-resources = リソース
project-mobile-actions = プロジェクトの操作

player-seek-back-10 = 10秒戻る
player-play-pause = 再生/一時停止
player-seek-forward-10 = 10秒進む
player-loop = ループ
viewer-zoom-in = 拡大
viewer-zoom-out = 縮小
code-line-numbers = 行番号
code-word-wrap = 折り返し

# Artifact download (#2542)
artifact-drawing-not-started = 描画はまだ始まっていません。

# Shared app kit toasts (#2521)
app-kit-api-error = API エラー
app-kit-download-complete = ダウンロード完了
app-kit-download-failed = ダウンロード失敗

# ============================================================================
# Tasks quick-intent result card strings (#2838)
# ============================================================================
tasks-intent-processing = リクエストを処理しています...
tasks-intent-done = 完了!
tasks-intent-open-app = アプリを開く →
tasks-intent-task-id = タスク ID:
tasks-intent-error = 問題が発生しました
tasks-intent-failed = 応答の処理に失敗しました

docs-export-degraded = 表/グラフなしでエクスポート: 元データが利用できません ({count} 件をスキップ)

# 3073 campaign approval gate
campaigns-col-approval = 承認
campaigns-col-recipients = 受信者
campaigns-approval-request = レビュー依頼
campaigns-approval-approve = 承認
campaigns-approval-reject = 拒否
campaigns-approval-none = 未依頼
campaigns-approval-pending = レビュー待ち
campaigns-approval-approved = 承認済み
campaigns-approval-rejected = 拒否済み

# Campaign review actions (#3100)
campaigns-failed-request-review = レビューをリクエストできませんでした: { $message }
campaigns-failed-record-approval = 承認を記録できませんでした: { $message }

slides-ai-stale-slide = プレゼンテーションまたはスライドが変わりました。選択内容を確認して、もう一度お試しください。
slides-deck-prompt-label = デッキを説明
slides-deck-prompt-placeholder = 例 港湾物流、6枚のスライド
slides-deck-page-count-placeholder = 枚数
slides-deck-audience-placeholder = 例 取締役会
slides-deck-generate = 生成
slides-deck-prompt-needed = まずデッキを説明してください。
slides-deck-generating = デッキとポスターを生成しています…
slides-deck-generated = {count} 枚のスライドを生成しました。
slides-deck-generated-poster = ポスターも作成されました。
slides-deck-error = デッキを生成できませんでした。
slides-deck-refine-label = 1枚のスライドを修正
slides-deck-refine-placeholder = 例 3枚目のスライドをグラフに
slides-deck-refine-apply = 適用
slides-deck-refine-needed = まず修正コマンドを入力してください。
slides-deck-refining = 修正を適用しています…
slides-deck-refined = 修正を適用しました: {action}
slides-deck-refine-error = 修正は拒否されました。

# Slides AI notes proposal (#3845)
slides-ai-notes-review = スライド {n} のノートを確認
slides-ai-notes-preview = 提案された発表者ノート
slides-ai-notes-current = 現在のノート
slides-ai-notes-empty = 現在のノートはありません
slides-ai-notes-apply = 適用
slides-ai-notes-discard = 破棄
slides-ai-notes-undo = 元に戻す
slides-ai-notes-applying = 提案されたノートを適用しています…
slides-ai-notes-applied = スライド {n} にノートを適用しました。
slides-ai-notes-restoring = 以前のノートを復元しています…
slides-ai-notes-undone = 以前のノートを復元しました。
slides-ai-notes-failed = ノートを保存できませんでした。もう一度お試しください。

# XRM quote/order approval (#3077)
xrm-approve = 承認
xrm-approved = 承認済み
xrm-approve-failed = 承認に失敗しました
xrm-recheck = 再確認
xrm-recheck-title = 請求書なしで承認済み。請求書を再確認してください。
xrm-quote-product = 製品
xrm-quote-no-product = カタログ製品なし
sheet-delete-workbook = ブックを削除
sheet-delete-confirm = 共有している全員からこのブックを削除しますか？
sheet-delete-done = ブックを削除しました
sheet-ai-close = アシスタントを閉じる
sheet-ai-panel = シートのアシスタント

# Sheet co-editing version cursor (#3208)
sheet-conflict-title = 編集中にこのセルが変更されました
sheet-conflict-body = { $cell }：{ $actor } が「{ $value }」を保存しました。あなたの編集は適用されませんでした。
sheet-conflict-empty = (空)
sheet-conflict-someone = 別の作成者
sheet-conflict-keep = 自分の値を保持
sheet-conflict-take = 相手の値を使う
sheet-conflict-merge = 両方を結合
sheet-conflict-took-theirs = 相手の値を保持しました。
sheet-conflict-resolved = 解決しました — あなたの編集を保存しました。
sheet-conflict-unavailable = セルが変更されました。再度編集する前に再読み込みしてください。
sheet-conflict-peer-updated = 別の作成者がこのセルを先に保存しました — 相手の値を表示しています
sheet-collab-reconciled = 見逃した変更を { $count } 件同期しました

# Sheet recalculation report (#3309)
sheet-recalc-warning-title = 再計算は途中で停止しました
sheet-recalc-warning-body = 以前の値を保持したセル: { $count } 個 — { $cells }。
sheet-recalc-warning-more = ほか { $count } 件
sheet-recalc-warning-cap = 再計算の上限に達しました。再計算するには BOTSHEET_MAX_RECALC_CELLS を増やしてください。
sheet-recalc-warning-cycle = そのうち { $count } 個は循環参照のため計算できません。
sheet-recalc-warning-dismiss = 閉じる
slides-deck-no-deck = スライドを調整する前にプレゼンテーションを開くか作成してください。
slides-deck-prompt-refused = 調整は拒否されました。別の指示を試してください。
slides-deck-read-retry = プレゼンテーションを読み取れませんでした。現在のデッキは変更されていません。もう一度お試しください。
slides-deck-open-from-drive-retry = Drive からファイルを開けませんでした。現在のデッキは変更されていません。もう一度お試しください。
slides-deck-rename-retry = プレゼンテーションの名前を変更できませんでした。編集内容は保持されています。もう一度お試しください。
slides-retry-action = 再試行
slides-save-not-persisted = 保存されていません — このプレゼンテーションにはまだサーバー上のコピーがありません。編集内容は保持されています。もう一度お試しください。

# #3362 — audit fixes
project-load-failed = 選択したプロジェクトを読み込めませんでした。
project-tasks-load-failed = このプロジェクトのタスクを読み込めませんでした。
project-loading-tasks = タスクを読み込み中…
project-loading-resources = リソースを読み込み中…
project-not-loaded = プロジェクトの読み込みが完了してから再試行してください。

# #3357 — mobile layouts, contextual draft and denied-action feedback
hr-candidates = 候補者
hr-position = 職種
hr-queue-applications = 応募レコード
hr-queue-review = 確認が必要なインポート
hr-queue-description = ここには明示的な応募のみが表示されます。未分類のインポートは別に確認してください。
hr-queue-restricted = HR 管理者のアクセスが必要です
hr-open-profile = プロフィールを開く
hr-none = 一致するレコードはありません

# #3363 — suite audit: explicit empty/denied/unavailable states and mobile recovery.
campaigns-service-unavailable = 現在キャンペーンを利用できません。何も送信されていません。
# #4098 — monitor counts only measured activity; missing telemetry is explicit.
campaigns-metric-not-measured = 未計測
campaigns-totals-summary = キャンペーン { $count } 件
campaigns-totals-unmeasured = 未計測 { $count } 件 — 合計は一部のみ
campaigns-publish-failed = 公開に失敗しました: { $error }
dashboards-state-denied = ダッシュボードへのアクセス権がありません。
dashboards-state-unavailable = 現在ダッシュボードを利用できません。

# #3363 — suite audit: explicit empty/denied/unavailable states and mobile recovery.
templates-channel-bot = ボット
templates-new = 新しいテンプレート

# #3444 — actionable candidate review queue
hr-candidate-queue-title = キューを選択
hr-review-keyboard-hint = レコードのレビューパネルを開き、求人への進行、保留、却下、無関係としてのマークを行います。理由は必須で、決定にはレビュー担当者と時刻が記録されます。
hr-review-disposition = 判断
hr-review-state-advance = 進行
hr-review-state-hold = 保留
hr-review-state-reject = 却下
hr-review-state-unrelated = 無関係
hr-review-state-none = レビュー待ち
hr-review-state-application = 応募
hr-review-open = 判断をレビュー
hr-review-change = 判断を変更
hr-review-vacancy = 求人
hr-review-reason = 理由
hr-review-reason-placeholder = この判断の理由は？
hr-review-save = レビューを保存
hr-review-none-vacancy = 求人なし
hr-review-unknown-actor = 不明なレビュー担当者
hr-review-restricted = レビュー状態は利用できません（HR アクセスが必要）。
hr-review-reason-required = 保存する前に理由を入力してください。
hr-review-vacancy-required = この候補者を進める求人を選択してください。
hr-review-saved = レビューを保存しました。
hr-review-failed = レビューを保存できませんでした。

# #3376 — Message Templates moved into Campaigns.
templates-edit = テンプレートを編集
templates-save-changes = 変更を保存
templates-use-in-campaign = キャンペーンで使用
templates-loading = テンプレートを読み込み中…
templates-load-failed = メッセージテンプレートを読み込めませんでした。接続を確認して再試行してください。
templates-no-match = このフィルターまたは検索に一致するテンプレートはありません。
templates-clear-search-hint = 検索をクリアするか、別のチャネルを選択してください。
templates-name-required = テンプレート名は必須です
templates-saving = 保存中…
templates-save-failed = テンプレートを保存できませんでした: { $reason }
templates-delete-failed = テンプレートを削除できませんでした: { $reason }
templates-delete-confirm = このテンプレートを削除しますか？
templates-copy-suffix = （コピー）
templates-duplicate-failed = テンプレートを複製できませんでした: { $reason }
templates-invalid-json = 無効な JSON ファイル
templates-import-failed = ファイルをインポートできませんでした: { $reason }
templates-body-label = 本文
templates-variable-hint = パーソナライズには {{variable}} を使用します
templates-unnamed = 無題
templates-moved-to-campaigns = メッセージテンプレートはキャンペーンに移動しました。
templates-open-in-campaigns = キャンペーンで開く
templates-channel-email = メール
templates-channel-whatsapp = WhatsApp
templates-channel-social = ソーシャル
templates-empty-catalog = メッセージテンプレートはまだありません — 最初のテンプレートを作成してください。
templates-unknown-variable = [変数]

# #3614 — テンプレート変更が予定メッセージに届く前の影響プレビュー。
templates-impact-title = 影響を受ける予定メッセージ
templates-impact-summary = このテンプレートを参照している予定メッセージ: { $count } 件。再固定するまで、固定された内容のまま送信されます。
templates-impact-checking = 影響を受ける予定メッセージを確認しています…
templates-impact-failed = 影響を受ける予定メッセージを確認できませんでした: { $reason }
templates-impact-confirm = 保存して { $count } 件のメッセージを再固定
templates-impact-cancel = 編集を続ける
templates-impact-unscheduled = 送信日時が未設定
templates-impact-status = ステータス
templates-impact-channel = チャネル
templates-impact-scheduled-for = 送信予定
templates-impact-preview-note = プレビューのみ — 送信もキュー登録もされません。
templates-impact-old = 現在の送信内容
templates-impact-proposed = 変更案
templates-impact-pinned = 固定内容 { $version }
templates-impact-untracked = 固定内容なし
templates-impact-changed = 変更された変数: { $vars }
templates-impact-missing = 未マッピングの変数: { $vars }
templates-impact-approval = 承認は更新されません。変更案の内容は既存の承認に含まれていません。
templates-impact-back-to-campaign = キャンペーンに戻る
campaigns-template-draft-kept = { $campaign } に戻りました。テンプレートの下書きは保持されています。
campaigns-template-draft-restored = { $template } の未保存の下書きを復元しました。

# #3593 — 表の名前、結果件数、並べ替えの方向
table-result-count = { $count } 件の結果
table-result-count-one = 1 件の結果
table-no-results = 結果はありません
table-sort-ascending = { $column } で昇順に並べ替えました
table-sort-descending = { $column } で降順に並べ替えました

# #3504-#3509 — paragraph preview, filmstrip, paper actions, task move, KR panel, project status
project-status-panel-title = Project status
project-blockers-none = No blocked tasks.
project-next-milestone = Next milestone
project-no-date = No date
project-no-milestone = No upcoming milestone.
project-linked-tasks = Linked tasks
project-no-linked-tasks = No tasks are linked by a dependency yet.
project-blockers = Blockers
project-status-counts = {open} open · {done} complete · {total} total
project-complete-preview-title = Open tasks before completing
project-complete-preview-hint = These tasks are still open. Completing the project does not close them.
project-complete-no-open = No open tasks.
project-complete-apply = Mark complete
project-status-cancelled = Status change cancelled. Nothing was saved.
project-status-saving = Saving the new status…
project-status-saved = Status saved. Reloading the project…
project-status-rejected = The status change was rejected: {error}. The project and its tasks are unchanged.
slides-delete-confirm = このプレゼンテーションを削除しますか？
slides-deleted = プレゼンテーションを削除しました
slides-delete-failed = 削除に失敗しました: {error}

# #3474 — campaign audience, validation and contextual Chat.
campaigns-audience-title = オーディエンス
campaigns-audience-all = 対象となる連絡先すべて
campaigns-audience-all-source = すべての連絡先
campaigns-audience-eligible = 対象
campaigns-audience-suppressed = 同意により除外
campaigns-audience-sample = 宛先プレビュー
campaigns-audience-pick-list = リストを選ぶと除外数を正確に計算します。
campaigns-audience-calculating = オーディエンスを計算中…
campaigns-audience-ready = 対象を再計算しました: {eligible} 件対象、{excluded} 件除外。
campaigns-audience-denied = このオーディエンスをプレビューする権限がありません。スケジュールはブロックされます。
campaigns-audience-unavailable = オーディエンスのプレビューを利用できません。復旧までスケジュールはブロックされます。
campaigns-audience-load-failed = リストを利用できません。オーディエンス数を表示できません。
campaigns-audience-no-matches = このオーディエンスに一致する対象者はありません。
campaigns-audience-ready-frequency = 適格性を再計算しました: 適格 {eligible}、頻度上限で保留 {held}、除外 {excluded}。
campaigns-frequency-title = 連絡頻度
campaigns-frequency-hint = ローリング期間内のキャンペーン間の有効な配信を数えます。プレビューは送信枠を予約しません。
campaigns-frequency-enable = ローリング連絡上限を適用
campaigns-frequency-legend = ローリングポリシー
campaigns-frequency-limit = 1人あたりのメッセージ数
campaigns-frequency-window = ローリング期間（日）
campaigns-frequency-eligible = 適格
campaigns-frequency-held = 頻度で保留
campaigns-frequency-suppressed = 同意により除外
campaigns-frequency-sample = 頻度上限で保留中の連絡先
campaigns-frequency-calculating = 最近の配信を再集計中…
campaigns-frequency-stale = 頻度の適格性が古くなっています。スケジュール前に再計算してください。
campaigns-frequency-unavailable = 頻度を計算できませんでした。戻るまでスケジュールはブロックされます。
campaigns-frequency-ready = 適格 {eligible}、頻度上限で保留 {held}、同意により除外 {suppressed}。
campaigns-frequency-next = 次の連絡先は {time} に適格になります。
campaigns-frequency-none-next = 保留中の連絡先に新しい適格時刻はありません。
campaigns-frequency-none-held = 一致した連絡先はすべて上限内です。
campaigns-frequency-held-item = {name} — 頻度で保留（{limit} 中 {exposure}）、{time} に再び適格。
campaigns-frequency-roster = {matched} 件一致、頻度上限後に適格 {eligible}。
campaigns-frequency-validation-stale = 頻度の適格性が古くなっています。スケジュール前に再計算してください。
campaigns-validation-content = スケジュール前にメッセージ本文を追加してください。
campaigns-validation-denied = オーディエンスのプレビューが拒否されました。スケジュールできません。
campaigns-validation-unavailable = 対象者を確認できません。スケジュールできません。
campaigns-validation-approval = このリビジョンの承認は古くなっています。
campaigns-validation-name = 保存前にキャンペーン名を入力してください。
campaigns-approval-stale = このリビジョンは記録された承認と一致しません。スケジュール前に再レビューを依頼してください。
campaigns-chat-question = 除外理由を説明し、より明確な件名を提案してください。
campaigns-chat-save-first = Chat にリビジョン参照を渡すため、一度保存してください。
campaigns-chat-campaign = キャンペーン
campaigns-chat-audience = オーディエンス: {eligible} 件対象、{excluded} 件同意により除外。
campaigns-saving = 保存中…
campaigns-save-failed = キャンペーンを保存できません: {message}。下書きは残っています。
campaigns-load-failed = このキャンペーンを読み込めません。下書きは変更されていません。
campaigns-run-confirm = このキャンペーンを今すぐ実行しますか？
campaigns-run-started = キャンペーンを実行中です。
campaigns-run-failed = キャンペーンを開始できません: {message}。
campaigns-publish-desc = {name}（{channel}）の配信。テストと本番送信は分離されています。
campaigns-no-lists = リストがありません
campaigns-lists-error = リストを利用できません
campaigns-pick-list = 宛先リストを選択してください。
campaigns-pick-channel = 少なくとも1つのチャネルを選択してください。
campaigns-live-ack = これはテストではなく本番送信です。
campaigns-live-note = テストはエディタのプレビューのみです。公開すると選択したリストへ送信されます。
campaigns-live-ack-required = 公開前に本番送信であることを確認してください。
campaigns-review-requested = レビューを依頼しました。
campaigns-approval-recorded = 承認判断を記録しました。
campaigns-delete-confirm = このキャンペーンを完全に削除しますか？
campaigns-deleted = キャンペーンを削除しました。
campaigns-delete-failed = キャンペーンを削除できません: {message}
campaigns-list-created = リストを作成しました。
campaigns-list-deleted = リストを削除しました。
campaigns-delete-list-hint = デスクトップシェルで確認してください。
campaigns-preview-subject-empty = 件名が未設定
campaigns-preview-message-empty = ここにメッセージが表示されます
campaigns-preview-caption-empty = ここにキャプションが表示されます
campaigns-preview-post-empty = ここに投稿が表示されます
campaigns-preview-sms-empty = ここに SMS が表示されます
campaigns-preview-brand = @your.brand
campaigns-preview-page = あなたのページ
campaigns-preview-generated-image = 生成画像
campaigns-sms-chars = 文字
campaigns-sms-split = 文字 — 分割されます

# #3509 — project blockers contextual chat
project-blockers-chat = Summarize the blockers for this milestone
project-blockers-context = Project {project} · milestone {milestone}
project-blockers-question = Summarize the blockers for this milestone. Use only this project and its tasks.
project-blockers-placeholder = Ask about the blockers in this project
project-blockers-stale = The project changed. Select the milestone again; the draft was not created.
project-blockers-no-milestone = Select a milestone before summarizing its blockers.
campaigns-image-need-prompt = 先に画像を説明してください。
campaigns-image-applied = 画像を生成しました。{channel} プレビューに自動適用されます。
campaigns-image-regenerate-prompt = この画像の新しいプロンプト（再生成）
campaigns-ai-need-input = 先に目的とオーディエンスを説明してください。
campaigns-ai-draft-ready = AI 下書きの準備ができました。件名と本文を確認して保存してください。
campaigns-instagram-scheduled = Instagram キャンペーンを予約しました（AI コンテンツパイプライン）。
campaigns-instagram-failed = Instagram キャンペーンに失敗: {message}

# #3480 — live variable preview in message templates.
templates-live-preview = ライブプレビュー
templates-sample-values = サンプル値 — 送信されません
templates-insert-at-caret = カーソル位置に挿入
templates-ask = 理由を聞く
templates-ask-question = すべての変数を保持した短い版を提案してください。
templates-unresolved = 未解決のフィールド: {fields}
templates-missing-count = 未解決 {count} 件
templates-dirty = 未保存の変更
templates-revision = リビジョン {revision}
templates-preview-empty = まだプレビューできる内容がありません。
templates-context-revision = リビジョン: {revision}
templates-context-unresolved = 未解決のフィールド: {fields}
templates-context-body = 現在の本文: {body}
templates-access = このテンプレートへのアクセス権がなくなりました。
templates-import-title = インポート

# Missing keys restored from the UI fallbacks (#i18n gate)
campaigns-delete-list-title = Delete list?
collab-undo-worksheet = Worksheet { $index }
collab-undo-cell = that cell
collab-undo-element = element
collab-undo-slide = Slide { $index }
collab-undo-present = present
collab-undo-deleted = deleted
collab-undo-element-change = Element change
sheet-open-failed-kept = 前のブックは開いたままで、変更されていません。要求したファイルを開くには再試行してください。
sheet-pivot-stale-sheet = このピボットは別のワークシートに属しています。ピボットを閉じて開き直してください。
sheet-ai-stale-workbook = この AI リクエストは別のブックのものです。アシスタントを閉じて開き直してください。
sheet-ai-change-range = 範囲を変更
sheet-ai-range-use = 範囲を使用
sheet-ai-range-cancel = 選択をキャンセル
sheet-ai-select-cells = セルを選択してください…
sheet-ai-range-updated = AI の対象を {range} に更新しました
sheet-ai-range-invalid = B2:D8 のような有効な範囲を入力してください。
sheet-ai-waiting = アシスタントの応答を待っています…
sheet-ai-cancel-request = リクエストをキャンセル
sheet-ai-request-cancelled = リクエストをキャンセルしました。
sheet-ai-offline = アシスタントに接続できません。接続を確認して再試行してください。
sheet-ai-request-error = アシスタントが応答できませんでした。リクエストを再試行してください。
sheet-ai-invalid-proposal = アシスタントの提案を読み取れませんでした。
sheet-ai-unsupported = アシスタントはこのダイアログでは適用できない変更を提案しました。
sheet-ai-discarded = 提案を破棄しました。
sheet-ai-undone = 変更を元に戻しました。
sheet-ai-undo-failed = 変更を元に戻せませんでした。もう一度お試しください。
sheet-ai-apply-failed = 変更は保存されませんでした。もう一度お試しください。
sheet-ai-applied = 変更を適用しました。
sheet-ai-applying = 提案された変更を適用しています…
sheet-ai-stale-preview = 提案の待機中にセルが変更されました。適用する前に更新してください。
sheet-ai-empty-cell = （空）
sheet-ai-refresh-proposal = 提案を更新
sheet-ai-discard = 破棄
sheet-ai-proposal = 変更案

# Worksheet rename and cell-note dialogs (#3794)
sheet-tab-rename-title = Rename worksheet
sheet-tab-rename-prompt = Worksheet name
sheet-tab-rename-action = Rename
sheet-tab-rename-empty = Enter a worksheet name.
sheet-tab-rename-duplicate = A worksheet with that name already exists.
sheet-tab-rename-error = The worksheet could not be renamed. Try again.
sheet-tab-rename-offline = You are offline. The worksheet was not renamed.
sheet-note-add = Add note
sheet-note-edit = Edit note
sheet-note-clear = Clear note
sheet-note-clear-error = The note could not be cleared. Try again.
sheet-note-comment = Note
sheet-note-empty = No note on this cell.
sheet-note-error = The note could not be saved. Try again.
sheet-note-offline = You are offline. The note was not saved.
sheet-note-prompt = Note text
sheet-note-save = Save note
sheet-note-dialog-title = Note on { $ref }
sheet-panel-back = シートに戻る
docs-ai-prompt-required = AI に依頼する前に指示を入力してください。
sheet-cell-update-failed = {cell} を更新できませんでした。以前の値は保持されています。
sheet-cell-update-queued = {cell} はまだ保存されていません。変更は次の接続時に送信されます。
sheet-cell-update-stale = {cell} を更新できませんでした。ワークブックが先に変更されたため、以前の値は保持されています。

# #3745 — inclusive task duration and the computed schedule values
project-days-value = { $days }日
project-analysis-title = スケジュール分析
project-analysis-late-start = 最遅開始
project-analysis-late-finish = 最遅終了
project-analysis-total-float = 総浮動時間
project-analysis-free-float = 自由浮動時間
project-analysis-elapsed-span = 総期間
open-chat = チャットを開く
preview-recent-title = 最近のプレビュー
entity-chat-suggestions-loading = 候補を準備中…
entity-chat-suggestions-unavailable = 候補を利用できません。チャットを開くか、質問を入力してください。
entity-chat-suggestions-ready = 候補
mail-inline-completion = 次の単語を提案
entity-chat-contextual-title = {app} について質問
entity-chat-open-conversation = チャットを開く
entity-chat-context-label = この質問で使われたコンテキスト
entity-chat-suggestions = 候補
mail-inline-insert = 候補を挿入
vision-copied = クリップボードにコピーしました
vision-copy-all = すべてコピー
vision-copy-empty = 先にテキストを選択してください
vision-copy-failed = テキストをコピーできませんでした
vision-copy-selection = 選択範囲をコピー
vision-mode-unavailable = このモードはまだ利用できません。「テキストを読み取る」を使用してください。
vision-recognized-text = 認識されたテキスト
vision-revert-text = 元に戻す
vision-text-reverted = テキストを元に戻しました

vision-word-review-heading = 不確かな単語を確認
vision-word-review-threshold = 信頼度 {percent}% 未満の単語を確認
vision-word-review-threshold-explanation = このしきい値未満とエンジンが判定した単語だけを一覧にします。スコアがない場合はゼロとして扱いません。
vision-word-review-remaining = 確認する単語: {count}
vision-word-review-done = この実行に不確かな単語は残っていません。
vision-word-review-current = 現在のテキスト
vision-word-review-original = 元のテキスト
vision-word-review-position = {total} 語中 {position} 語目
vision-word-review-confidence = エンジンのスコア: {percent}%
vision-word-review-location = 元の領域: 左 {left}%、上 {top}%、幅 {width}%、高さ {height}%
vision-word-review-no-region = この単語の元の領域は記録されていません。
vision-word-review-next = 次の不確かな単語
vision-word-review-keep = 元のまま
vision-word-review-correct = 修正
vision-word-review-undo = 元に戻す
vision-word-review-redo = やり直す
vision-word-review-unscored-heading = スコアのない単語
vision-word-review-unscored-hint = これらの単語にはエンジンのスコアがないため、順位付けされません。1 つ選んで元の画像と照合してください。
vision-word-review-no-score = スコアなし
vision-word-review-trail-heading = 修正履歴
vision-word-review-trail-count = 修正済み: {count}
vision-word-review-select = この単語を確認
video-image-to-video-check-status = ステータスを確認
video-image-to-video-job-restored = 以前のクリップがまだ利用できます。「ステータスを確認」で読み取ってください。
video-image-to-video-new-clip = 別のクリップを作成
video-image-to-video-status-error = このクリップをまだ確認できません。もう一度お試しください。
vibe-git-no-files-selected = コミットする前にファイルを 1 つ以上選択してください。
plugins-find-placeholder = 名前またはコマンド
plugins-find-label = プラグインまたはコマンドを検索
plugins-find-empty = この検索に一致するインストール済みのプラグインやコマンドはありません。
o365-empty-folder-title = フォルダーは空です
editor-save-verify-failed = 最新のファイル版を確認できませんでした。変更は書き込まれていません。
editor-save-ahead = 保存しました。より新しい編集は未保存です。
vibe-deploy-start-failed = デプロイを開始できませんでした:
vibe-deploy-error = デプロイエラー:
vibe-db-no-table = テーブルが選択されていません
video-image-to-video-history-no-match = この検索に一致する完成済みクリップはありません。
video-image-to-video-history-search = 完成したクリップを検索
video-image-to-video-history-search-placeholder = テンプレートまたはプロンプトを検索
video-image-to-video-history-unknown = モーションクリップ
video-image-to-video-selection-expired = 以前のテンプレートは利用できません。新しいテンプレートを選択してください。
video-image-to-video-history-empty = まだクリップが生成されていません。
video-image-to-video-history-error = 最近のクリップを読み込めませんでした。もう一度お試しください。
video-image-to-video-history-failed = このクリップは利用できません。
video-image-to-video-history-loading = 最近のクリップを読み込み中…

# #3799 — Sheet task dialogs: rename worksheet and cell note.
sheet-tab-rename-description = 「{ $sheet }」の「{ $name }」の名前を変更します。セル、メモ、書式はそのまま残ります。
sheet-tab-rename-field = シート名
sheet-tab-rename-hint = 31文字以内。このブック内で名前は一意である必要があります。
sheet-tab-rename-too-long = 31文字以内で入力してください。
sheet-tab-rename-duplicate-name = 「{ $name }」という名前のシートは既に存在します。
sheet-note-description = メモは { $ref } に添付され、このブックを開ける全員に表示されます。
sheet-note-field = メモ
sheet-note-hint = 短くまとめてください。削除するにはセルメニューの「メモを削除」を使います。
sheet-note-required = メモを入力するか、「メモを削除」で削除してください。

# #4109 — HR review progress: participant roster, private drafts and agreed follow-ups.

hr-review-progress-title = 評価の進捗
hr-review-progress-hint = 従業員を開いて、日付付きの根拠を確認し、自分の入力を追加し、合意したフォローアップを設定します。
hr-review-roster-title = 評価一覧
hr-review-loading = 評価を読み込み中…
hr-review-load-error = 評価を読み込めませんでした。
hr-review-retry = 再試行
hr-review-count = {total} 件中 {done} 件の評価が完了
hr-review-empty-cycle = 有効な評価サイクルがありません。サイクルを開始して評価一覧を開いてください。
hr-review-empty-roster = このサイクルにはまだ従業員が登録されていません。
hr-review-stage-self = 自己評価
hr-review-stage-manager = マネージャー評価
hr-review-stage-revision = 修正依頼中
hr-review-stage-completed = 完了
hr-review-pending-you = あなたの入力待ち
hr-review-employee-id = 従業員 ID
hr-review-reviewer = 評価者
hr-review-reviewer-change = 評価者を変更
hr-review-private-restricted = 非公開メモは従業員と担当評価者のみ閲覧できます。
hr-review-dated-evidence = 日付付きの根拠
hr-review-evidence-empty = 根拠はまだ記録されていません。
hr-review-employee-input = 従業員の入力
hr-review-employee-input-hint = この下書きは共有するまで非公開です。
hr-review-manager-feedback = マネージャーのフィードバック
hr-review-manager-feedback-hint = フィードバックを共有すると従業員が閲覧できます。
hr-review-private-draft = 非公開の下書き
hr-review-shared = 共有済み
hr-review-not-shared = まだ共有されていません
hr-review-share = 評価者と共有
hr-review-share-feedback = 従業員とフィードバックを共有
hr-review-save-draft = 下書きを保存
hr-review-save-feedback = フィードバックを保存
hr-review-acknowledge = 受領を確認
hr-review-agree = 同意する
hr-review-disagree = 同意しない
hr-review-agreement-separate = 受領の確認は同意を意味しません。
hr-review-acknowledged = {date} に受領を確認
hr-review-followups = 合意したフォローアップ目標
hr-review-followup-title = フォローアップ目標
hr-review-followup-owner = 担当者
hr-review-followup-due = 期限
hr-review-followup-add = フォローアップを追加
hr-review-followup-empty = 合意したフォローアップはまだありません。
hr-review-followup-required = フォローアップには目標、担当者、期限が必要です。
hr-review-followup-open = 未完了
hr-review-followup-done = 完了
hr-review-followup-reopen = 再開
hr-review-followup-owned-by = 担当者: {owner}
hr-review-followup-due-on = 期限: {date}
hr-review-request-revision = 修正を依頼
hr-review-finalize = 評価を確定
hr-review-stale = この評価は別の場所で変更されました。入力内容は保持されています。
hr-review-interrupted = 保存が中断されました。入力内容は残っています。
hr-review-resume = 保存を再開
hr-review-actions-error = 評価の操作を保存できませんでした。

# CI i18n remediation
editor-background-conflict = This file has a pending version conflict
editor-recovery-title = RECOVERY
editor-compare-more = Show more
editor-compare-no-changes = No changes
editor-compare-page = Page
editor-conflict-postponed = Conflict postponed
editor-conflict-recheck = Recheck conflict
editor-draft-available = Draft available
editor-draft-base-revision = Base revision
editor-draft-discard = Discard draft
editor-draft-restore = Restore draft
editor-draft-restored = Draft restored
editor-draft-server-changed = The server file changed
editor-draft-unavailable = Draft unavailable

project-load-conflict = { $resource } on { $date }: capacity { $capacity }, allocated { $allocated }, excess { $excess }. Contributing tasks: { $tasks }.
project-load-incomplete = Resource load is incomplete. Decisions that require complete data are disabled.
project-load-last-good = Last complete view: { $date }
project-import-unsaved = The import was not durably saved. The current plan is unchanged.

# #4278 / #4279 / #4281 — baselines, actuals, earned value and engineering views
project-view-variance = Variance
project-view-earned-value = Earned Value
project-command-bar = Project commands
project-presets-label = Engineering view
project-preset-entry = Entry
project-preset-tracking = Tracking Gantt
project-preset-variance = Variance
project-preset-resource-usage = Resource Usage
project-reset-default = Reset to default
project-task-commands = Task commands
project-cmd-insert = Insert
project-cmd-indent = Indent
project-cmd-outdent = Outdent
project-cmd-link = Link
project-cmd-unlink = Unlink
project-cmd-undo = Undo
project-cmd-redo = Redo
project-tracking-toolbar = Baseline and actuals
project-status-date = Status date
project-baseline-slot = Baseline slot
project-save-baseline = Save approved baseline
project-reschedule-remaining = Move remaining work
project-handover-report = Handover report
project-import-csv = Open
project-col-id = ID
project-col-indicators = Indicators
project-col-mode = Task mode
project-col-wbs = WBS
project-col-start = Start
project-col-finish = Finish
project-col-predecessors = Predecessors
project-col-resources = Resource names
project-select-to-view-variance = Select a project with an approved baseline to view variance
project-select-to-view-earned-value = Select a project to view earned value
project-task-mode-manual = Manual
project-task-mode-auto = Auto scheduled
project-expand-summary = Expand summary
project-collapse-summary = Collapse summary
project-physical-short = phys
project-work-short = work
project-indicator-milestone = Milestone
project-indicator-baseline = Baselined
project-indicator-actual = Actuals recorded
project-indicator-error = Cell error
project-predecessor-parse-error = Use expressions like 7FS+2d or 12SS-4h.
project-predecessor-row-missing = Predecessor row { $id } does not exist.
project-predecessor-duplicate = Predecessor { $id } is listed more than once.
project-predecessor-cycle = That dependency creates a cycle.
project-predecessor-self = A task cannot depend on itself.
project-impact-preview = Preview: finish { $before } → { $after }; { $changed } critical milestone(s) changed.
project-impact-span = Span { $before }d → { $after }d.
project-impact-saved = Saved — { $finish }.
project-duration-invalid = Duration must be a whole number of working days.
project-progress-invalid = Progress must be between 0 and 100.
project-date-invalid = Enter a date as YYYY-MM-DD.
project-date-order = Finish cannot be before start.
project-task-update-failed = Could not save the task change.
project-tasks-label = tasks
project-new-task-name = New task
project-task-inserted = Task inserted.
project-indent-first = The first row cannot be indented.
project-indent-done = Task indented.
project-outdent-done = Task outdented.
project-link-needs-predecessor = Select a task with a previous row to link.
project-undo-failed = Could not undo the change.
project-undo-done = Undo applied as one operation.
project-undo-empty = Nothing to undo.
project-redo-empty = Nothing to redo.
project-baseline-empty = empty
project-baseline-bar-label = Baseline { $slot } r{ $revision }: { $start } → { $end }
project-gantt-bar-aria = { $name }, { $start } to { $finish }, { $percent }% complete
project-status-line-label = Status date { $date }
project-loading-variance = Loading variance…
project-variance-unavailable = Approve a baseline before comparing variance.
project-tracking-variance-title = Tracking variance
project-baseline-summary = Approved baseline { $slot } ({ $name }) revision { $revision } · approved by { $approver } · status date { $status }
project-original-task-count = Original task count (baseline): { $count }
project-current-task-count = Current task count: { $count }
project-total-finish-variance = Finish variance
project-total-work-variance = Work variance
project-total-cost-variance = Cost variance
project-working-days = working days
project-overdue-milestones = Overdue milestones
project-baseline-start = Baseline start
project-baseline-finish = Baseline finish
project-working-day-delta = Working-day delta
project-work-delta = Work delta
project-cost-delta = Cost delta
project-accountable-owner = Accountable owner
project-variance-reason = Approval reason: { $reason }
project-metric-undefined = Undefined
project-evc-chart-label = Cumulative planned and actual cost by reporting period ({ $currency })
project-evc-legend = Planned value / actual cost
project-loading-earned-value = Loading earned value…
project-earned-value-unavailable = Earned value is unavailable for this project.
project-earned-value-title = Earned value report
project-evc-source = Status date { $status } · Approved baseline { $slot } r{ $revision } · Currency { $currency } · Method { $method }
project-evc-missing-baseline = No approved baseline is available; planned value and baseline-based figures are incomplete.
project-evc-bac = Budget at completion
project-evc-pv = Planned value
project-evc-ev = Earned value
project-evc-ac = Actual cost
project-evc-sv = Schedule variance (cost units)
project-evc-cv = Cost variance
project-evc-spi = Schedule performance index
project-evc-cpi = Cost performance index
project-evc-eac = Estimate at completion (constant CPI)
project-evc-etc = Estimate to complete
project-evc-vac = Variance at completion
project-calendar-delay = Calendar delay
project-source-completeness = Source completeness
project-report-warnings = Warnings
project-report-no-warnings = No warnings.
project-evc-packages-title = WBS packages (aggregate amounts)
project-package = Package
project-evc-detail-title = Task, resource and accrual drill-down
project-actual-work = Actual work
project-fixed-cost-accrual = Fixed cost accrual
project-resources-and-rates = Resources / rates
project-save-baseline-title = Save approved baseline: { $slot }
project-save-baseline-hint = Capturing a baseline records a dated, approved revision. Rescheduling later will not overwrite it.
project-baseline-author = Author
project-baseline-reason = Reason
project-baseline-approver = Approved by
project-save-baseline-confirm = Approve and save baseline
project-baseline-fields-required = Enter a reason and an approver to save the baseline.
project-baseline-saving = Saving approved baseline…
project-baseline-save-failed = Could not save the baseline.
project-baseline-saved = Baseline { $slot } revision { $revision } saved.
project-reschedule-title = Move remaining work
project-reschedule-hint = Incomplete work moves to the target working day. Actual work and approved baselines are preserved.
project-move-remaining-to = Move remaining work to
project-reschedule-confirm = Move remaining work
project-status-date-required = Set a status date first.
project-reschedule-saving = Moving remaining work…
project-reschedule-failed = Could not move remaining work.
project-reschedule-done = Moved remaining work on { $count } task(s).
project-handover-exported = Handover report exported for { $slot }.
project-handover-failed = Could not export the handover report: { $error }
project-reset-default-done = Default Entry split view restored.
project-status-date-failed = Could not set the status date.
project-status-date-saved = Status date set to { $date }.
project-edit-conflict = プロジェクトは別の場所で変更されました。下書きは保持されています。保存前に再読み込みしてください。
project-predecessor-conflict = 依存関係がタスクの制約または期限と競合しています。
project-row-label = 行 { $row }
project-redo-done = やり直しを適用しました。
project-paste-done = { $rows } 行を貼り付けました。
project-zoom-day = 日
project-gantt-week-label = 週 { $date }
project-gantt-quarter-label = 第{ $quarter }四半期 { $year }
project-gantt-keyboard-hint = Alt+左/右でバーを移動、Enterでタスクを選択します。

# #4278 — actuals entry, baseline revision comparison and export loss decision
project-record-actuals = 実績を入力
project-actuals-title = 実績を入力: { $task }
project-actuals-hint = 実績進捗、残作業、期間別の実績時間を入力します。不整合な値は保存前に警告されます。
project-actuals-task = タスク
project-actuals-status-date = 基準日
project-actuals-start = 実際の開始日
project-actuals-finish = 実際の終了日
project-actuals-remaining-duration = 残期間（日）
project-actuals-remaining-work = 残作業（時間）
project-actuals-physical = 物理的進捗率
project-actuals-percent-work = 作業完了率
project-actuals-percent-complete = 完了率
project-actuals-work = 期間別実績作業（1行: YYYY-MM-DD=時間）
project-actuals-work-placeholder = 2026-03-02=8
project-actuals-work-invalid = 実績作業の { $line } 行目は YYYY-MM-DD=時間 の形式で入力してください。
project-actuals-number-invalid = { $field } は数値で入力してください。
project-actuals-select-task = まずタスクがあるプロジェクトを選択してください。
project-actuals-saving = 実績を保存中…
project-actuals-saved = { $task } の実績を保存しました。
project-actuals-failed = 実績を保存できませんでした。
project-actuals-confirm = 実績を保存
project-baseline-compare-title = ベースライン改訂の比較
project-baseline-compare-summary = 前回 r{ $previous } ({ $previousApprover }) → 最新 r{ $latest } ({ $latestApprover })
project-baseline-compare-changed = 改訂間で { $count } 件のタスクが変更されました
project-baseline-compare-none = 2つの改訂間でタスクの値は変更されていません。
project-baseline-compare-work = 作業
project-baseline-compare-cost = コスト
project-export-csv-loss = この形式は承認済みベースラインや追跡項目を保持できません。影響行: { $rows }
project-export-csv-ack = 縮小CSVをそのままエクスポート
project-total-baseline-work = ベースライン作業
project-total-forecast-work = 予測作業
