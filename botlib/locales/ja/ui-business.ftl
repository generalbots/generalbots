# =============================================================================
# General Bots — ja — Billing, products and tickets
#
# Split from ui.ftl (#2087). English is the source of truth: author keys in
# botlib/locales/en/ and never define the same key in two files.
# =============================================================================

# -----------------------------------------------------------------------------
# Analytics (additional UI keys)
# -----------------------------------------------------------------------------
analytics-dashboard-title = 分析ダッシュボード
analytics-last-hour = 最後の1時間
analytics-last-6h = 過去6時間
analytics-last-24h = 過去 24 時間
analytics-last-7d = 過去 7 日間
analytics-last-30d = 過去 30 日間

# =============================================================================
# Billing
# =============================================================================
# -----------------------------------------------------------------------------
# Billing Navigation & General
# -----------------------------------------------------------------------------
billing-title = 請求
billing-invoices = 請求書
billing-payments = 支払い
billing-quotes = 引用
billing-dashboard = ダッシュボード

# -----------------------------------------------------------------------------
# Billing Entities
# -----------------------------------------------------------------------------
billing-invoice = 請求書
billing-invoice-desc = 顧客への請求書
billing-payment = お支払い
billing-payment-desc = 支払いを受け取りました
billing-quote = 引用
billing-quote-desc = 価格見積

# -----------------------------------------------------------------------------
# Billing Status
# -----------------------------------------------------------------------------
billing-due-date = 期限
billing-overdue = 期限を過ぎました
billing-paid = 有料
billing-pending = 保留中
billing-draft = 草案
billing-sent = 送信済み
billing-partial = 部分的
billing-cancelled = キャンセルされました

# -----------------------------------------------------------------------------
# Billing Actions
# -----------------------------------------------------------------------------
billing-new-invoice = 新しい請求書
billing-new-quote = 新しい見積書
billing-new-payment = 新規支払い
billing-send-invoice = 請求書の送信
billing-record-payment = 支払いの記録
billing-mark-paid = 有料としてマークする
billing-void = ボイド

# -----------------------------------------------------------------------------
# Billing Fields
# -----------------------------------------------------------------------------
billing-amount = 金額
billing-tax = 税金
billing-subtotal = 小計
billing-total = 合計
billing-discount = 割引
billing-line-items = 品目
billing-add-item = アイテムの追加
billing-remove-item = アイテムの削除
billing-customer = お客様
billing-issue-date = 発行日
billing-payment-terms = 支払い条件
billing-notes = 注意事項
billing-invoice-number = 請求書番号
billing-quote-number = 見積書番号

# -----------------------------------------------------------------------------
# Billing Reports
# -----------------------------------------------------------------------------
billing-revenue = 収益
billing-outstanding = 優れた
billing-this-month = 今月
billing-last-month = 先月
billing-total-paid = 支払総額
billing-total-overdue = 延滞合計
billing-subtitle = 請求書、支払い、見積書
billing-revenue-month = 今月の収益
billing-total-revenue = 総収益
billing-paid-month = 今月支払い済み

# -----------------------------------------------------------------------------
# Billing Empty States
# -----------------------------------------------------------------------------
billing-no-invoices = 請求書が見つかりません
billing-no-payments = 支払いが見つかりませんでした
billing-no-quotes = 引用符が見つかりませんでした

# =============================================================================
# Products
# =============================================================================
# -----------------------------------------------------------------------------
# Products Navigation & General
# -----------------------------------------------------------------------------
products-title = 製品
products-catalog = カタログ
products-services = サービス
products-price-lists = 価格表
products-inventory = 在庫

# -----------------------------------------------------------------------------
# Products Entities
# -----------------------------------------------------------------------------
products-product = 製品
products-product-desc = 物理的またはデジタル製品
products-service = サービス
products-service-desc = サービス内容
products-price-list = 価格表
products-price-list-desc = 価格帯

# -----------------------------------------------------------------------------
# Products Actions
# -----------------------------------------------------------------------------
products-new-product = 新製品
products-new-service = 新サービス
products-new-price-list = 新しい価格表
products-new-pricelist = 新しい価格表
products-edit-product = 製品の編集
products-duplicate = 重複

# -----------------------------------------------------------------------------
# Products Fields
# -----------------------------------------------------------------------------
products-sku = SKU
products-category = カテゴリ
products-price = 価格
products-unit = ユニット
products-stock = 在庫
products-cost = コスト
products-margin = マージン
products-barcode = バーコード

# -----------------------------------------------------------------------------
# Products Status
# -----------------------------------------------------------------------------
products-in-stock = 在庫あり
products-out-of-stock = 在庫切れ
products-low-stock = 在庫僅少
products-active = アクティブ
products-inactive = 非アクティブ
products-featured = 注目の
products-archived = アーカイブ済み

# -----------------------------------------------------------------------------
# Products Stats & Metrics
# -----------------------------------------------------------------------------
products-subtitle = 製品、サービス、価格を管理する
products-items = 製品
products-pricelists = 価格表
products-total-products = 総製品数
products-total-services = トータルサービス

# -----------------------------------------------------------------------------
# Products Empty States
# -----------------------------------------------------------------------------
products-no-products = 製品が見つかりませんでした
products-no-services = サービスが見つかりませんでした
products-no-price-lists = 価格表が見つかりません

# =============================================================================
# Tickets (Support Cases)
# =============================================================================
# -----------------------------------------------------------------------------
# Tickets Navigation & General
# -----------------------------------------------------------------------------
tickets-title = チケット
tickets-cases = 事例
tickets-open = 開く
tickets-closed = 閉店
tickets-all = すべてのチケット
tickets-my-tickets = 私のチケット

# -----------------------------------------------------------------------------
# Tickets Entities
# -----------------------------------------------------------------------------
tickets-case = ケース
tickets-case-desc = サポートチケット
tickets-resolution = 解像度
tickets-resolution-desc = AIが提案するソリューション

# -----------------------------------------------------------------------------
# Tickets Priority
# -----------------------------------------------------------------------------
tickets-priority = 優先順位
tickets-priority-low = 低い
tickets-priority-medium = 中
tickets-priority-high = 高
tickets-priority-urgent = 緊急

# -----------------------------------------------------------------------------
# Tickets Status
# -----------------------------------------------------------------------------
tickets-status = ステータス
tickets-status-new = 新しい
tickets-status-open = 開く
tickets-status-pending = 保留中
tickets-status-resolved = 解決済み
tickets-status-closed = 閉店
tickets-status-on-hold = 保留中

# -----------------------------------------------------------------------------
# Tickets Actions
# -----------------------------------------------------------------------------
tickets-new-ticket = 新しいチケット
tickets-assign = 割り当てる
tickets-reassign = 再割り当て
tickets-escalate = エスカレーション
tickets-resolve = 解決する
tickets-reopen = 再開
tickets-close = 閉じる
tickets-merge = マージ

# -----------------------------------------------------------------------------
# Tickets Fields
# -----------------------------------------------------------------------------
tickets-subject = 件名
tickets-description = 説明
tickets-category = カテゴリ
tickets-assigned = 担当者
tickets-unassigned = 未割り当て
tickets-created = 作成されました
tickets-updated = 更新されました
tickets-response-time = 応答時間
tickets-resolution-time = 解決時間
tickets-customer = お客様
tickets-internal-notes = 内部メモ
tickets-attachments = 添付ファイル

# -----------------------------------------------------------------------------
# Tickets AI Features
# -----------------------------------------------------------------------------
tickets-ai-suggestion = AIによる提案
tickets-apply-suggestion = 提案を適用する
tickets-ai-summary = AIの概要
tickets-similar-tickets = 類似のチケット
tickets-suggested-articles = おすすめの記事

# -----------------------------------------------------------------------------
# Tickets Empty States
# -----------------------------------------------------------------------------
tickets-no-tickets = チケットが見つかりませんでした
tickets-no-open = オープンチケットはありません
tickets-no-closed = 終了したチケットはありません
common-no = No
common-yes = Yes
products-billing-cycle = Billing Cycle
products-billing-type = Billing Type *
products-cat-all = All Categories
products-cat-consulting = Consulting
products-cat-development = Development
products-cat-hardware = Hardware
products-cat-implementation = Implementation
products-cat-maintenance = Maintenance
products-cat-other = Other
products-cat-software = Software
products-cat-subscription = Subscription
products-cat-support = Support
products-cat-training = Training
products-col-actions = Actions
products-col-currency = Currency
products-col-default = Default
products-col-description = Description
products-col-items = Items
products-col-name = Name
products-col-price = Price
products-col-status = Status
products-col-type = Type
products-col-unit = Unit
products-col-valid-from = Valid From
products-col-valid-to = Valid To
products-create = Create Product
products-create-service = Create Service
products-currency-all = All Currencies
products-cycle-annually = Annually
products-cycle-monthly = Monthly
products-cycle-quarterly = Quarterly
products-description = Description
products-image = Product Image
products-max-hours = Max. Hours (estimate)
products-min-hours = Min. Hours
products-name = Product Name *
products-create-admin-required = 商品、サービス、価格表、カテゴリーを追加できるのは管理者のみです。
products-new = New Product
products-pricelist-create = Create Price List
products-pricelist-currency = Currency
products-pricelist-description = Description
products-pricelist-markup = Default Markup %
products-pricelist-discount = 割引 %
products-pricelist-saved = 価格表を保存しました
products-pricelist-save-failed = 価格表を保存できませんでした
products-pricelist-name = Price List Name *
products-pricelist-type = Price List Type
products-pricelist-type-contract = Contract
products-pricelist-type-promotional = Promotional
products-pricelist-type-standard = Standard
products-pricelist-valid-from = Valid From
products-pricelist-valid-until = Valid Until
products-search-placeholder = Search products, services...
products-select-category = Select category...
products-select-type = Select type...
products-service-name = Service Name *
products-status = Status
products-status-active = Active
products-status-all = All
products-status-inactive = Inactive
products-taxable = Taxable
products-trial-days = Trial Period (days)
products-type-all = All Types
products-type-fixed = Fixed Price
products-type-hourly = Hourly Rate
products-type-recurring = Recurring (Subscription)
products-unit-day = Per Day
products-unit-hour = Hour
products-unit-license = License
products-unit-month = Month
products-unit-project = Per Project
products-unit-seat = Seat
products-unit-unit = Unit
products-unit-year = Year
products-upload-image = Click to upload image
products-update = 製品を更新
products-updated-success = 製品を更新しました
products-update-failed = 製品を更新できませんでした
products-created-success = 製品を作成しました
products-create-failed = 製品を保存できませんでした
products-stock-quantity = 在庫数量
products-low-stock-threshold = 在庫僅少しきい値
products-tax-rate = 税率 (%)

# semantic i18n key (#2542)
billing-placeholder-invoice-amount = ¥0
billing-placeholder-amount = 0.00
billing-placeholder-reference = 取引ID、小切手番号など
billing-placeholder-payment-notes = 支払いに関する追加メモ...
products-placeholder-service-name = 例: 技術コンサルティング
products-placeholder-service-description = サービス内容を説明してください...
products-placeholder-price = 0.00
products-placeholder-trial-days = 0
products-placeholder-min-hours = 1
products-placeholder-max-hours = 40
products-placeholder-pricelist-name = 例: 標準価格表 2026
products-placeholder-pricelist-description = 価格表の説明...
products-placeholder-markup = 0.00
products-placeholder-product-name = 製品名を入力
products-placeholder-sku = PRD-001
products-placeholder-product-description = 製品の説明...
products-placeholder-cost = 0.00
# semantic i18n key (#2542)
billing-notes-placeholder = お客様への追加メモ...
billing-invoice-notes-placeholder = 支払い手順または追加メモ...
billing-remove-line-item = 明細行を削除
billing-line-description = 説明
billing-line-quantity = 数量
billing-line-unit-price = 単価
billing-line-total = 行の合計
billing-line-total-amount = 行の合計: {amount}

# -----------------------------------------------------------------------------
# #2328 — loading / empty / error state copy
# -----------------------------------------------------------------------------
products-state-empty-title = まだ製品がありません
products-state-empty-desc = カタログに追加した製品がここに表示され、販売できる状態になります。
products-state-empty-action = 最初の製品を追加
products-state-empty-services-title = まだサービスがありません
products-state-empty-services-desc = 提供するサービスが価格と単位とともにここに表示されます。
products-state-empty-services-action = 最初のサービスを追加
products-state-empty-pricelists-title = まだ価格表がありません
products-state-empty-pricelists-desc = 価格表は製品を1つの通貨と有効期間にまとめます。
products-state-empty-pricelists-action = 価格表を作成
billing-payments-empty-title = まだ支払いが記録されていません
billing-payments-empty-desc = 請求書に対して登録した支払いが、方法と日付とともにここに表示されます。
billing-quotes-empty-title = まだ見積りがありません
billing-quotes-empty-desc = 顧客に見積りを送ると、承諾されるまでここで追跡されます。
billing-inventory-empty-title = まだ在庫品目がありません
billing-inventory-empty-desc = 在庫品と手持数量は、登録するとここに表示されます。
billing-gl-empty-title = まだ勘定科目がありません
billing-gl-empty-desc = すべての仕訳には勘定科目が必要です。登録すると残高試算表と財務諸表を作成できます。
billing-procurement-empty-title = まだ発注がありません
billing-procurement-empty-desc = 仕入先への発注は、入荷するまでここで追跡されます。

billing-invoice-required = アカウントを選択し、明細を1つ以上追加してください。
billing-invoice-saving = 請求書を保存しています...
billing-invoice-save-failed = 請求書を保存できませんでした
billing-invoice-operation-conflict = この請求書は異なる内容ですでに保存されています。編集するにはフォームを開き直してください。
billing-invoice-saved-sending = 請求書を保存しました。送信中...
billing-invoice-saved-send-failed = 請求書は {number} として保存されましたが、送信できませんでした。新しい請求書を保存せずに再送するには「作成して送信」を使用してください。
billing-quote-required = アカウントを選択し、明細を1つ以上追加してください。
billing-quote-saving = 見積もりを保存しています...
billing-quote-save-failed = 見積もりを保存できませんでした

# #3363 — suite audit: explicit empty/denied/unavailable states and mobile recovery.
analytics-tab-product = プロダクト
analytics-tab-operations = 運用
analytics-views-aria = 分析ビュー

# #3511-#3514 contextual handoff and app review panes
billing-balance-title = 請求書残高の確認
billing-review-balance = 残高を確認
billing-balance = 残高
billing-applied = 充当額
billing-payment-history = 支払履歴
billing-payment-filter = 支払を絞り込む
billing-payment-history-empty = この請求書に一致する支払はまだありません。
billing-reversed = 取消済み
billing-reversed-amount = 取消 {amount}
billing-failed = 失敗
billing-allocate-title = 支払を充当
billing-allocate-amount = 充当額
billing-allocate-confirm = 充当を確定
billing-allocate-preview-empty = 金額を入力して結果の残高をプレビューします。
billing-allocate-invalid = 0より大きい金額を入力してください。
billing-allocate-over = 未払残高 {balance} を超えています。確定前に減らしてください。
billing-allocate-preview = 充当後の残高: {balance}（以前 {before}）。
billing-allocate-checking = 最新の請求書を確認中…
billing-allocate-stale = 請求書が変更されました。更新後の残高: {balance}。充当前に更新された残高を確認してください。
billing-reverse-payment = 支払いを取消
billing-reverse-confirm = この支払いを取消して請求書の残高を戻しますか？
billing-reverse-working = 支払いを取消中…
billing-reverse-reason = 請求書残高レビューで取消
billing-reverse-done = 支払いを取消しました。更新された残高を上に表示しています。
billing-reverse-stale = 支払いまたは請求書が変更されました。更新後の残高: {balance}。再試行前に確認してください。
billing-reverse-failed = 取消は記録されませんでした。更新して再試行してください。
billing-allocate-done = 充当を記録しました。更新された残高を上に表示しています。
billing-allocate-failed = 充当は記録されませんでした。更新して再試行してください。
billing-balance-load-failed = 残高を読み込めませんでした。再試行してください。
billing-chat-context = Invoice {number}; status {status}; original {total}; applied {applied}; balance {balance}; {currency}. Use only approved invoice status and field definitions; do not include payment details or customer information.
billing-chat-question = この残高の計算方法を説明してください。

# #4389 — imported bank credits reviewed against invoices
billing-credits-title = インポートされた入金
billing-credit-context = 請求書 {number} · {customer}
billing-credits-intro = 銀行フィードの確定済み入金です。確認するまで何も反映されません。
billing-credits-empty = この請求書に一致する確定済み入金はまだありません。
billing-credits-unavailable = インポートされた入金を読み込めませんでした。残高確認は引き続き利用できます。
billing-credits-account = 口座
billing-credits-booking-date = 計上日
billing-credits-payer-reference = 支払者参照
billing-credits-remaining = 残りの入金額
billing-credits-reasons = 提案理由
billing-credits-review = 確認
billing-credits-selected = 選択済み
billing-credit-reason-label = 判断理由
billing-credit-reason-placeholder = この一致を確認または却下する理由を入力してください。
billing-credit-confirm = 割当を確認
billing-credit-dismiss = 一致を却下
billing-credit-cancel = キャンセル
billing-credit-preview-title = 割当プレビュー
billing-credit-preview-empty = プレビューする入金を選択してください。
billing-credit-preview-loading = プレビューを読み込み中…
billing-credit-preview-new = {amount} {currency} の新規入金: 残高 {before} → {after} ({beforeStatus} → {afterStatus})。
billing-credit-preview-link = 既存の支払 {payment} に紐付けます。新規計上なし: 残高は {balance} ({status}) のままです。
billing-credit-preview-blocked = この入金は現在適用できません。金額、通貨、計上状態、未回収残高を確認してください。
billing-credit-before = 前
billing-credit-after-title = 確認後
billing-credit-amount = 金額
billing-credit-after = 後
billing-credit-confirming = 割当を確認中…
billing-credit-dismissing = 一致を却下中…
billing-credit-confirmed = 割当を確認しました。更新後の残高は上に表示されています。
billing-credit-dismissed = 一致を却下しました。請求書の残高は変わりません。
billing-credit-stale = 請求書または入金が変更されました。更新後の残高を確認して再度判断してください。
billing-credit-failed = 判断を記録できませんでした。更新して再試行してください。
billing-credit-masked-account = マスクされた口座
billing-credit-receipts-title = 紐付けられた受領
billing-credit-receipts-empty = この請求書に紐付けられたインポート入金はまだありません。
billing-credit-receipt-link = 既存の支払 {payment} に紐付け
billing-credit-receipt-new = 支払 {payment} を記録
billing-credit-receipt-reviewer = {reviewer} が {time} に確認
billing-credit-receipt-dismissed-by = {reviewer} が {time} に却下
billing-credit-discrepancy-title = 銀行訂正の確認が必要です
billing-credit-discrepancy-detail = ソースが変更されました ({reason})。元の割当は保持されます。
billing-credit-discrepancy-accept = 訂正を受け入れる
billing-credit-discrepancy-reject = 割当を保持
billing-credit-discrepancy-resolved = 訂正の判断を記録しました。
billing-credit-reason-amount-reference = 金額が一致し、参照がこの請求書を指しています。
billing-credit-reason-existing-payment = 既存の支払がこの入金を既に参照しています。
billing-credit-reason-exact-amount = この金額の確定済み入金はこれだけです。
billing-credit-reason-ambiguous = 別の入金と同じ金額です。慎重に選択してください。
billing-credit-reason-payer-reference = 支払者参照も一致しています。
billing-credit-reason-other = 金額と計上証跡による一致です。
billing-receipt-trace-title = 入金トレース
billing-receipt-received = 受領額
billing-receipt-applied = 充当額
billing-receipt-outstanding = 未回収額
billing-receipt-unresolved = 未解決額
billing-receipt-reversed = 取消額
billing-receipt-erp-unposted = ERP未計上（対応するマッピングなし）
billing-receipt-erp-posted = ERP計上済み
billing-receipt-erp-projection = ERPプロジェクション
billing-receipt-trace-empty = 入金トレースイベントはまだありません
billing-receipt-event-time = イベント日時
billing-receipt-event = イベント
billing-receipt-source = ソース
billing-receipt-actor = 実行者
billing-receipt-amount = 金額
billing-receipt-before-after = 変更前 → 変更後
billing-receipt-reason = 理由
billing-receipt-summary = 入金概要
billing-receipt-trace-failed = 入金トレースを読み込めませんでした。
billing-receipt-source-bank = 銀行入金の確認
billing-receipt-source-manual = 手動支払い
billing-receipt-audit-badge = 監査
billing-receipt-summary-empty = 確認済みの入金はまだありません
products-compare-title = 価格表を比較
products-compare-action = 価格を比較
products-compare-date = 価格日
products-compare-list-a = 価格表A
products-compare-list-b = 価格表B
products-compare-lists-failed = 価格表を読み込めませんでした。基本価格は引き続き利用できます。再試行して価格表を読み込んでください。
products-compare-lists-retry = 再試行
products-compare-override = 基本価格を上書き
products-compare-apply = 上書きを適用
products-compare-confirm = 上書きを確定
products-compare-preview = 基本 {base} → 上書き {next}（{difference}）。
products-compare-preview-empty = 上書き額を入力して保存前の差額をプレビューします。
products-compare-difference = 差額: {amount}
products-compare-overlap = これらの価格表は {start} から {end} まで重複しています。
products-compare-inactive = 非アクティブ
products-compare-inactive-note = 選択した日付で有効でない価格表があります。日付または表を変更してください。
products-compare-invalid-period = 選択した価格表はこの日付で有効ではありません。別の日付または表を選んでください。
products-compare-invalid-price = 有効な上書き価格を入力してください。
products-compare-saving = 上書きを保存中…
products-compare-saved = 新しい基本価格を保存しました。カタログに更新価格が表示されます。
products-compare-save-failed = 上書きは保存されませんでした。編集内容は残っています。
products-compare-confirm-preview = プレビューのみ: {price}。もう一度クリックすると基本価格として保存します。
products-compare-base = 基本価格
products-compare-source-base = 基本価格
products-compare-source-inactive = この日付では無効
products-compare-source-list = {name}（{discount}% オフ）
products-compare-source-list-flat = {name}（基本）
products-compare-source-currency = この通貨では利用できません
products-compare-unavailable = 利用不可
products-compare-currency-note = {name} は {listCurrency} 建てです。この製品は {productCurrency} 建てのため、換算は行われません。
products-compare-unavailable-note = {name} はこの製品に適用できません。別の価格表または基本価格を選択してください。
products-compare-selection-unavailable = 選択した価格表はこの製品では利用できません。別の価格表または基本価格を選択してください。
products-compare-no-end = 終了なし
products-compare-no-start = 開始時
products-chat-context = Product {name}; base {base}; currency {currency}; unit {unit}. Compare list {listA} and {listB} on {date}. Use only the displayed base price, list rules and effective range; do not include costs or unrelated records.
products-chat-question = この品目と価格表の実効価格ルールを説明してください。

products-service-saved = サービスを保存しました
products-service-save-failed = サービスを保存できませんでした
products-service-recurring-note = 定期サービスはカタログにのみ保存され、サブスクリプション請求は予定されません。
products-rate-hourly-suffix = /時間
products-toast-generic = 問題が発生しました
products-error-request = リクエストに失敗しました
products-error-network = ネットワークエラーです。接続を確認してください。
products-error-request-status = リクエストに失敗しました ({status})
products-error-network-retry = ネットワークエラーです。もう一度お試しください。
products-form-load-failed = 商品フォームを読み込めませんでした
