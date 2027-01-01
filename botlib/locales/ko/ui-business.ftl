# =============================================================================
# General Bots — ko — Billing, products and tickets
#
# Split from ui.ftl (#2087). English is the source of truth: author keys in
# botlib/locales/en/ and never define the same key in two files.
# =============================================================================

# -----------------------------------------------------------------------------
# Analytics (additional UI keys)
# -----------------------------------------------------------------------------
analytics-dashboard-title = 분석 대시보드
analytics-last-hour = 지난 시간
analytics-last-6h = 지난 6시간
analytics-last-24h = 지난 24시간
analytics-last-7d = 지난 7일
analytics-last-30d = 지난 30일

# =============================================================================
# Billing
# =============================================================================
# -----------------------------------------------------------------------------
# Billing Navigation & General
# -----------------------------------------------------------------------------
billing-title = 청구
billing-invoices = 송장
billing-payments = 결제
billing-quotes = 인용문
billing-dashboard = 대시보드

# -----------------------------------------------------------------------------
# Billing Entities
# -----------------------------------------------------------------------------
billing-invoice = 송장
billing-invoice-desc = 고객에게 청구
billing-payment = 결제
billing-payment-desc = 결제 완료
billing-quote = 견적
billing-quote-desc = 가격 견적

# -----------------------------------------------------------------------------
# Billing Status
# -----------------------------------------------------------------------------
billing-due-date = 만기일
billing-overdue = 연체
billing-paid = 유료
billing-pending = 보류 중
billing-draft = 초안
billing-sent = 보냄
billing-partial = 부분
billing-cancelled = 취소됨

# -----------------------------------------------------------------------------
# Billing Actions
# -----------------------------------------------------------------------------
billing-new-invoice = 새 송장
billing-new-quote = 새로운 견적
billing-new-payment = 새로운 결제
billing-send-invoice = 송장 보내기
billing-record-payment = 기록 지불
billing-mark-paid = 유료로 표시
billing-void = 공허

# -----------------------------------------------------------------------------
# Billing Fields
# -----------------------------------------------------------------------------
billing-amount = 금액
billing-tax = 세금
billing-subtotal = 소계
billing-total = 합계
billing-discount = 할인
billing-line-items = 광고 항목
billing-add-item = 항목 추가
billing-remove-item = 항목 제거
billing-customer = 고객
billing-issue-date = 발행일
billing-payment-terms = 지불 조건
billing-notes = 메모
billing-invoice-number = 송장 번호
billing-quote-number = 견적 번호

# -----------------------------------------------------------------------------
# Billing Reports
# -----------------------------------------------------------------------------
billing-revenue = 수익
billing-outstanding = 뛰어난
billing-this-month = 이번 달
billing-last-month = 지난달
billing-total-paid = 총 지불액
billing-total-overdue = 총 연체
billing-subtitle = 송장, 결제 및 견적
billing-revenue-month = 이번 달 수익
billing-total-revenue = 총 수익
billing-paid-month = 이번 달에 지급됨

# -----------------------------------------------------------------------------
# Billing Empty States
# -----------------------------------------------------------------------------
billing-no-invoices = 인보이스를 찾을 수 없습니다.
billing-no-payments = 결제를 찾을 수 없습니다.
billing-no-quotes = 견적을 찾을 수 없습니다.

# =============================================================================
# Products
# =============================================================================
# -----------------------------------------------------------------------------
# Products Navigation & General
# -----------------------------------------------------------------------------
products-title = 제품
products-catalog = 카탈로그
products-services = 서비스
products-price-lists = 가격표
products-inventory = 인벤토리

# -----------------------------------------------------------------------------
# Products Entities
# -----------------------------------------------------------------------------
products-product = 제품
products-product-desc = 실제 또는 디지털 제품
products-service = 서비스
products-service-desc = 서비스 제공
products-price-list = 가격표
products-price-list-desc = 가격 책정 계층

# -----------------------------------------------------------------------------
# Products Actions
# -----------------------------------------------------------------------------
products-new-product = 신제품
products-new-service = 새로운 서비스
products-new-price-list = 새로운 가격표
products-new-pricelist = 새로운 가격표
products-edit-product = 제품 편집
products-duplicate = 중복

# -----------------------------------------------------------------------------
# Products Fields
# -----------------------------------------------------------------------------
products-sku = SKU
products-category = 카테고리
products-price = 가격
products-unit = 단위
products-stock = 주식
products-cost = 비용
products-margin = 여백
products-barcode = 바코드

# -----------------------------------------------------------------------------
# Products Status
# -----------------------------------------------------------------------------
products-in-stock = 재고 있음
products-out-of-stock = 품절
products-low-stock = 재고 부족
products-active = 활성
products-inactive = 비활성
products-featured = 추천
products-archived = 보관됨

# -----------------------------------------------------------------------------
# Products Stats & Metrics
# -----------------------------------------------------------------------------
products-subtitle = 제품, 서비스, 가격 관리
products-items = 제품
products-pricelists = 가격표
products-total-products = 총 제품
products-total-services = 종합 서비스

# -----------------------------------------------------------------------------
# Products Empty States
# -----------------------------------------------------------------------------
products-no-products = 제품을 찾을 수 없습니다
products-no-services = 서비스를 찾을 수 없습니다.
products-no-price-lists = 가격표를 찾을 수 없습니다.

# =============================================================================
# Tickets (Support Cases)
# =============================================================================
# -----------------------------------------------------------------------------
# Tickets Navigation & General
# -----------------------------------------------------------------------------
tickets-title = 티켓
tickets-cases = 사례
tickets-open = 열기
tickets-closed = 휴무
tickets-all = 모든 티켓
tickets-my-tickets = 내 티켓

# -----------------------------------------------------------------------------
# Tickets Entities
# -----------------------------------------------------------------------------
tickets-case = 케이스
tickets-case-desc = 지원 티켓
tickets-resolution = 해상도
tickets-resolution-desc = AI가 제안하는 솔루션

# -----------------------------------------------------------------------------
# Tickets Priority
# -----------------------------------------------------------------------------
tickets-priority = 우선순위
tickets-priority-low = 낮음
tickets-priority-medium = 중간
tickets-priority-high = 높음
tickets-priority-urgent = 긴급

# -----------------------------------------------------------------------------
# Tickets Status
# -----------------------------------------------------------------------------
tickets-status = 상태
tickets-status-new = 새로운
tickets-status-open = 열기
tickets-status-pending = 보류 중
tickets-status-resolved = 해결됨
tickets-status-closed = 휴무
tickets-status-on-hold = 보류 중

# -----------------------------------------------------------------------------
# Tickets Actions
# -----------------------------------------------------------------------------
tickets-new-ticket = 신규 티켓
tickets-assign = 할당
tickets-reassign = 재할당
tickets-escalate = 에스컬레이션
tickets-resolve = 해결
tickets-reopen = 재개설
tickets-close = 닫기
tickets-merge = 병합

# -----------------------------------------------------------------------------
# Tickets Fields
# -----------------------------------------------------------------------------
tickets-subject = 주제
tickets-description = 설명
tickets-category = 카테고리
tickets-assigned = 할당 대상
tickets-unassigned = 할당되지 않음
tickets-created = 생성됨
tickets-updated = 업데이트됨
tickets-response-time = 응답 시간
tickets-resolution-time = 해결 시간
tickets-customer = 고객
tickets-internal-notes = 내부 메모
tickets-attachments = 첨부파일

# -----------------------------------------------------------------------------
# Tickets AI Features
# -----------------------------------------------------------------------------
tickets-ai-suggestion = AI 제안
tickets-apply-suggestion = 제안 적용
tickets-ai-summary = AI 요약
tickets-similar-tickets = 유사한 티켓
tickets-suggested-articles = 추천 기사

# -----------------------------------------------------------------------------
# Tickets Empty States
# -----------------------------------------------------------------------------
tickets-no-tickets = 티켓을 찾을 수 없습니다
tickets-no-open = 오픈 티켓 없음
tickets-no-closed = 마감된 티켓 없음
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
products-create-admin-required = 관리자만 제품, 서비스, 가격표 및 카테고리를 추가할 수 있습니다.
products-new = New Product
products-pricelist-create = Create Price List
products-pricelist-currency = Currency
products-pricelist-description = Description
products-pricelist-markup = Default Markup %
products-pricelist-discount = 할인 %
products-pricelist-saved = 가격표가 저장되었습니다
products-pricelist-save-failed = 가격표를 저장하지 못했습니다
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
products-update = 제품 업데이트
products-updated-success = 제품이 업데이트되었습니다
products-update-failed = 제품을 업데이트할 수 없습니다
products-created-success = 제품이 생성되었습니다
products-create-failed = 제품을 저장할 수 없습니다
products-stock-quantity = 재고 수량
products-low-stock-threshold = 재고 부족 임계값
products-tax-rate = 세율 (%)

# semantic i18n key (#2542)
billing-placeholder-invoice-amount = ₩0
billing-placeholder-amount = 0.00
billing-placeholder-reference = 거래 ID, 수표 번호 등
billing-placeholder-payment-notes = 추가 결제 메모...
products-placeholder-service-name = 예: 기술 컨설팅
products-placeholder-service-description = 서비스 내용을 설명하세요...
products-placeholder-price = 0.00
products-placeholder-trial-days = 0
products-placeholder-min-hours = 1
products-placeholder-max-hours = 40
products-placeholder-pricelist-name = 예: 표준 가격표 2026
products-placeholder-pricelist-description = 가격표 설명...
products-placeholder-markup = 0.00
products-placeholder-product-name = 제품 이름 입력
products-placeholder-sku = PRD-001
products-placeholder-product-description = 제품 설명...
products-placeholder-cost = 0.00
# semantic i18n key (#2542)
billing-notes-placeholder = 고객을 위한 추가 메모...
billing-invoice-notes-placeholder = 결제 안내 또는 추가 메모...
billing-remove-line-item = 항목 삭제
billing-line-description = 설명
billing-line-quantity = 수량
billing-line-unit-price = 단가
billing-line-total = 행 합계
billing-line-total-amount = 행 합계: {amount}

# -----------------------------------------------------------------------------
# #2328 — loading / empty / error state copy
# -----------------------------------------------------------------------------
products-state-empty-title = 아직 제품이 없습니다
products-state-empty-desc = 카탈로그에 추가한 제품이 여기에 표시되어 바로 판매할 수 있습니다.
products-state-empty-action = 첫 제품 추가
products-state-empty-services-title = 아직 서비스가 없습니다
products-state-empty-services-desc = 제공하는 서비스가 가격과 단위와 함께 여기에 표시됩니다.
products-state-empty-services-action = 첫 서비스 추가
products-state-empty-pricelists-title = 아직 가격표가 없습니다
products-state-empty-pricelists-desc = 가격표는 제품을 하나의 통화와 유효 기간으로 묶습니다.
products-state-empty-pricelists-action = 가격표 만들기
billing-payments-empty-title = 아직 기록된 결제가 없습니다
billing-payments-empty-desc = 청구서에 등록한 결제가 방법 및 날짜와 함께 여기에 표시됩니다.
billing-quotes-empty-title = 아직 견적이 없습니다
billing-quotes-empty-desc = 고객에게 견적을 보내면 승인될 때까지 여기에서 추적됩니다.
billing-inventory-empty-title = 아직 재고 품목이 없습니다
billing-inventory-empty-desc = 재고 품목과 보유 수량은 등록하면 여기에 표시됩니다.
billing-gl-empty-title = 아직 계정과목이 없습니다
billing-gl-empty-desc = 모든 전표에는 계정과목이 필요합니다. 등록하면 시산표와 재무제표를 만들 수 있습니다.
billing-procurement-empty-title = 아직 구매 주문이 없습니다
billing-procurement-empty-desc = 공급업체에 발주한 주문은 입고될 때까지 여기에서 추적됩니다.

billing-invoice-required = 계정을 선택하고 항목을 하나 이상 추가하세요.
billing-invoice-saving = 청구서 저장 중...
billing-invoice-save-failed = 청구서를 저장하지 못했습니다
billing-invoice-operation-conflict = 이 청구서는 다른 값으로 이미 저장되었습니다. 수정하려면 양식을 다시 여세요.
billing-invoice-saved-sending = 청구서가 저장되었습니다. 전송 중...
billing-invoice-saved-send-failed = 청구서가 {number}(으)로 저장되었지만 전송하지 못했습니다. 새 청구서를 저장하지 않고 다시 보내려면 만들기 및 전송을 사용하세요.
billing-quote-required = 계정을 선택하고 항목을 하나 이상 추가하세요.
billing-quote-saving = 견적을 저장하는 중...
billing-quote-save-failed = 견적을 저장하지 못했습니다

# #3363 — suite audit: explicit empty/denied/unavailable states and mobile recovery.
analytics-tab-product = 제품
analytics-tab-operations = 운영
analytics-views-aria = 분석 보기

# #3511-#3514 contextual handoff and app review panes
billing-balance-title = 청구서 잔액 검토
billing-review-balance = 잔액 검토
billing-balance = 잔액
billing-applied = 적용액
billing-payment-history = 결제 내역
billing-payment-filter = 결제 필터
billing-payment-history-empty = 이 청구서에 해당하는 결제가 아직 없습니다.
billing-reversed = 취소됨
billing-reversed-amount = 취소 {amount}
billing-failed = 실패
billing-allocate-title = 결제 할당
billing-allocate-amount = 할당할 금액
billing-allocate-confirm = 할당 확인
billing-allocate-preview-empty = 금액을 입력하면 결과 잔액을 미리 볼 수 있습니다.
billing-allocate-invalid = 0보다 큰 금액을 입력하세요.
billing-allocate-over = 미결 잔액 {balance}를 초과합니다. 확인 전에 줄이세요.
billing-allocate-preview = 할당 후 잔액: {balance} (이전 {before}).
billing-allocate-checking = 최신 청구서 확인 중…
billing-allocate-stale = 청구서가 변경되었습니다. 갱신된 잔액: {balance}. 할당 전에 갱신된 잔액을 검토하세요.
billing-reverse-payment = 결제 취소
billing-reverse-confirm = 이 결제를 취소하고 청구서 잔액을 복원할까요?
billing-reverse-working = 결제 취소 중…
billing-reverse-reason = 청구서 잔액 검토에서 취소됨
billing-reverse-done = 결제가 취소되었습니다. 갱신된 잔액은 위에 표시됩니다.
billing-reverse-stale = 결제 또는 청구서가 변경되었습니다. 갱신된 잔액: {balance}. 다시 시도하기 전에 검토하세요.
billing-reverse-failed = 취소가 기록되지 않았습니다. 새로고침 후 다시 시도하세요.
billing-allocate-done = 할당이 기록되었습니다. 업데이트된 잔액은 위에 표시됩니다.
billing-allocate-failed = 할당이 기록되지 않았습니다. 새로 고친 후 다시 시도하세요.
billing-balance-load-failed = 잔액을 불러오지 못했습니다. 다시 시도하세요.
billing-chat-context = Invoice {number}; status {status}; original {total}; applied {applied}; balance {balance}; {currency}. Use only approved invoice status and field definitions; do not include payment details or customer information.
billing-chat-question = 이 잔액이 어떻게 계산되는지 설명하세요.

# #4389 — imported bank credits reviewed against invoices
billing-credits-title = 가져온 입금
billing-credit-context = 청구서 {number} · {customer}
billing-credits-intro = 은행 피드의 전기된 입금입니다. 확인하기 전에는 아무것도 반영되지 않습니다.
billing-credits-empty = 이 청구서와 일치하는 전기된 입금이 아직 없습니다.
billing-credits-unavailable = 가져온 입금을 불러올 수 없습니다. 잔액 검토는 계속 사용할 수 있습니다.
billing-credits-account = 계좌
billing-credits-booking-date = 전기일
billing-credits-payer-reference = 지불인 참조
billing-credits-remaining = 남은 입금액
billing-credits-reasons = 제안 이유
billing-credits-review = 검토
billing-credits-selected = 선택됨
billing-credit-reason-label = 결정 이유
billing-credit-reason-placeholder = 이 일치를 확인하거나 제외하는 이유는 무엇인가요?
billing-credit-confirm = 배분 확인
billing-credit-dismiss = 일치 제외
billing-credit-cancel = 취소
billing-credit-preview-title = 배분 미리보기
billing-credit-preview-empty = 미리보려면 입금을 선택하세요.
billing-credit-preview-loading = 미리보기 불러오는 중…
billing-credit-preview-new = {amount} {currency} 새 결제: 잔액 {before} → {after} ({beforeStatus} → {afterStatus}).
billing-credit-preview-link = 기존 결제 {payment}에 연결됩니다. 새 전기 없음: 잔액은 {balance} ({status})로 유지됩니다.
billing-credit-preview-blocked = 지금은 이 입금을 적용할 수 없습니다. 금액, 통화, 전기 상태 또는 미결 잔액을 확인하세요.
billing-credit-before = 전
billing-credit-after-title = 확인 후
billing-credit-amount = 금액
billing-credit-after = 후
billing-credit-confirming = 배분 확인 중…
billing-credit-dismissing = 일치 제외 중…
billing-credit-confirmed = 배분이 확인되었습니다. 갱신된 잔액이 위에 표시됩니다.
billing-credit-dismissed = 일치가 제외되었습니다. 청구서 잔액은 변경되지 않았습니다.
billing-credit-stale = 청구서 또는 입금이 변경되었습니다. 갱신된 잔액을 검토하고 다시 결정하세요.
billing-credit-failed = 결정이 기록되지 않았습니다. 새로고침 후 다시 시도하세요.
billing-credit-masked-account = 마스킹된 계좌
billing-credit-receipts-title = 연결된 영수증
billing-credit-receipts-empty = 이 청구서에 연결된 가져온 입금이 아직 없습니다.
billing-credit-receipt-link = 기존 결제 {payment}에 연결됨
billing-credit-receipt-new = 결제 {payment} 기록됨
billing-credit-receipt-reviewer = {reviewer}님이 {time}에 확인
billing-credit-receipt-dismissed-by = {reviewer}님이 {time}에 제외
billing-credit-discrepancy-title = 은행 정정 검토 필요
billing-credit-discrepancy-detail = 원본이 변경되었습니다 ({reason}). 기존 배분은 유지됩니다.
billing-credit-discrepancy-accept = 정정 수락
billing-credit-discrepancy-reject = 배분 유지
billing-credit-discrepancy-resolved = 정정 결정이 기록되었습니다.
billing-credit-reason-amount-reference = 금액이 일치하고 참조가 이 청구서를 가리킵니다.
billing-credit-reason-existing-payment = 기존 결제가 이미 이 입금을 참조합니다.
billing-credit-reason-exact-amount = 이 금액의 전기된 입금은 이것뿐입니다.
billing-credit-reason-ambiguous = 다른 입금과 금액이 같습니다. 신중하게 선택하세요.
billing-credit-reason-payer-reference = 지불인 참조도 일치합니다.
billing-credit-reason-other = 금액과 전기 증빙으로 일치했습니다.
billing-receipt-trace-title = 입금 추적
billing-receipt-received = 수령됨
billing-receipt-applied = 적용됨
billing-receipt-outstanding = 미결제
billing-receipt-unresolved = 미해결
billing-receipt-reversed = 취소됨
billing-receipt-erp-unposted = ERP 미전기(지원되는 매핑 없음)
billing-receipt-erp-posted = ERP 전기됨
billing-receipt-erp-projection = ERP 투영
billing-receipt-trace-empty = 아직 입금 추적 이벤트가 없습니다
billing-receipt-event-time = 이벤트 시간
billing-receipt-event = 이벤트
billing-receipt-source = 출처
billing-receipt-actor = 처리자
billing-receipt-amount = 금액
billing-receipt-before-after = 변경 전 → 변경 후
billing-receipt-reason = 사유
billing-receipt-summary = 입금 요약
billing-receipt-trace-failed = 입금 추적을 불러올 수 없습니다.
billing-receipt-source-bank = 은행 입금 검토
billing-receipt-source-manual = 수동 결제
billing-receipt-audit-badge = 감사
billing-receipt-summary-empty = 아직 확인된 입금이 없습니다
products-compare-title = 가격표 비교
products-compare-action = 가격 비교
products-compare-date = 가격 날짜
products-compare-list-a = 가격표 A
products-compare-list-b = 가격표 B
products-compare-lists-failed = 가격 목록을 불러오지 못했습니다. 기본 가격은 계속 사용할 수 있습니다. 다시 시도하여 목록을 불러오세요.
products-compare-lists-retry = 다시 시도
products-compare-override = 기본 가격 재정의
products-compare-apply = 재정의 적용
products-compare-confirm = 재정의 확인
products-compare-preview = 기본 {base} → 재정의 {next} ({difference}).
products-compare-preview-empty = 저장 전 차이를 미리 보려면 재정의 가격을 입력하세요.
products-compare-difference = 차이: {amount}
products-compare-overlap = 이 가격표는 {start}부터 {end}까지 겹칩니다.
products-compare-inactive = 비활성
products-compare-inactive-note = 선택한 날짜에 활성화되지 않은 가격표가 있습니다. 날짜나 가격표를 변경하세요.
products-compare-invalid-period = 선택한 가격표는 이 날짜에 활성화되지 않습니다. 다른 날짜나 가격표를 선택하세요.
products-compare-invalid-price = 유효한 재정의 가격을 입력하세요.
products-compare-saving = 재정의 저장 중…
products-compare-saved = 새 기본 가격이 저장되었습니다. 카탈로그에 업데이트된 가격이 표시됩니다.
products-compare-save-failed = 재정의가 저장되지 않았습니다. 편집 내용은 그대로 있습니다.
products-compare-confirm-preview = 미리보기만: {price}. 다시 클릭하면 기본 가격으로 저장합니다.
products-compare-base = 기본 가격
products-compare-source-base = 기본 가격
products-compare-source-inactive = 이 날짜에 비활성
products-compare-source-list = {name} ({discount}% 할인)
products-compare-source-list-flat = {name} (기본)
products-compare-source-currency = 이 통화에서는 사용할 수 없습니다
products-compare-unavailable = 사용 불가
products-compare-currency-note = {name}은(는) {listCurrency} 기준입니다. 이 제품은 {productCurrency} 기준이므로 변환하지 않습니다.
products-compare-unavailable-note = {name}은(는) 이 제품에 적용할 수 없습니다. 다른 가격표나 기본 가격을 선택하세요.
products-compare-selection-unavailable = 선택한 가격표는 이 제품에 더 이상 사용할 수 없습니다. 다른 가격표나 기본 가격을 선택하세요.
products-compare-no-end = 종료 없음
products-compare-no-start = 시작
products-chat-context = Product {name}; base {base}; currency {currency}; unit {unit}. Compare list {listA} and {listB} on {date}. Use only the displayed base price, list rules and effective range; do not include costs or unrelated records.
products-chat-question = 이 항목과 가격표의 실효 가격 규칙을 설명하세요.

products-service-saved = 서비스가 저장되었습니다
products-service-save-failed = 서비스를 저장할 수 없습니다
products-service-recurring-note = 반복 서비스는 카탈로그에만 저장되며 구독 청구는 예약되지 않습니다.
products-rate-hourly-suffix = /시간
products-toast-generic = 문제가 발생했습니다
products-error-request = 요청에 실패했습니다
products-error-network = 네트워크 오류입니다. 연결을 확인하세요.
products-error-request-status = 요청에 실패했습니다 ({status})
products-error-network-retry = 네트워크 오류입니다. 다시 시도하세요.
products-form-load-failed = 제품 양식을 불러올 수 없습니다
