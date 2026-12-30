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
mail-autoreply-error-date-invalid = 유효한 시작 날짜와 종료 날짜를 입력하세요.

# semantic i18n key (#2542)
mail-autoreply-error-end-before-start = 종료 날짜는 시작 날짜 이후로 선택하세요.

# semantic i18n key (#2542)
mail-autoreply-error-body = 받는 사람에게 전달될 답장을 작성하세요.

# semantic i18n key (#2542)
mail-autoreply-saving = 저장 중…

# semantic i18n key (#2542)
mail-autoreply-saved = 자동 응답 설정이 저장되었습니다.

# semantic i18n key (#2542)
mail-autoreply-save-failed = 자동 응답을 저장하지 못했습니다. 다시 시도하세요.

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
mail-rules-error-title = 규칙을 불러오지 못했습니다
mail-rules-error-desc = 규칙 목록을 불러오지 못했습니다. 연결을 확인하고 다시 시도하세요.
mail-rule-updating = 업데이트 중…
mail-rule-enabled = 규칙을 사용 설정했습니다
mail-rule-disabled = 규칙을 사용 중지했습니다
mail-rule-update-failed = 규칙을 업데이트하지 못했습니다. 다시 시도하세요.

mail-rule-name-required = 규칙 이름을 입력하세요.
mail-rule-sender-required = 보낸 사람 주소의 일부를 입력하세요(예: @company.com).
mail-rule-scope-hint = 새로 들어오는 메일만 확인합니다. 받은편지함에 이미 있는 메시지는 변경되지 않습니다.
mail-rule-effect = 일치하는 새 메일은 다음으로 처리됩니다: { $action }.
mail-rule-created = 규칙 “{ $name }” 생성됨
mail-rule-create-failed = 규칙을 만들지 못했습니다. 다시 시도하세요.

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

# #3483 / #3484 — recipient chips, drafts and the signature designer
mail-recipient-source-xrm = 연락처
mail-recipient-source-recent = 최근
mail-recipient-source-directory = 디렉터리
mail-recipient-scope = { $account } 추천
mail-recipient-invalid = { $address } 은(는) 유효한 이메일 주소가 아닙니다.
mail-recipient-domain-unknown = { $address } 은(는) 전체 이메일 주소가 아니며 조직 도메인이 설정되지 않았습니다.
mail-recipient-duplicate = { $address } 은(는) 이미 수신자입니다.
mail-recipient-count = { $count }명의 수신자 선택됨
mail-recipient-added = { $count }개의 주소 추가됨
mail-recipient-pasted = { $count }개의 주소 붙여넣기됨
mail-recipient-removed = { $address } 삭제됨
mail-recipient-moved = { $address } 을(를) { $field }(으)로 이동했습니다.
mail-recipient-move = 수신자 이동
mail-recipient-move-to = 이동 위치
mail-recipient-move-heading = { $address } 이동 위치…
mail-recipient-remove = { $address } 제거
mail-recipient-required = 수신자를 하나 이상 추가하세요.
mail-recipient-fix-invalid = 보내기 전에 표시된 주소를 수정하세요: { $address }
mail-compose-minimize = 최소화
mail-attachment-inline = 본문 내
mail-attachment-unreadable = { $name } 파일을 읽을 수 없습니다. 메시지가 전송되지 않았습니다. 이 첨부 파일을 제거하거나 파일을 다시 선택하세요.
mail-attachment-unreadable-generic = 첨부 파일을 읽을 수 없습니다. 메시지가 전송되지 않았습니다. 첨부 파일을 제거하거나 파일을 다시 선택하세요.
mail-schedule-date-required = 날짜와 시간을 선택하세요
mail-schedule-datetime-invalid = 유효한 날짜와 시간을 선택하세요
mail-schedule-future-required = 미래의 날짜와 시간을 선택하세요
mail-schedule-unavailable = 예약 전송을 사용할 수 없습니다. 메시지는 임시보관함에 남습니다.
mail-schedule-created = { $when }에 예약됨
mail-draft-kept = 이 기기에 임시 보관됨
mail-draft-restored = 임시 보관 복원됨

mail-compose-discard-title = 이 임시 보관을 삭제할까요?
mail-compose-discard-message = 작성 창을 닫고 보내지 않은 받는 사람, 제목, 본문, 첨부 파일과 이 기기에 보관된 사본을 삭제합니다.
mail-compose-discard-confirm = 임시 보관 삭제
mail-compose-discard-cancel = 계속 편집
mail-draft-unsent = 보내지 않은 임시 보관이 있습니다.
mail-draft-restore-action = 임시 보관 복원
mail-draft-replace-title = 작성 중인 답장을 바꾸시겠습니까?
mail-draft-replace-message = “{ $subject }”을(를) 복원하시겠습니까? 이 창의 받는 사람, 제목, 본문이 바뀝니다. 계속 작성하면 답장은 유지됩니다.
mail-draft-replace-confirm = 임시 보관으로 바꾸기
mail-draft-replace-cancel = 답장 계속 작성
mail-draft-attachment-missing = { $name } 을(를) 다시 첨부하세요: 너무 커서 보관할 수 없습니다.
mail-draft-local-failed = 임시 보관은 이 창에만 남습니다: 브라우저 저장 공간이 가득 찼습니다.
mail-signature-editor-title = 서명 디자이너
mail-signature-content = 내용
mail-signature-layout = 레이아웃
mail-signature-layout-stacked = 세로 배치
mail-signature-layout-inline = 가로 배치
mail-signature-display-name = 표시 이름
mail-signature-role = 직책
mail-signature-email = 이메일
mail-signature-phone = 전화
mail-signature-links = 링크
mail-signature-add-link = 링크 추가
mail-signature-link-label = 링크 이름
mail-signature-link-url = 링크 주소
mail-signature-link-placeholder = https://
mail-signature-remove-link = 링크 제거
mail-signature-logo = 로고 (SVG)
mail-signature-logo-alt = 로고 설명
mail-signature-remove-logo = 로고 제거
mail-signature-scope = 사용 및 모양
mail-signature-accent = 강조 색
mail-signature-background = 배경 색
mail-signature-accounts = 사용할 계정
mail-signature-use-new = 새 메시지
mail-signature-use-replies = 답장
mail-signature-preview-desktop = 데스크톱
mail-signature-preview-narrow = 좁게
mail-signature-preview-plain = 일반 텍스트
mail-signature-preview-dark = 다크 모드
mail-signature-preview-placeholder = 미리보기는 예시 값을 사용하며 자리 표시자는 저장되지 않습니다.
mail-signature-saved = 서명 저장됨
mail-signature-name-required = 서명에 이름을 지정하세요.
mail-signature-load-failed = 서명을 불러올 수 없습니다.
mail-signature-none = 기본 서명이 설정되어 있지 않습니다. 서명에서 기본 서명을 선택한 다음 다시 삽입하세요.
mail-signature-insert = 서명 삽입
mail-signature-default = 기본
mail-signature-preview = 서명 미리보기
mail-signature-rendering = 이미지 렌더링 중…
mail-signature-logo-ready = 로고 확인 완료.
mail-signature-save-failed = 서명이 저장되지 않았습니다.
signature-source-empty = 로고가 비어 있습니다.
signature-source-too-large = 로고가 너무 큽니다.
signature-source-active-content = 로고에 활성 콘텐츠가 있어 거부했습니다.
signature-source-external-resource = 외부 리소스를 불러오려 해 거부했습니다.
signature-source-dimensions = 로고 크기가 너무 큽니다.
signature-source-not-svg = SVG 로고를 선택하세요.
signature-design-invalid = 서명 디자인이 유효하지 않습니다.
signature-design-invalid-link = 링크는 https://, mailto: 또는 tel:로 시작해야 합니다.
signature-design-too-long = 서명 줄이 너무 깁니다.
signature-design-required = 서명 내용을 추가하세요.
signature-image-invalid = 서명 이미지가 유효하지 않습니다.
signature-image-missing = 서명 이미지가 없습니다.
signature-image-too-large = 서명 이미지가 너무 큽니다.
signature-image-not-jpeg = 서명 이미지는 JPEG여야 합니다.
signature-image-dimensions = 서명 이미지 크기가 허용 범위를 벗어났습니다.
signature-image-encode-failed = 서명 이미지를 인코딩할 수 없습니다.
signature-image-content-id = 서명 이미지 참조가 유효하지 않습니다.

# #3485 tone review, #3486 thread context, #3468/#3469 tracking privacy

mail-tone-label = 어조
mail-tone-neutral = 중립
mail-tone-warm = 따뜻함
mail-tone-concise = 간결
mail-tone-formal = 격식
mail-tone-firm = 단호
mail-tone-review = 다시 쓰기 검토
mail-tone-hint = 적용하기 전에는 아무것도 바뀌지 않습니다.
mail-tone-review-title = 다시 쓰기 검토
mail-tone-review-note = 인용문, 링크, 주소, 값, 서명은 그대로 유지됩니다.
mail-tone-before = 변경 전
mail-tone-after = 변경 후
mail-tone-protected = 보호되어 변경되지 않았습니다.
mail-tone-discard = 버리기
mail-tone-undo = 이전 적용 취소
mail-tone-apply = 적용
mail-tone-sensitive-confirm = 이 초안에는 민감한 자료가 있을 수 있습니다. 이번 다시 쓰기를 위해 AI 제공자에게 전송하는 데 동의합니다.
mail-tone-continue = 계속
mail-tone-working = 비교를 준비하는 중…
mail-tone-sensitive = 이 초안에는 민감한 자료가 있을 수 있습니다. AI 제공자에게 보내기 전에 확인하세요.
mail-tone-sensitive-required = 계속하려면 확인란을 선택하세요.
mail-tone-disabled = 이 조직에서는 어조 편집이 꺼져 있습니다.
mail-tone-offline = 다시 쓰기를 준비하지 못했습니다. 초안은 변경되지 않았습니다. 다시 시도하세요.
mail-tone-empty = 다시 쓸 내용이 없습니다.
mail-tone-protected-list = 변경 없이 유지됨: 
mail-tone-protected-none = 이 초안에서 보호할 부분이 없습니다.
mail-tone-source-ai = AI 어시스턴트가 작성했습니다 — 적용 전에 검토하세요.
mail-tone-source-offline = AI 제공자 없이 입력한 텍스트로 만들었습니다.
mail-tone-unchanged = 다시 쓰기 결과가 초안과 같습니다.
mail-tone-changed = 준비 중에 초안이 변경되었습니다. 더 새로운 텍스트를 유지했습니다 — 다시 비교하세요.
mail-tone-compare-again = 다시 비교
mail-tone-applied = 다시 쓰기를 적용했습니다. 아직 취소할 수 있습니다.
mail-tone-undone = 이전 텍스트를 복원했습니다.
mail-tone-discarded = 다시 쓰기를 버렸습니다. 초안은 변경되지 않았습니다.
mail-track-opens-optional = 열람 가능성 추적(선택)
mail-tracking-disclosure = 이미지 로드는 추정일 뿐이며 차단될 수 있음을 이해합니다.
mail-notify-opens = 열람 가능성 알림 받기
mail-possible-open-title = 열람 가능성
mail-possible-open-body = 보낸 메시지가 열렸을 수 있습니다. Sent에서 확인하세요.
mail-tracking-empty-title = 추적 중인 메시지 없음
mail-tracking-empty-desc = 열람 추적은 선택 사항이며 기본적으로 꺼져 있습니다. 작성 화면에서 메시지별로 켜세요.
mail-tracking-disclaimer = 이미지 로드는 사람이 읽었다는 증거가 아닙니다. 이 수치는 추정입니다.
mail-tracking-none = 활동 없음
mail-tracking-one = 열람 가능성
mail-tracking-many = 열람 가능성 { $count }회
mail-tracking-unknown = 활동 — 알 수 없음
mail-tracking-uncertain = 불확실
mail-tracking-estimated = 추정
mail-tracking-revoked = 취소됨
mail-tracking-last = 마지막 활동: { $date }
mail-tracking-estimated-opens = 열람 가능성(추정)
mail-tracking-unknown-short = 알 수 없음
mail-tracking-no-eligible = 사람에게 귀속할 수 있는 요청이 없습니다.
mail-tracking-revoke = 추적 취소
mail-tracking-revoked-note = 추적이 취소되었습니다. 이후 요청은 무시됩니다.
mail-tracking-detail-meta = 이 메시지의 발송 활동
mail-tracking-sent = 보냄
mail-tracking-to = 받는 사람
mail-tracking-expires = 토큰 만료
mail-tracking-breakdown = 원시 이미지 로드: { $raw } · 귀속 불가: { $unknown }
mail-tracking-delete = 추적 데이터 삭제
mail-tracking-back = Sent로 돌아가기
mail-sent-summary-possible = 열람 가능성 { $count }회(추정)
mail-sent-summary-unknown = 귀속할 수 없는 활동 { $count }건
mail-sent-summary-details = Sent 활동 보기
mail-tracking-deleted = 추적 데이터 삭제됨
mail-tracking-deleted-desc = 이 메시지는 더 이상 열람을 보고하지 않습니다.
mail-tracking-revoke-failed = 추적을 취소하지 못했습니다.
mail-tracking-delete-failed = 추적 데이터를 삭제하지 못했습니다.
mail-assist-title = 이 스레드에 대해 묻기
mail-assist-scope-note = 선택한 메시지만 읽습니다. Bcc와 추적은 제외됩니다.
mail-assist-intent = 의도
mail-assist-intent-placeholder = 무엇을 알고 싶거나 작성하고 싶으신가요?
mail-assist-reference = 참조
mail-assist-scope = 범위 내 메시지
mail-assist-mode-ask = 스레드에 대해 묻기
mail-assist-mode-summarize = 요약
mail-assist-mode-commitments = 약속 찾기
mail-assist-mode-draft = 답장 초안
mail-assist-ai = AI 어시스턴트가 작성했습니다 — 사용 전에 검토하세요.
mail-assist-offline = AI 제공자 없이 선택한 텍스트로 만들었습니다.
mail-assist-use-draft = 답장 초안으로 사용
mail-assist-disclaimer = AI 텍스트는 틀릴 수 있습니다. 보내기 전에 사실, 이름, 날짜, 첨부를 확인하세요.
mail-assist-failed = 어시스턴트가 답하지 못했습니다. 다시 시도하세요.
mail-smart-reply-title = 스마트 답장
mail-smart-reply-preparing = 제안을 준비하는 중…
mail-smart-reply-unavailable = 스마트 답장을 사용할 수 없습니다. 답장을 작성하거나 다시 시도하세요.
mail-smart-reply-templates = 답장 템플릿
mail-smart-reply-question-1 = 네 — 도와드릴 수 있습니다.
mail-smart-reply-question-2 = 정확히 답하려면 세부 정보가 하나 더 필요합니다. 알려주시겠어요?
mail-smart-reply-question-3 = 사실을 확인하고 정확한 정보로 답변하겠습니다.
mail-smart-reply-scheduling-1 = 제안한 시간은 괜찮습니다.
mail-smart-reply-scheduling-2 = 그 시간은 어렵습니다. 다른 시간을 선택할 수 있을까요?
mail-smart-reply-scheduling-3 = 가능한 시간을 확인해 주세요.
mail-smart-reply-thanks-1 = 천만에요.
mail-smart-reply-thanks-2 = 도움이 되었다니 기쁩니다.
mail-smart-reply-thanks-3 = 업데이트 감사합니다.
mail-smart-reply-data-1 = 요청한 항목을 보낼 수 있습니다.
mail-smart-reply-data-2 = 제가 가진 것을 확인해 공유하겠습니다.
mail-smart-reply-data-3 = 어떤 항목이 필요하신가요? 올바른 것을 보내고 싶습니다.
mail-smart-reply-stale = 메시지가 변경되었습니다. 답장을 다시 선택하세요.
mail-smart-reply-ready = { $name }에게 보낼 답장을 검토할 준비가 되었습니다
mail-followup-title = 이 대화에서 만들기
mail-followup-status = 준비됨 — 아직 생성되지 않음
mail-followup-destination = 대상
mail-followup-permissions = 권한
mail-followup-time = 시간
mail-followup-attachments = 첨부 내용
mail-followup-open = 대상 열기
mail-followup-no-attachments = 선택한 첨부가 없습니다.
mail-followup-retry = 이 작업은 이미 있었습니다. 중복이 아니라 같은 작업을 표시합니다.
mail-followup-default-title = 대화에서 이어지는 후속 작업
mail-followup-failed = 후속 작업을 준비하지 못했습니다. 다시 시도하세요.
mail-followup-task = 작업
mail-followup-calendar = 캘린더 초대
mail-followup-meet = Meet 후속
mail-followup-drive = Drive 복사
mail-related-title = 관련 레코드
mail-related-note = 이 대화가 이미 보여주는 것만 — Bcc와 추적은 비공개로 유지됩니다.
mail-related-none = 아직 연결된 레코드가 없습니다. 아래에서 검색해 대화를 연결하세요.
mail-related-unlink = 연결 해제
mail-related-contact = 연락처
mail-related-account = 계정
mail-related-opportunity = 영업 기회
mail-related-ticket = 티켓
mail-related-search-placeholder = 이 워크스페이스 검색
mail-related-hint = 유형을 선택하고 워크스페이스를 검색하세요.
mail-related-no-match = 이 워크스페이스에 일치하는 레코드가 없습니다.
mail-related-link = 연결
mail-related-audit = 연결 기록
mail-related-link-failed = 레코드를 연결하지 못했습니다.
mail-related-unlink-failed = 레코드 연결을 해제하지 못했습니다.
mail-related-search-failed = 검색을 사용할 수 없습니다.

# Mail inbox, folders, triage and reading pane (#3466 / #3481 / #3482 / #3502)
mail-account-all = 모든 메일함
mail-account-label = 메일함
mail-account-setup-hint = 메일함 주소와 제공업체의 수신·발신 서버 이름을 입력하세요. 연결이 확인되기 전에는 저장되지 않습니다.
mail-accounts = 계정
mail-add-account = 계정 추가

# First-run sender/setup failures (#3831) — no server field names here.
mail-setup-missing-sender = 이 메시지를 보내려면 이메일 계정을 추가하세요. 아무것도 전송되지 않았습니다.
mail-setup-missing-sender-detail = 메시지는 열려 있습니다. 계정을 설정한 후 내용을 확인하고 보내기를 누르세요.
mail-setup-auth-expired = 메일 로그인이 만료되었거나 거부되었습니다. 아무것도 전송되지 않았습니다.
mail-setup-auth-expired-detail = 계정에 다시 로그인한 후 보내기를 다시 시도하세요. 메시지는 열려 있습니다.
mail-setup-permission = 이 계정은 메일을 보낼 권한이 없습니다. 아무것도 전송되지 않았습니다.
mail-setup-permission-detail = 다른 발신자를 사용하거나 관리자에게 권한을 요청한 후 다시 시도하세요.
mail-setup-load-failed = 메일 계정을 불러오지 못했습니다. 아무것도 전송되지 않았습니다.
mail-setup-load-failed-detail = 연결을 확인하고 다시 시도하세요.
mail-setup-unreachable = 메일 서버에 연결하지 못했습니다. 아무것도 전송되지 않았습니다.
mail-setup-unreachable-detail = 연결과 계정의 서버 설정을 확인한 후 다시 시도하세요.
mail-setup-choose-account = 이 메시지를 보낼 계정을 선택하세요. 아무것도 전송되지 않았습니다.
mail-setup-choose-account-detail = 메일 계정 중 하나를 선택하고 보내기를 다시 누르세요.
mail-setup-choose-account-action = 계정 선택
mail-setup-loading = 메일 계정을 불러오는 중…
mail-setup-unknown = 메일 서비스가 이 메시지를 보내지 못했습니다. 아무것도 전송되지 않았습니다.
mail-setup-unknown-detail = 다시 시도하세요. 계속 문제가 있으면 계정 설정을 확인하세요.
mail-apply = 적용
mail-archive-denied = 세션이 만료되었습니다. 메일을 보관하려면 다시 로그인하세요.
mail-archive-done = 보관했습니다. 대화 { $count }개를 옮겼습니다.
mail-archive-error = 보관을 완료하지 못했습니다. 메시지는 변경되지 않았습니다.
mail-archive-none-selected = 먼저 대화를 선택하세요.
mail-archive-nothing = 보관된 항목이 없습니다. 선택한 항목이 이 메일함에 없습니다.
mail-archive-offline = 오프라인입니다. 아무것도 보관되지 않았습니다.
mail-archive-partial = { $total }개 중 { $done }개를 보관했습니다. { $failed }개는 더 이상 사용할 수 없습니다.
mail-archive-selection = 선택 항목 보관
mail-archive-single = 메시지 보관
mail-archive-thread = 대화 보관
mail-archive-undo = 실행 취소
mail-archive-undo-progress = 복원 중…
mail-archive-undone = 메시지 { $count }개를 원래 폴더로 복원했습니다.
mail-categories = 카테고리
mail-categories-empty = 카테고리가 없습니다. 이동 없이 메일을 묶을 카테고리를 만드세요.
mail-categorize = 카테고리…
mail-categorize-apply = 적용
mail-categorize-done = 카테고리를 업데이트했습니다.
mail-categorize-none = 변경된 내용이 없습니다.
mail-categorize-remove = 해제
mail-categorize-title = 카테고리 적용 또는 해제
mail-category-active = 카테고리 필터: { $names }
mail-category-clear = 필터 지우기
mail-category-create = 새 카테고리
mail-category-empty-title = 이 카테고리의 메시지가 없습니다
mail-category-empty-desc = 메시지에 카테고리를 적용하거나 탐색에서 다른 카테고리를 선택하세요.
mail-chat-access-denied = 이 대화에 대한 접근 권한이 없습니다.
mail-chat-ask = Chat에 묻기
mail-chat-checking = 접근 확인 중…
mail-chat-context-prefix = 문맥: 메일 { $label }
mail-chat-default-question = 이 메시지에 정중한 답장 초안을 작성하세요.
mail-chat-folder = 폴더
mail-chat-from-line = { $sender } 님 · 이 대화에 메시지 { $count }개
mail-chat-includes = 추가될 내용
mail-chat-insert = 답장 초안에 추가
mail-chat-inserted = 답장 초안에 추가했습니다. 검토한 뒤 보내세요.
mail-chat-messages = 대화의 메시지: { $count }
mail-chat-opening = 대화를 여는 중…
mail-chat-question = 질문
mail-chat-question-prefix = 질문: { $question }
mail-chat-question-required = 먼저 질문을 입력하세요.
mail-chat-reference = 메시지: { $subject }
mail-chat-remove-context = 문맥 제거
mail-chat-review = 문맥을 검토한 뒤 Chat 초안에 추가하세요.
mail-chat-review-empty = 먼저 Chat에서 답장을 준비한 뒤 여기에서 검토하세요.
mail-chat-review-ready = 답장이 준비되었습니다. 초안에 추가하기 전에 검토하세요.
mail-chat-review-stale = 답장을 준비하는 동안 초안이 변경되었습니다. 제안을 다시 검토하세요.
mail-chat-sender = 보낸 사람: { $sender }
mail-chat-type-mail = 메일
mail-chat-unavailable = 지금은 Chat을 사용할 수 없습니다. Chat을 열고 다시 시도하세요.
mail-clear-selection = 선택 해제
mail-collapse-all = 모두 접기
mail-conversation-timeline = 대화 타임라인
mail-count-messages = 대화 { $count }개
mail-count-one = 대화 1개
mail-density-comfortable = 편안하게
mail-density-compact = 촘촘하게
mail-density-toggle = 촘촘한 보기
mail-draft-reply-chat = 이 메시지에 답장 초안 작성
mail-reply-target-required = 답장할 메시지를 선택하세요.
mail-empty-setup-action = 메일함 추가
mail-empty-setup-desc = 메일을 읽으려면 메일함이 필요합니다. 주소와 제공업체 서버 이름을 추가하세요. 저장 전에 연결을 확인합니다.
mail-empty-setup-title = 첫 메일함 연결
mail-expand-all = 모두 펼치기
mail-filter-attachment = 첨부 있음
mail-filter-date = 이후
mail-filter-from = 보낸 사람
mail-filter-unread = 읽지 않음
mail-folder-actions = 폴더 작업
mail-folder-created = 이 메일함에 폴더를 만들었습니다.
mail-folder-local-only = 폴더는 이 메일함에만 적용됩니다. 제공업체는 변경되지 않습니다.
mail-folder-name = 폴더 이름
mail-folder-name-required = 폴더 이름을 입력하세요.
mail-folder-new = 새 폴더
mail-folder-pin = 폴더 고정
mail-folder-remove = 폴더 삭제
mail-folder-remove-confirm = “{ $name }”을(를) 삭제할까요? 메시지는 휴지통으로 이동합니다.
mail-folder-removed = 폴더를 삭제했습니다. 메시지는 휴지통에 있습니다.
mail-folder-rename = 폴더 이름 변경
mail-folder-renamed = 이 메일함에서 폴더 이름을 변경했습니다.
mail-folder-unpin = 고정 해제
mail-folder-unread-count = 읽지 않음 { $count }개
mail-folders-aria = 메일함
mail-folders-title = 내 폴더
mail-list-empty-search-desc = 필터를 지우거나 다른 보낸 사람, 날짜, 첨부로 시도하세요.
mail-list-empty-search-title = 일치하는 메시지가 없습니다
mail-move-done = 대화 { $count }개를 { $folder }(으)로 옮겼습니다.
mail-move-no-match = 일치하는 폴더가 없습니다.
mail-move-none = 아무것도 이동되지 않았습니다.
mail-move-one-account = 한 번에 한 메일함의 메시지만 선택하세요.
mail-move-search = 폴더 검색
mail-move-title = 폴더로 이동
mail-move-to = 이동…
mail-offline-desc = 이미 내려받은 메시지를 표시합니다. 보내기와 정리에는 연결이 필요합니다.
mail-online-resumed = 다시 온라인입니다.
mail-rail-collapse = 메일함 접기
mail-rail-expand = 메일함 펼치기
mail-rail-toggle = 메일함 표시 또는 숨기기
mail-reading-pane-hide = 읽기 창 숨기기
mail-reading-pane-show = 읽기 창 표시
mail-refresh = 새로 고침
mail-shortcut-archive = 대화 보관
mail-forwarded-message = 전달된 메시지
mail-forward-from = 보낸 사람: { $value }
mail-forward-date = 날짜: { $value }
mail-forward-subject = 제목: { $value }
mail-forward-empty = 원본 메시지에 본문이 없습니다.
mail-forward-attachments = 첨부 파일: { $value }
mail-forward-load-failed = 원본 메시지를 불러오지 못해 전달하지 않았습니다.
mail-forward-attachments-unnamed = 첨부 파일: 포함됨 (파일 이름 사용 불가)
mail-shortcut-compose = 새 메시지
mail-shortcut-disabled-hint = 입력란에 글을 쓰는 동안 단축키가 일시 중지됩니다.
mail-shortcut-forward = 전달
mail-shortcut-help = 이 안내 보기
mail-shortcut-next = 다음 대화
mail-shortcut-open-conv = 대화 열기
mail-shortcut-previous = 이전 대화
mail-shortcut-reply = 답장
mail-shortcut-reply-all = 모두에게 답장
mail-shortcut-search = 검색
mail-shortcut-undo = 보관 실행 취소
mail-shortcuts-title = 키보드 단축키
mail-thread-forward = 전달
mail-thread-more = 더 보기
mail-thread-select = { $subject } 선택
mail-undo-expired = 실행 취소 시간이 지났습니다.
mail-tracking-prefs = 알림 설정
mail-tracking-mute = 열람 가능성 알림을 24시간 음소거
mail-tracking-quiet = 방해 금지 시간
mail-tracking-quiet-from = 시작
mail-tracking-quiet-to = 종료
mail-tracking-prefs-save = 알림 설정 저장
mail-tracking-prefs-saved = 알림 설정을 저장했습니다.
mail-tracking-prefs-failed = 알림 설정을 저장하지 못했습니다.
mail-count-selected = { $count }개 선택됨
mail-search-results = “{ $query }” 결과 { $count }개
mail-search-load-more = 더 불러오기
mail-search-loaded = “{ $query }”에서 { $count }개 불러옴
mail-search-loaded-count = { $count }개 불러옴

# #3675 — Mail compose toolbar commands (mail keeps its own namespace).
mail-command-attach = 파일 첨부
mail-command-bold = 굵게
mail-command-italic = 기울임꼴
mail-command-underline = 밑줄
mail-command-bulleted-list = 글머리 기호 목록
mail-command-numbered-list = 번호 매기기 목록
mail-command-insert-link = 링크 삽입
mail-command-insert-image = 이미지 삽입
mail-command-insert-template = 템플릿 삽입
mail-command-insert-signature = 서명 삽입
mail-placeholder-email = you@example.com
mail-refresh-unavailable = 이메일을 새로 고칠 수 없습니다. 다시 시도해 주세요.

mail-followup-review = 만들기 전에 검토
mail-followup-review-hint = 이메일 대화 “{title}”에서 준비했습니다. 확인하기 전에는 아무것도 만들어지지 않습니다.
mail-followup-prefill = 검토용으로 미리 채움
mail-followup-thread = 이메일 대화
mail-followup-opened = {app}에서 검토용으로 열림 — 아직 만들어지지 않음.
mail-followup-confirm-copy = 복사 확인
mail-followup-drive-saving = Drive에 복사본 저장 중...
mail-followup-drive-created = Drive에 복사본을 저장했습니다.
mail-followup-destination-task = 작업 — 새 작업
mail-followup-destination-calendar = 캘린더 — 새 일정
mail-followup-destination-meet = Meet — 새 회의실
mail-followup-destination-drive = Drive — 이메일에서 복사
mail-followup-permission-task = 작업 공간과 담당자에게 표시되는 작업을 만듭니다.
mail-followup-permission-calendar = 캘린더에 일정을 만듭니다. 게스트는 초대가 필요합니다.
mail-followup-permission-meet = 이 작업 공간에 회의실을 만듭니다. 참가는 계정을 사용합니다.
mail-followup-permission-drive = 선택한 내용을 Drive 작업 공간으로 복사합니다.
mail-followup-prefill-task = 대화 참조와 함께 제목 및 마감일(제공된 경우); 작업 만들기 전까지 저장되지 않습니다.
mail-followup-prefill-calendar = 대화 참조와 함께 일정 제목 및 시작/종료 시간; 저장 전까지 저장되지 않습니다.
mail-followup-prefill-meet = 대화 참조와 함께 회의 제목 및 설명; 만들기 및 참가 전까지 생성되지 않습니다.
mail-followup-prefill-drive = 대화 참조와 선택한 첨부 파일을 Drive로 복사; 복사 확인 전까지 저장되지 않습니다.
mail-download-attachment = 첨부 파일 다운로드
mail-sent-success = 이메일을 보냈습니다
mail-sent-local-demo = 로컬 데모 사서함의 보낸 편지함에 저장했습니다. 외부로 전송되지 않았습니다.
mail-label-created = 라벨 생성됨
mail-template-saved = 템플릿 저장됨
mail-rule-delete-confirm = 이 규칙을 삭제할까요?
mail-rule-deleted = 규칙 삭제됨
mail-rule-delete-failed = 규칙을 삭제하지 못했습니다. 다시 시도하세요.

# #3680 work item / narrow / review strings
mail-followup-from-email = 이메일 후속 조치
mail-followup-participants = 참가자
mail-followup-participants-empty = 선택한 참가자가 없습니다.
mail-rail-resize-label = 사서함 레일 크기 조정
mail-rail-resize-hint = 끌거나 화살표 키로 사서함 레일 크기를 조정하세요
mail-draft-minimized-label = 최소화된 임시보관함: {subject}
