# =============================================================================
# General Bots — ja — Attendant (support queue)
#
# Split from ui.ftl (#2087). English is the source of truth: author keys in
# botlib/locales/en/ and never define the same key in two files.
# =============================================================================

# =============================================================================
# ATTENDANT / XRM SCREENS
# =============================================================================
# -----------------------------------------------------------------------------
# XRM Disabled State
# -----------------------------------------------------------------------------
attendant-xrm-disabled = XRM機能が有効になっていません
attendant-xrm-disabled-desc = アテンダント コンソールでは、このボットに対して XRM 機能を有効にする必要があります。これにより、人間のエージェントがボットから転送された会話を受信して​​応答できるようになります。
attendant-xrm-enable-instruction = XRM 機能を有効にするには、ボットの
attendant-xrm-config-file = config.csv
attendant-xrm-create-attendant = 次に、
attendant-xrm-attendant-file = アテンダント.csv
attendant-xrm-configure-team = チームを構成するファイル

# -----------------------------------------------------------------------------
# Queue Sidebar
# -----------------------------------------------------------------------------
attendant-title = アテンダントコンソール
attendant-status-online = オンライン
attendant-status-busy = 忙しい
attendant-status-away = 離れて
attendant-status-offline = オフライン
attendant-status-ready = オンライン - 会話の準備完了
attendant-status-busy-msg = 忙しい - 会話の処理
attendant-status-away-msg = 離れています - すぐに戻ってきます
attendant-status-offline-msg = オフライン - 利用できません

# -----------------------------------------------------------------------------
# Queue Stats
# -----------------------------------------------------------------------------
attendant-waiting = 待っています
attendant-active = アクティブ
attendant-resolved = 解決済み
attendant-mine = 私のもの

# -----------------------------------------------------------------------------
# Queue Filters
# -----------------------------------------------------------------------------
attendant-filter-all = すべて
attendant-filter-waiting = 待っています
attendant-filter-mine = 私のもの
attendant-filter-priority = 優先順位

# -----------------------------------------------------------------------------
# Conversation List
# -----------------------------------------------------------------------------
attendant-no-conversations = キューに会話はありません
attendant-new-conversations-appear = 新しい会話がここに表示されます
attendant-unread = 未読
attendant-typing = タイピング中...
attendant-select-conversation = 会話を選択してください
attendant-select-conversation-desc = キューから会話を選択して応答を開始します

# -----------------------------------------------------------------------------
# Channel Tags
# -----------------------------------------------------------------------------
attendant-channel-whatsapp = ワッツアップ
attendant-channel-teams = チーム
attendant-channel-instagram = インスタグラム
attendant-channel-web = ウェブ
attendant-channel-telegram = 電報
attendant-channel-email = 電子メール

# -----------------------------------------------------------------------------
# Priority Tags
# -----------------------------------------------------------------------------
attendant-priority-urgent = 緊急
attendant-priority-high = 高
attendant-priority-normal = ノーマル

# -----------------------------------------------------------------------------
# Chat Area
# -----------------------------------------------------------------------------
attendant-message-placeholder = メッセージを入力してください...
attendant-send = 送信
attendant-attach-file = ファイルを添付する
attendant-insert-emoji = 絵文字の挿入
attendant-quick-responses = 素早い対応
attendant-transfer = 転送
attendant-resolve = 解決する
attendant-more-actions = さらなるアクション

# -----------------------------------------------------------------------------
# Quick Responses
# -----------------------------------------------------------------------------
attendant-quick-greeting = こんにちは！今日はどのようにお手伝いできますか?
attendant-quick-thanks = ご理解いただきありがとうございます。
attendant-quick-checking = それを確認させてください。
attendant-quick-moment = ちょっとお待ちください。

# -----------------------------------------------------------------------------
# Transfer Modal
# -----------------------------------------------------------------------------
attendant-transfer-title = 転送の会話
attendant-transfer-to = 転送先
attendant-transfer-reason = 理由（任意）
attendant-transfer-reason-placeholder = なぜこの会話を転送するのですか?
attendant-transfer-cancel = キャンセル
attendant-transfer-confirm = 転送

# -----------------------------------------------------------------------------
# AI Insights Sidebar
# -----------------------------------------------------------------------------
attendant-ai-insights = AI の洞察
attendant-ai-summary = 会話の要約
attendant-ai-tips = ヒント
attendant-ai-sentiment = 顧客感情
attendant-sentiment-positive = ポジティブ
attendant-sentiment-neutral = ニュートラル
attendant-sentiment-negative = ネガティブ
attendant-smart-replies = スマート リプライ
attendant-confidence = 自信
attendant-source = ソース

# -----------------------------------------------------------------------------
# Customer Details
# -----------------------------------------------------------------------------
attendant-customer-details = 顧客の詳細
attendant-customer-name = 名前
attendant-customer-email = 電子メール
attendant-customer-phone = 電話
attendant-customer-location = 場所
attendant-customer-tags = タグ

# -----------------------------------------------------------------------------
# Conversation History
# -----------------------------------------------------------------------------
attendant-history = 歴史
attendant-history-resolved = 解決済み
attendant-history-transferred = 転送されました
attendant-history-abandoned = 放棄された
attendant-view-history = 全履歴を表示

# -----------------------------------------------------------------------------
# Toast Messages
# -----------------------------------------------------------------------------
attendant-toast-transferred = 会話は正常に転送されました
attendant-toast-resolved = 会話が解決済みとしてマークされました
attendant-toast-assigned = あなたに割り当てられた会話
attendant-toast-error = エラーが発生しました
attendant-toast-connection-lost = 接続が失われました。再接続中...
attendant-toast-connection-restored = 接続が回復しました

# semantic i18n key (#2542)
handoff-title = チャットボット引き継ぎと分析

# semantic i18n key (#2542)
handoff-tab-queue = 引き継ぎキュー

# semantic i18n key (#2542)
handoff-tab-agents = エージェント

# semantic i18n key (#2542)
handoff-tab-channels = チャネル

# semantic i18n key (#2542)
handoff-tab-csat = CSAT

# semantic i18n key (#2542)
handoff-tab-transcripts = トランスクリプト

# semantic i18n key (#2542)
handoff-tab-sla = SLAモニター

# semantic i18n key (#2542)
handoff-transfer-title = 会話を転送

# semantic i18n key (#2542)
handoff-transfer-reason-skill = スキルの不一致

# semantic i18n key (#2542)
handoff-transfer-reason-workload = 負荷分散

# semantic i18n key (#2542)
handoff-transfer-reason-escalation = 顧客エスカレーション

# semantic i18n key (#2542)
handoff-transfer-reason-vip = VIP対応

# semantic i18n key (#2542)
handoff-placeholder-search-conversations = 会話を検索...
handoff-placeholder-search-transcripts = キーワードまたは担当者で記録を検索...
handoff-placeholder-transfer-note = 引き継ぎ担当者への補足情報（任意）

# semantic i18n key (#2542)
attendant-placeholder-transfer-reason = 例：技術的な問題、専門家が必要

# -----------------------------------------------------------------------------
# AI insights placeholder while the model answers
# -----------------------------------------------------------------------------
attendant-insights-analyzing = 分析中...

# #3363 — suite audit: explicit empty/denied/unavailable states and mobile recovery.
attendant-open-queue = 会話キューを開く

# #3438 — Handoff console: queue → claim → resolve → transcript.
handoff-auth-required = Handoff を開くにはサインインしてください
handoff-queue-error = キューを読み込めませんでした: {error}
handoff-summary-pending = 保留中の転送
handoff-summary-total = キューの合計
handoff-summary-avg-wait = 平均待ち時間
handoff-summary-longest = 最長待ち時間
handoff-queue-empty-title = 開いているハンドオフはありません
handoff-queue-empty-desc = 顧客がチャットで担当者を求めると（TRANSFER TO HUMAN）、またはエージェントが会話をエスカレーションすると、ここに表示されます。
handoff-claimed-by = {agent} に割り当て済み
handoff-unassigned = 未割り当て
handoff-unknown-customer = 不明な顧客
handoff-no-topic = トピック未記録
handoff-wait = 待機
handoff-priority = 優先度
handoff-claim = 引き受ける
handoff-open = 開く
handoff-resolve = 解決
handoff-claimed = 会話を引き受けました
handoff-claim-failed = 引き受けに失敗しました: {error}
handoff-no-conversation = 会話が選択されていません
handoff-select-agent = エージェントを選択…
handoff-transferred = 会話を割り当てました
handoff-transferred-context = {conversation} を {agent} に転送しました。
handoff-transfer-failed = 転送に失敗しました: {error}
handoff-conversation = 会話
handoff-conversation-error = 会話を読み込めませんでした: {error}
handoff-no-session = このハンドオフにはリンクされたチャットセッションがありません。
handoff-thread-empty = この会話にはまだメッセージが保存されていません。
handoff-customer = 顧客
handoff-agent = エージェント
handoff-reply-sent = 返信を会話に保存しました
handoff-reply-failed = 返信に失敗しました: {error}
handoff-rating-none = 評価なし
handoff-resolved-transcript = 解決済み — トランスクリプト {id} を保存しました
handoff-resolved = 会話を解決しました
handoff-resolve-failed = 解決に失敗しました: {error}
handoff-agents-empty = このワークスペースにはまだエージェントがいません。
handoff-agents-error = エージェントを利用できません: {error}
handoff-join-agent = エージェントとして参加
handoff-you = あなた
handoff-agent-joined = エージェントになりました
handoff-agent-join-failed = エージェント席を作成できませんでした: {error}
handoff-agent-name = エージェント名:
handoff-agent-email = エージェントのメール:
handoff-agent-skills = スキル（カンマ区切り）:
handoff-agent-create-failed = エージェントを作成できませんでした: {error}
handoff-sla-error = SLA を利用できません: {error}
handoff-sla-no-data = 解決済みの会話はまだありません
handoff-sla-first-response = 初回応答 < 30秒
handoff-sla-resolution = 解決 < 4時間
handoff-sla-csat = CSAT > 4.0
handoff-sla-target = 目標 {target}%
handoff-sla-first-response-short = 初回応答
handoff-sla-breached = 違反
handoff-sla-no-breaches = 有効な SLA 違反はありません
handoff-transcripts-error = トランスクリプトを利用できません: {error}
handoff-transcripts-empty = トランスクリプトはまだありません。会話を解決すると保存されます。
handoff-transcript = トランスクリプト
handoff-transcript-empty = このトランスクリプトにはメッセージのスナップショットが保存されていません。
handoff-transcript-notes = 解決メモ
handoff-transcript-error = トランスクリプトを利用できません: {error}
handoff-deflection-empty = デフレクションデータがありません
handoff-deflection-error = デフレクションデータを利用できません
handoff-analytics-error = 分析を利用できません: {error}
handoff-analytics-empty = 解決済みの会話はまだありません — 最初のトランスクリプト後に分析が表示されます。
handoff-analytics-transfers = 転送（保存済み）
handoff-analytics-periods = 活動のあった日数: {count}
handoff-analytics-avg-wait = エージェント対応までの平均待ち時間
handoff-analytics-avg-handle = 平均対応時間
handoff-analytics-satisfaction = 満足度
handoff-channels-error = チャネルを利用できません: {error}
handoff-channels-empty = チャネルはまだありません。チャットからハンドオフが届くと表示されます。
handoff-channel-active = 有効
handoff-channel-waiting = 待機中
handoff-channel-agents = エージェント
handoff-channel-kind = 種類
handoff-channel-source = ソース
handoff-channel-derived = キューから
handoff-channel-configured = 設定済み
handoff-csat-error = CSAT を利用できません: {error}
handoff-csat-overall = 総合スコア
handoff-csat-count = {count} 件の評価
handoff-csat-positive = 4 または 5 の評価
handoff-csat-helpfulness = 有用性
handoff-csat-responses = 回答数
handoff-csat-collected = 解決時に収集
handoff-csat-recent = 最近の評価
handoff-csat-empty = 評価はまだありません
handoff-csat-no-comment = コメントなし
handoff-analytics-day-detail = 待機 {wait} · 対応 {handle}
handoff-all-channels = すべてのチャネル
handoff-channel-webchat = ウェブチャット
handoff-channel-whatsapp = WhatsApp
handoff-channel-telegram = Telegram
handoff-channel-email = メール
handoff-refresh = 更新
handoff-stat-active = 対応中の会話
handoff-stat-queue = キュー内
handoff-stat-agents = 対応可能なエージェント
handoff-stat-wait = 平均待ち時間（秒）
handoff-stat-csat = CSAT スコア
handoff-agents-invite = + エージェントを招待
handoff-agents-export = CSV をエクスポート
handoff-col-agent = エージェント
handoff-col-status = ステータス
handoff-col-active-chats = 対応中のチャット
handoff-col-handled-today = 本日の対応数
handoff-col-avg-handling = 平均対応時間
handoff-col-csat = CSAT
handoff-col-skills = スキル
handoff-col-actions = 操作
handoff-deflection-title = 主なデフレクション理由
handoff-col-reason = 理由
handoff-col-count = 件数
handoff-col-trend = 傾向
handoff-recent-csat = 最近の CSAT 回答
handoff-col-date = 日付
handoff-col-customer = 顧客
handoff-col-channel = チャネル
handoff-col-rating = 評価
handoff-col-comment = コメント
handoff-col-duration = 時間
handoff-col-messages = メッセージ
handoff-col-outcome = 結果
handoff-sla-breaches-title = 有効な SLA 違反
handoff-col-conversation = 会話
handoff-col-stage = 段階
handoff-col-elapsed = 経過
handoff-col-sla = SLA
handoff-target-agent = 転送先エージェント
handoff-transfer-reason = 転送理由
handoff-internal-note = 内部メモ
handoff-reply-placeholder = 顧客への返信を入力…
handoff-reply-send = 返信を送信
handoff-resolve-title = 会話を解決
handoff-outcome = 結果
handoff-outcome-resolved = 解決
handoff-outcome-transferred = 転送済み
handoff-outcome-abandoned = 中断
handoff-csat-rating = 顧客評価
handoff-notes = 解決メモ
handoff-notes-placeholder = この顧客に何を行いましたか？

# --- #3427 attendant join, queue and connection states ---
attendant-queue-loading = 会話を読み込み中…
attendant-queue-empty = 待機中の会話はありません
attendant-filter-empty = このフィルターに一致する会話はありません。
attendant-filter-queue = 会話を絞り込む
attendant-join-title = 担当者として参加
attendant-join-desc = このサインイン中のアカウントを登録すると、ボットから転送された会話を受け取れます。
attendant-join = 担当者として参加
attendant-joining = 参加しています…
attendant-join-failed = 担当者として参加できませんでした。
attendant-join-first = 会話を引き受ける前に担当者として参加してください。
attendant-join-rejoin = 前回のセッションは終了しました。再度参加すると会話を受け取れます。
attendant-not-joined = 未参加
attendant-status-not-joined = 参加すると会話を受け取れます
attendant-status-waiting = 待機中
attendant-status-queued = 待ち行列
attendant-status-assigned = 割り当て済み
attendant-status-active = 対応中
attendant-status-resolved = 解決済み
attendant-anonymous = 匿名
attendant-you = あなた
attendant-claim = 引き受ける
attendant-claim-next = 次の会話を担当
attendant-claim-next-title = キューの次の会話を担当します (N)
attendant-claim-next-hint = キューの次 · N キー
attendant-claim-next-empty = 待機中の会話はありません。キューは空です。
attendant-claim-next-taken = 別の担当者がこの会話を引き受けました。キューを更新しました。
attendant-claim-next-denied = 次の会話を引き受ける前に担当者として参加してください。
attendant-claim-next-unavailable = キューは現在利用できません。もう一度お試しください。
attendant-claim-next-success = {name} を担当 · キューの位置 {position}
attendant-claim-next-in-progress = 次の会話を引き受けています…
attendant-retry = 再試行
attendant-connection-offline = オフライン
attendant-connection-live = リアルタイム
attendant-connection-polling = 定期更新
attendant-sign-in-required = 担当者コンソールを使うにはサインインしてください。
attendant-forbidden = 担当者コンソールを使用する権限がありません。
attendant-server-error = 担当者サービスを利用できません。もう一度お試しください。
attendant-http-error = リクエストに失敗しました ({status})
attendant-history-empty = 過去の会話はありません。
attendant-no-messages = まだメッセージはありません。
attendant-intent-empty = メッセージを待っています…
attendant-intent-general = 一般的な問い合わせ
attendant-summary-empty = 会話が選択されていません
attendant-ai-intent = 検出された意図
attendant-transfer-no-agents = 他の担当者はオンラインではありません。
attendant-select-attendant = 先に担当者を選んでください。
attendant-select-first = 先に会話を選んでください。
attendant-toast-joined = 担当者としてオンラインになりました。
attendant-toast-message-sent = メッセージを送信しました
attendant-toast-message-accepted = メッセージを配信待ちとして受け付けました
attendant-toast-new-conversation = 待ち行列に新しい会話があります
attendant-toast-new-message = {name} から新しいメッセージ
attendant-toast-transfer-in = 会話があなたに転送されました
attendant-just-now = たった今
attendant-reply-greeting = こんにちは！本日はどのようなご用件でしょうか？
attendant-reply-help = 喜んでお手伝いします。確認いたします。
attendant-reply-anything = 他にお手伝いできることはありますか？
attendant-polish = AI でメッセージを整える
attendant-polish-disabled = メッセージの整文は無効です。
attendant-polish-done = メッセージを整えました。
attendant-polish-empty = 先にメッセージを入力してください。
attendant-quick-anything = 他にお手伝いできることはありますか？
attendant-status-abandoned = 放棄

# --- #4727 attendant MVP: fixture, canned responses, tags and wrap-up ---
attendant-fixture-load = サンプルデータを読み込む
attendant-fixture-ready = オペレーターのサンプルデータを準備しました。
attendant-fixture-forbidden = サンプルデータを読み込むには管理者権限が必要です。
attendant-fixture-failed = サンプルデータを読み込めませんでした: {error}
attendant-canned-load-failed = 定型応答を読み込めませんでした。
attendant-tags-edit = 会話タグを編集
attendant-tags-title = 会話タグ
attendant-tags-empty = タグは付いていません
attendant-tags-none-available = 利用可能なタグはありません
attendant-tags-save = タグを保存
attendant-tags-saved = タグを保存しました
attendant-tags-load-failed = タグを読み込めませんでした。
attendant-wrap-up-title = 会話を終了
attendant-wrap-up-code = 終了コード
attendant-wrap-up-code-none = 終了コードなし
attendant-wrap-up-no-codes = 利用可能な終了コードはありません
attendant-wrap-up-notes = 終了メモ
attendant-wrap-up-notes-placeholder = 記録用の解決メモを追加してください
attendant-wrap-up-follow-up = フォローアップが必要
attendant-wrap-up-follow-up-date = フォローアップ日
attendant-wrap-up-confirm = 終了して閉じる
attendant-wrap-up-codes-load-failed = 終了コードを読み込めませんでした。
attendant-wrap-up-failed = 会話を終了できませんでした: {error}
attendant-toast-wrap-up-done = 会話を終了しました
