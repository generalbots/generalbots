# Transactional email text (#2094). Subject and body only; MIME and envelope stay untouched.

email-greeting = { $name } 님께
email-signoff = 감사합니다.
email-team = General Bots 팀
email-welcome-subject = General Bots Cloud에 오신 것을 환영합니다 — { $plan } 플랜
email-welcome-body = General Bots Cloud에 오신 것을 환영합니다! { $plan } 플랜이 활성화되었습니다. { $url } 에서 봇을 만들고 워크스페이스를 관리할 수 있습니다.
email-invoice-subject = 청구서 #{ $invoice } — General Bots Cloud
email-invoice-body = 새 청구서가 발행되었습니다. 청구서: { $invoice }. 금액: { $amount } { $currency }. 자세한 내용은 { $url } 에서 확인하세요.
email-payment-success-subject = 결제가 확인되었습니다 — General Bots Cloud
email-payment-success-body = { $amount } { $currency } 결제가 확인되었습니다. 플랜: { $plan }. 구독해 주셔서 감사합니다!
email-subscription-activated-subject = 구독이 활성화되었습니다 — General Bots Cloud
email-subscription-activated-body = { $plan } 구독이 활성화되었습니다. { $url } 에서 관리할 수 있습니다.
email-recurring-charge-subject = 정기 결제 — 청구서 #{ $invoice }
email-recurring-charge-body = 정기 구독이 청구되었습니다. 청구서: { $invoice }. 금액: { $amount } { $currency }. 자세한 내용은 { $url } 에서 확인하세요.
email-payment-failed-subject = 결제 실패 — 조치가 필요합니다
email-payment-failed-body = { $amount } { $currency } 결제에 실패했습니다. 청구서: { $invoice }. { $url } 에서 결제 수단을 업데이트해 주세요.
email-subscription-cancelled-subject = 구독이 취소되었습니다 — General Bots Cloud
email-subscription-cancelled-body = { $plan } 구독이 취소되었습니다. 다시 활성화하려면 { $url } 을(를) 방문하세요.
email-grace-warning-subject = 결제 연체 — 서비스 정지 예정 안내
email-grace-warning-body = 결제가 연체되었습니다. { $days } 일 후 서비스가 정지됩니다. 즉시 { $url } 에서 결제 수단을 업데이트해 주세요.
email-invitation-subject = { $org } 초대
email-invitation-body = { $org } 에 참여하도록 초대되었습니다. { $url } 에서 초대를 수락하세요. 이 초대는 { $expires } 에 만료됩니다.
email-quota-limit-reached = { $metric } 할당량 한도에 도달했습니다.
email-quota-threshold = { $metric } 할당량의 { $current }%를 사용했습니다(임계값: { $threshold }%).
email-metric-messages = 메시지
email-metric-storage = 스토리지
email-metric-api-calls = API 호출
email-metric-bots = 봇
email-metric-users = 사용자
email-metric-kb-documents = 지식 베이스 문서
email-metric-apps = 앱
email-metric-emails-per-day = 일일 이메일
email-metric-builds-per-day = 일일 빌드
email-metric-uploads-per-hour = 시간당 업로드

# Sharing and mention notifications (#2094)
email-share-subject = { $sender } 님이 "{ $file }" 파일을 공유했습니다
email-share-download = { $file } 다운로드
email-share-link-expires = 이 링크는 { $date } 에 만료됩니다. 언제든지 취소할 수 있습니다.
email-share-link-no-expiry = 이 링크는 만료되지 않습니다. 언제든지 취소할 수 있습니다.
email-mention-subject = { $author } 님이 댓글에서 회원님을 언급했습니다
email-mention-body = { $author } 님이 { $resource_type } ({ $resource_id }) 에서 회원님을 언급했습니다. "{ $preview }" 앱을 열어 확인하고 답변하세요.

# semantic i18n key (#2542)
mail-new-message = 새 메시지

# semantic i18n key (#2542)
mail-cc-bcc = 참조/숨은참조

# semantic i18n key (#2542)
mail-subject-label = 제목:

# semantic i18n key (#2542)
mail-track-opens = 열람 추적

# semantic i18n key (#2542)
mail-request-read-receipt = 읽음 확인 요청

# semantic i18n key (#2542)
mail-priority-normal = 보통 우선순위

# semantic i18n key (#2542)
mail-priority-high = 높은 우선순위

# semantic i18n key (#2542)
mail-priority-low = 낮은 우선순위

# semantic i18n key (#2542)
mail-dialog-templates-title = 이메일 템플릿

# semantic i18n key (#2542)
mail-dialog-new-template = + 새 템플릿

# semantic i18n key (#2542)
mail-dialog-signatures-title = 이메일 서명

# semantic i18n key (#2542)
mail-dialog-new-signature = + 새 서명

# semantic i18n key (#2542)
mail-dialog-rules-title = 이메일 규칙

# semantic i18n key (#2542)
mail-dialog-new-rule = + 새 규칙

# semantic i18n key (#2542)
mail-dialog-automatic-replies-title = 자동 회신

# semantic i18n key (#2542)
mail-dialog-send-automatic-replies = 자동 회신 보내기

# semantic i18n key (#2542)
mail-dialog-start-date = 시작 날짜

# semantic i18n key (#2542)
mail-dialog-end-date = 종료 날짜

# semantic i18n key (#2542)
mail-dialog-reply-only-org = 조직 내 사용자에게만 보내기

# semantic i18n key (#2542)
mail-dialog-add-account-title = 이메일 계정 추가

# semantic i18n key (#2542)
mail-dialog-account-name = 계정 이름

# semantic i18n key (#2542)
mail-dialog-imap-server = IMAP 서버

# semantic i18n key (#2542)
mail-dialog-imap-port = IMAP 포트

# semantic i18n key (#2542)
mail-dialog-smtp-server = SMTP 서버

# semantic i18n key (#2542)
mail-dialog-smtp-port = SMTP 포트

# semantic i18n key (#2542)
mail-dialog-use-ssl-tls = SSL/TLS 사용

# semantic i18n key (#2542)
mail-dialog-add-account-action = 계정 추가

# semantic i18n key (#2542)
mail-dialog-schedule-send-title = 전송 예약

# semantic i18n key (#2542)
mail-dialog-schedule-action = 예약

# semantic i18n key (#2542)
mail-manage-labels-title = 라벨 관리

# semantic i18n key (#2542)
mail-label-name = 라벨 이름

# semantic i18n key (#2542)
mail-label-color = 색상

# semantic i18n key (#2542)
mail-new-signature-title = 새 이메일 서명

# semantic i18n key (#2542)
mail-signature-name = 서명 이름

# semantic i18n key (#2542)
mail-html-content = HTML 콘텐츠

# semantic i18n key (#2542)
mail-new-rule-title = 새 이메일 규칙

# semantic i18n key (#2542)
mail-rule-name = 규칙 이름

# semantic i18n key (#2542)
mail-condition-sender-contains = 조건(보낸 사람 포함)

# semantic i18n key (#2542)
mail-action-star = 별표 표시

# semantic i18n key (#2542)
mail-new-template-title = 새 이메일 템플릿

# semantic i18n key (#2542)
mail-template-name = 템플릿 이름

# semantic i18n key (#2542)
mail-body-html = 본문 HTML

# semantic i18n key (#2542)
mail-placeholder-label-name = 예: 업무
mail-placeholder-signature-name = 예: 업무용 서명
mail-placeholder-signature-content = 감사합니다.<br><b>이름</b>

# semantic i18n key (#2542)
mail-placeholder-rule-name = 예: 뉴스레터 보관
mail-placeholder-rule-condition = 예: newsletter
mail-placeholder-template-name = 예: 환영 이메일
mail-placeholder-template-subject = 기본 환영 제목
mail-placeholder-template-body = 안녕하세요 {{name}}님, 플랫폼에 오신 것을 환영합니다!
mail-placeholder-autoreply-subject = 회신 제목
mail-placeholder-autoreply-message = 자동 회신 메시지...

# semantic i18n key (#2542)
mail-placeholder-search-emails = 이메일 검색...
mail-placeholder-recipients = 받는 사람
mail-placeholder-carbon-copy = 참조
mail-placeholder-blind-carbon-copy = 숨은 참조
mail-placeholder-subject = 제목
mail-placeholder-compose-message = 메시지를 작성하세요...
mail-placeholder-account-name = 업무, 개인 등

# semantic i18n key (#2542)
mail-placeholder-imap-server = imap.example.com
mail-placeholder-smtp-server = smtp.example.com
mail-placeholder-username-or-email = 사용자 이름 또는 이메일
mail-placeholder-password = ••••••••

# -----------------------------------------------------------------------------
# #2328 — loading / empty / error state copy
# -----------------------------------------------------------------------------
mail-state-empty-title = 이 폴더는 비어 있습니다
mail-state-empty-desc = 새 메시지가 여기에 도착합니다. 대화를 시작해야 한다면 직접 작성하세요.
mail-state-empty-action = 메시지 작성
mail-state-loading = 이메일을 불러오는 중…
mail-templates-empty-title = 아직 템플릿이 없습니다
mail-templates-empty-desc = 템플릿은 자주 보내는 제목과 본문을 저장해 다시 입력할 필요가 없습니다.
mail-templates-empty-action = 템플릿 만들기
mail-signatures-empty-title = 아직 서명이 없습니다
mail-signatures-empty-desc = 서명은 보내는 메시지에 추가됩니다. 이름, 직함, 연락처를 한 번만 입력하세요.
mail-signatures-empty-action = 서명 만들기
mail-rules-empty-title = 아직 규칙이 없습니다
mail-rules-empty-desc = 규칙은 수신 메일을 자동으로 분류, 별표, 삭제합니다. 예를 들어 특정 발신자의 모든 메일입니다.
mail-rules-empty-action = 규칙 만들기

mail-recipient-suggestions = Recipient suggestions

# Compose attachment action (#3100)
mail-remove-attachment = 첨부파일 삭제

# Message list marker for a message that carries parts (#3075)
mail-has-attachment = 첨부 파일 있음

# Chat SEND MAIL configuration and delivery notices (#3083)
mail-send-not-configured = 이메일 발신이 구성되지 않았습니다: { $keys }이(가) 없습니다. 설정 › 메일에서 사서함 설정을 추가하세요.
mail-send-no-mailbox = 연결된 메일 계정이 없습니다: 설정 › 메일에서 계정을 추가하면 공유 봇 릴레이가 아닌 본인 주소에서 메시지가 발송됩니다.
mail-send-mailbox-credential = { $account } 사서함에 사용할 수 있는 자격 증명이 없습니다: 설정 › 메일에서 다시 연결하세요.
mail-send-delivery-failed = 이메일을 전달하지 못했습니다: 메일 서버가 수락하지 않았습니다. 관리자가 서버 로그를 확인할 수 있습니다.
mail-send-disabled = 이 빌드에서는 이메일 발신을 사용할 수 없습니다(메일 기능이 활성화되지 않음).

# Mailbox sync failure banner in the message list (#3206)
mail-sync-banner-title = 사서함을 동기화하지 못했습니다
mail-sync-banner-last-sync = 마지막 동기화 성공:
mail-sync-banner-never = 없음
mail-sync-banner-retry = 다시 시도
mail-sync-banner-stale = 마지막으로 내려받은 메시지를 표시합니다.

# Plain reason shown instead of the server's raw error text (#3230)
# The raw text stays in user_email_accounts.last_error and the log.
mail-sync-reason-auth = 메일 서버가 사용자 이름 또는 비밀번호를 거부했습니다.
mail-sync-reason-connect = 메일 서버에 연결할 수 없습니다.
mail-sync-reason-unknown = 사서함을 동기화하지 못했습니다. 계정 설정을 확인하세요.
mail-sync-badge-error = 동기화 오류

mail-send-sent = 이메일을 보냈습니다: { $id }

# Conversation view (#3232): one row per thread.
mail-thread-message-count = 메시지 { $count }개
mail-thread-unread-count = 읽지 않음 { $count }개
mail-thread-senders-more = { $count }명 더
mail-thread-show-quoted = 인용된 텍스트 보기
mail-thread-empty = 이 대화에 메시지가 없습니다
mail-thread-mark-read = 읽음으로 표시
mail-thread-mark-unread = 읽지 않음으로 표시
mail-thread-star = 별표 표시
mail-thread-unstar = 별표 해제
mail-thread-starred = 별표 표시됨
mail-thread-archive = 보관
mail-thread-actions = 대화 작업
mail-thread-signin-required = 이 대화를 변경하려면 로그인하세요
mail-thread-action-failed = 대화를 업데이트할 수 없습니다
mail-conversation-empty = 아직 대화가 없습니다
mail-list-error-title = 이메일을 불러올 수 없습니다
mail-list-error-desc = 오류가 발생했습니다. 나중에 다시 시도하세요.
mail-thread-refresh = 대화 새로 고침

# #3298 — 대기 중인 메시지는 기다린 시간과 다음 재시도를 알려 줍니다.
mail-queue-title = 보낼 편지함 — 발송 대기
mail-queue-to = { $recipients } 수신
mail-queue-waiting = { $age } 대기 · { $wait } 후 재시도
mail-queue-waiting-due = { $age } 대기 · 곧 재시도
mail-queue-attempts-none = 아직 시도하지 않음
mail-queue-attempts-one = 1회 실패
mail-queue-attempts-many = { $count }회 실패
mail-queue-dead = 발송되지 않음 — 로그를 확인하세요
mail-queue-dead-count = { $count }개 메시지가 발송되지 않았습니다 — 로그를 확인하세요
mail-queue-duration-seconds = { $count }초
mail-queue-duration-minutes = { $count }분
mail-queue-duration-hours = { $count }시간
mail-queue-duration-days = { $count }일

# #3370/#3371 share notifications
email-share-invite-subject = { $sender } 님이 항목을 공유했습니다
email-share-invite-body = { $sender } 님이 General Bots의 공유 항목에 { $role } 액세스를 부여했습니다.
email-share-invite-open = General Bots에서 열기

# #3487 — shared Send email action: Mail compose draft from an app record
mail-record-subject = { $label } 관련
mail-record-context = { $label }에 관하여
mail-record-draft-ready = Mail에 임시 보관함이 준비되었습니다. 검토 후 보내세요. 아직 전송되지 않았습니다.
mail-record-draft-waiting = 다른 임시 보관함이 열려 있습니다. 완료하거나 버린 뒤 다시 이메일 보내기를 선택하세요.
mail-record-draft-denied = 이메일을 보낼 권한이 없습니다.
mail-record-no-recipient = 이 레코드에는 이메일 주소가 없습니다.
