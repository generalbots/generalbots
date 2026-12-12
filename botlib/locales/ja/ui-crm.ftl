# =============================================================================
# General Bots — ja — CRM
#
# Split from ui.ftl (#2087). English is the source of truth: author keys in
# botlib/locales/en/ and never define the same key in two files.
# =============================================================================

# =============================================================================
# CRM
# =============================================================================
# -----------------------------------------------------------------------------
# CRM Navigation & General
# -----------------------------------------------------------------------------
crm-title = CRM
crm-pipeline = パイプライン
crm-leads = リード
crm-opportunities = 機会
crm-accounts = アカウント
crm-contacts = 連絡先
crm-activities = 活動内容

# -----------------------------------------------------------------------------
# CRM Entities
# -----------------------------------------------------------------------------
crm-lead = リード
crm-lead-desc = 資格のない見込み客
crm-opportunity = 機会
crm-opportunity-desc = 適格な販売機会
crm-account = アカウント
crm-account-desc = 会社または団体
crm-contact = お問い合わせ
crm-contact-desc = アカウントの人
crm-activity = アクティビティ
crm-activity-desc = 仕事、電話、メール

# -----------------------------------------------------------------------------
# CRM Actions
# -----------------------------------------------------------------------------
crm-qualify = 資格を得る
crm-convert = 変換する
crm-won = 勝った
crm-lost = 紛失
crm-new-lead = 新しいリード
crm-new-opportunity = 新しい機会
crm-new-account = 新しいアカウント
crm-new-contact = 新しい連絡先

# -----------------------------------------------------------------------------
# CRM Fields
# -----------------------------------------------------------------------------
crm-stage = ステージ
crm-value = 値
crm-probability = 確率
crm-close-date = 終了日
crm-company = 会社名
crm-phone = 電話
crm-email = 電子メール
crm-source = ソース
crm-owner = オーナー

# -----------------------------------------------------------------------------
# CRM Pipeline Stages
# -----------------------------------------------------------------------------
crm-pipeline-new = 新しい
crm-pipeline-contacted = 連絡済み
crm-pipeline-qualified = 資格のある
crm-pipeline-proposal = 提案
crm-pipeline-negotiation = 交渉
crm-pipeline-closed-won = クローズドウォン
crm-pipeline-closed-lost = 閉店しました 紛失しました

# -----------------------------------------------------------------------------
# CRM Stats & Metrics
# -----------------------------------------------------------------------------
crm-subtitle = リード、商談、顧客を管理する
crm-stage-lead = リード
crm-stage-qualified = 資格のある
crm-stage-proposal = 提案
crm-stage-negotiation = 交渉
crm-stage-won = 勝った
crm-stage-lost = 紛失
crm-conversion-rate = コンバージョン率
crm-pipeline-value = パイプラインの価値
crm-avg-deal = 平均取引サイズ
crm-won-month = 今月の勝ち

# -----------------------------------------------------------------------------
# CRM Empty States
# -----------------------------------------------------------------------------
crm-no-leads = リードが見つかりませんでした
crm-no-opportunities = 機会が見つかりませんでした
crm-no-accounts = アカウントが見つかりませんでした
crm-no-contacts = 連絡先が見つかりませんでした
crm-drag-hint = カードをドラッグしてステージを変更します

# CRM / Mail / Campaigns integration keys
crm-compose-email = 電子メールを作成する
crm-send-email = 電子メールを送信する
mail-snooze = スヌーズ
mail-snooze-later-today = 本日この後（午後6時）
mail-snooze-tomorrow = 明日（午前8時）
mail-snooze-next-week = 来週（月曜午前8時）
mail-crm-log = CRMにログを記録する
mail-crm-create-lead = リードの作成
mail-add-to-list = リストに追加
campaign-send-email = 電子メールを送信する
crm-add-lead = Add Lead
crm-audit-title = Audit trail
crm-campaigns = Campaigns
crm-col-account = Account
crm-col-actions = Actions
crm-col-city = City
crm-col-close = Expected Close
crm-col-close-date = Expected Close
crm-col-contact = Contact
crm-col-contacts = Deals
crm-col-customer = Customer
crm-col-delivery = Delivery
crm-col-email = Email
crm-col-industry = Industry
crm-col-items = Items
crm-col-name = Name
crm-col-number = Number
crm-col-owner = Owner
crm-col-phone = Phone
crm-col-probability = Probability
crm-col-revenue = Annual Revenue
crm-col-source = Source
crm-col-stage = Stage
crm-col-status = Status
crm-col-title = Title
crm-col-total = Total
crm-col-valid-until = Valid until
crm-col-value = Value
crm-create-lead = Create Contact
crm-currency = Currency
crm-deals = Deals
crm-estimated-value = Estimated Value
crm-filter-all = All
crm-filter-lost = Lost
crm-filter-negotiation = Negotiation
crm-filter-new = New
crm-filter-proposal = Proposal
crm-filter-qualified = Qualified
crm-filter-won = Won
crm-first-name = First Name
crm-job-title = Job Title
crm-last-name = Last Name
crm-loading = Loading…
crm-new = New
crm-new-deal = New Deal
crm-notes = Notes
crm-orders = Orders
crm-quotes = Quotes & Orders
crm-search-placeholder-deals = Search deals, accounts...
crm-source-cold-call = Cold Call
crm-source-email = Email Campaign
crm-source-event = Event/Conference
crm-source-linkedin = LinkedIn
crm-source-other = Other
crm-source-partner = Partner
crm-source-referral = Referral
crm-source-website = Website
crm-this-month = Won This Month
crm-total-value = Total Pipeline Value

# semantic i18n key (#2542)
crm-filter-opportunities-placeholder = 商談を絞り込む…
crm-filter-deals-placeholder = 取引を絞り込む…
crm-filter-accounts-placeholder = 取引先を絞り込む…
crm-filter-contacts-placeholder = 連絡先を絞り込む…
crm-filter-campaigns-placeholder = キャンペーンを絞り込む…

# semantic i18n key (#2542)
crm-placeholder-email = taro@example.co.jp
crm-placeholder-deal-lost-reason = 取引を失注した理由
crm-placeholder-first-name = 太郎
crm-placeholder-last-name = 山田
crm-placeholder-phone = +81 90-1234-5678
crm-placeholder-company-name = 会社名
crm-placeholder-job-title = CEO、マネージャーなど
crm-placeholder-amount = 0.00
crm-placeholder-lead-lost-reason = このリードが停滞した理由
crm-placeholder-lead-notes = このリードに関する追加情報...
crm-placeholder-website = https://

# semantic i18n key (#2542)
crm-placeholder-search-contacts = 連絡先を検索...

# Chat header / app chrome (#2542)
crm-lost-reason-title = なぜ取引は失注しましたか？

# -----------------------------------------------------------------------------
# #2328 — loading / empty / error state copy
# -----------------------------------------------------------------------------
crm-opps-empty-title = まだ商談がありません
crm-opps-empty-desc = 商談は見込みのある販売を初回接触から成約まで追跡します。
crm-opps-empty-action = 商談を作成
crm-deals-empty-title = まだ取引がありません
crm-deals-empty-desc = 各ステージの取引が金額と担当者とともにここに表示されます。
crm-deals-empty-action = 取引を追加
crm-accounts-empty-title = まだ取引先がありません
crm-accounts-empty-desc = 取引先は販売先の企業です。連絡先と取引はそこにまとまります。
crm-accounts-empty-action = 取引先を追加
crm-contacts-empty-title = まだ連絡先がありません
crm-contacts-empty-desc = やり取りする相手がここにあります。名前、メール、電話、所属取引先です。
crm-contacts-empty-action = 連絡先を追加
crm-campaigns-empty-title = まだキャンペーンがありません
crm-campaigns-empty-desc = キャンペーンは見込み客をパイプラインに導く施策をまとめます。
crm-campaigns-empty-action = キャンペーンを作成

# -----------------------------------------------------------------------------
# #2328 — audit drawer + campaign metrics state copy
# -----------------------------------------------------------------------------
crm-audit-empty = 監査エントリはまだありません
crm-audit-unavailable = 監査を利用できません ({ $status })
crm-campaign-metrics-sent = 送信 { $sent } · 配信 { $delivered } · 開封 { $opened } · クリック { $clicked }
crm-revenue-detail = Replies: { $reply } · Unsubscribes: { $unsubscribe } · Bounces: { $bounce } · Complaints: { $complaint } · Skips: { $skip }
crm-revenue-influenced = Influenced deals: { $deals } · won: { $won }
crm-revenue-unattributed = Unattributed touches: { $count }
crm-revenue-unavailable = Revenue attribution is unavailable.
crm-revenue-note-unattributed = Some touches could not be attributed to a campaign.
crm-revenue-note-unknown = Some events use an unrecognised type.
crm-revenue-note-incomplete-money = Revenue is omitted because deal values are incomplete or mixed.
crm-revenue-note-no-cohort = Conversion rate is unavailable without a deal cohort.
crm-revenue-note-roi = ROI is not reported because campaign budget is not reconciled.

# #3071 — deal attachments.
crm-attachments = 添付ファイル
crm-attachment-add = ファイルを追加
crm-attachment-empty = 添付ファイルはまだありません
crm-attachment-delete = 添付ファイルを削除

# #3077 — quote raised from a deal.
crm-quote-new = 新しい見積
crm-quote-from-deal = 商談
crm-quote-no-deal = 商談なし
crm-order-new = 新しい注文
crm-order-create-failed = ドキュメントを作成できませんでした。

# -----------------------------------------------------------------------------
# #3317 — typed CRM custom fields
# -----------------------------------------------------------------------------
crm-custom-fields = カスタムフィールド
crm-custom-fields-hint = このレコードに保存される型付きの追加フィールドです。不明な旧キーは保持されます。
crm-cf-kind = 種別
crm-cf-stage-focus = ステージの焦点
crm-cf-sector-focus = セクターの焦点
crm-cf-cheque-min = 小切手の下限
crm-cf-cheque-max = 小切手の上限
crm-cf-email-role = メールの役割
crm-cf-deadline = 期限
crm-cf-do-not-contact = 連絡しない
crm-cf-legacy-source = 旧ソース
crm-cf-opt-client = 顧客
crm-cf-opt-prospect = 見込み客
crm-cf-opt-partner = パートナー
crm-cf-opt-vendor = ベンダー
crm-cf-opt-other = その他
crm-cf-opt-work = 仕事
crm-cf-opt-personal = 個人
crm-cf-opt-billing = 請求
crm-cf-choose = 選択…
crm-cf-error-number = 有効な数値を入力してください。
crm-cf-error-date = 有効な日付を入力してください（YYYY-MM-DD）。
crm-cf-error-select = 一覧のオプションから選択してください。
crm-cf-error-text = 有効な値を入力してください。
crm-cf-error-boolean = true または false を入力してください。
crm-cf-error-too-long = 値が長すぎます。
crm-cf-error-invalid = 無効な値です。
