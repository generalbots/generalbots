# =============================================================================
# General Bots — ko — KYC & compliance review (#3080)
#
# One catalogue for the XRM contact KYC panel and the KYC app decision gate:
# risk score and its reasons, the reviewable documents, the explicit
# confirmation a decision needs, and the score column of Compliance Checks.
# =============================================================================

# -----------------------------------------------------------------------------
# Risk score and reasons
# -----------------------------------------------------------------------------

xrm-kyc-heading = KYC 및 규정 준수
xrm-kyc-risk-score = 위험 점수
xrm-kyc-risk-low = 낮음
xrm-kyc-risk-medium = 보통
xrm-kyc-risk-high = 높음
xrm-kyc-reasons = 사유
xrm-kyc-no-reasons = 위험 신호 없음
xrm-kyc-reason-missing-legal-name = 법적 이름 누락
xrm-kyc-reason-missing-tax-id = 납세자 번호 누락
xrm-kyc-reason-no-documents = 등록된 신분증이 없습니다
xrm-kyc-reason-pending-documents = 문서 확인 대기 중
xrm-kyc-reason-under-review = 사례 검토 중
xrm-kyc-reason-previous-rejection = 이전 사례가 거부되었습니다
xrm-kyc-reason-stored-score = 저장된 평가로 점수가 높아졌습니다
xrm-kyc-reason-stored-risk-score = 저장된 평가로 점수가 높아졌습니다
xrm-kyc-reason-unknown = 위험 신호

# -----------------------------------------------------------------------------
# Customer facts and documents
# -----------------------------------------------------------------------------
xrm-kyc-legal-name = 법적 이름
xrm-kyc-tax-id = 납세자 번호
xrm-kyc-documents = 문서
xrm-kyc-no-documents = 등록된 신분증이 없습니다
xrm-kyc-cases = 확인
xrm-kyc-empty = 이 연락처에 대한 KYC 사례가 아직 없습니다
xrm-kyc-request = 신원 확인 요청
xrm-kyc-request-document = 문서 참조(선택 사항)
xrm-kyc-attach-image = 신분증 이미지 첨부
xrm-kyc-upload-hint = 이미지는 봇 Drive에 저장되고 이 연락처에 연결됩니다.
xrm-kyc-open-document = 파일 열기
xrm-kyc-open-failed = 파일을 열지 못했습니다.
xrm-kyc-upload-failed = 이미지를 업로드하지 못했습니다.
xrm-kyc-reviewer-unknown = 검토자

# -----------------------------------------------------------------------------
# Decision and confirmation gate
# -----------------------------------------------------------------------------
xrm-kyc-approve = 승인
xrm-kyc-reject = 거부
xrm-kyc-decided-by = 결정자
xrm-kyc-decision-history = 결정 기록
xrm-kyc-confirmation-note = 결정에는 명시적 확인이 필요하며 감사 로그에 기록됩니다.
xrm-kyc-confirm-approve = 이 KYC 사례를 승인하시겠습니까? 결정은 고객 타임라인에 기록됩니다.
xrm-kyc-reason-prompt = 이 KYC 사례를 거부하는 사유:
xrm-kyc-reason-required = 거부에는 사유가 필요합니다.
xrm-kyc-approved = 사용자가 승인되었습니다
xrm-kyc-rejected = 사용자가 거부되었습니다
xrm-kyc-request-failed = 확인을 요청할 수 없습니다.
xrm-kyc-decision-failed = 결정을 기록할 수 없습니다.
xrm-kyc-loading = KYC 데이터를 불러오는 중…
xrm-kyc-unavailable = KYC 데이터를 사용할 수 없습니다

# -----------------------------------------------------------------------------
# Compliance Checks score column
# -----------------------------------------------------------------------------
compliance-col-score = 점수
xrm-kyc-history = 결정 기록
xrm-kyc-history-empty = 이 사건에 기록된 결정이 없습니다.

# -----------------------------------------------------------------------------
# KYC MVP flows: create case, review documents, signatures and certificates (#4749)
# -----------------------------------------------------------------------------
kyc-mvp-total = 전체
kyc-mvp-new-verification = 새 인증
kyc-mvp-create-verification-title = 새 인증 요청
kyc-mvp-legal-name = 법적 이름
kyc-mvp-tax-id = 납세자 번호
kyc-mvp-email = 이메일
kyc-mvp-workflow-name = 워크플로 이름
kyc-mvp-document-type = 문서 유형
kyc-mvp-document-number = 문서 번호
kyc-mvp-document-name = 문서 이름
kyc-mvp-document-expiry = 만료일
kyc-mvp-document-image = 증거 경로
kyc-mvp-document-status = 문서 상태
kyc-mvp-doc-none = 문서 없음
kyc-mvp-doc-passport = 여권
kyc-mvp-doc-national-id = 신분증
kyc-mvp-doc-drivers-license = 운전면허증
kyc-mvp-doc-proof-of-address = 주소 증명
kyc-mvp-doc-selfie = 셀피
kyc-mvp-doc-business-registration = 사업자 등록
kyc-mvp-doc-tax-id = 세무 문서
kyc-mvp-doc-other = 기타
kyc-mvp-doc-contract = 계약서
kyc-mvp-doc-status-pending = 대기 중
kyc-mvp-doc-status-verified = 확인됨
kyc-mvp-doc-status-missing = 누락
kyc-mvp-doc-status-expired = 만료됨
kyc-mvp-create = 생성
kyc-mvp-legal-name-required = 법적 이름이 필요합니다.
kyc-mvp-required-fields = 문서를 첨부할 때 법적 이름과 문서 번호가 필요합니다.
kyc-mvp-created = 인증 요청이 생성되었습니다.
kyc-mvp-create-failed = 인증 요청을 생성하지 못했습니다.
kyc-mvp-add-document = 문서 추가
kyc-mvp-add-document-title = 인증 문서 추가
kyc-mvp-document-number-required = 문서 번호가 필요합니다.
kyc-mvp-document-added = 문서가 추가되었습니다.
kyc-mvp-document-failed = 문서를 추가하지 못했습니다.
kyc-mvp-flag = 표시
kyc-mvp-flag-prompt = 이 건을 표시하는 이유:
kyc-mvp-flag-reason-required = 표시에는 이유가 필요합니다.
kyc-mvp-flagged = 검토용으로 표시되었습니다.
kyc-mvp-flag-failed = 건을 표시하지 못했습니다.
kyc-mvp-flagged-badge = 표시됨
kyc-mvp-flag-reason = 표시 이유
kyc-mvp-liveness-score = 라이브니스 점수
kyc-mvp-no-documents = 문서가 없습니다
kyc-mvp-expires = 만료
kyc-mvp-open-evidence = 증거 열기
kyc-mvp-new-signature = 새 서명 요청
kyc-mvp-create-signature-title = 새 서명 요청
kyc-mvp-signer-name = 서명자 이름
kyc-mvp-signer-email = 서명자 이메일
kyc-mvp-signer-required = 서명자 이름이 필요합니다.
kyc-mvp-signature-created = 서명 요청이 생성되었습니다.
kyc-mvp-signature-create-failed = 서명 요청을 생성하지 못했습니다.
kyc-mvp-sign = 서명
kyc-mvp-status-pending = 대기 중
kyc-mvp-status-signed = 서명됨
kyc-mvp-status-declined = 거절됨
kyc-mvp-status-valid = 유효
kyc-mvp-status-revoked = 해지됨
kyc-mvp-status-expired = 만료됨
kyc-mvp-status-rejected = 거부됨
kyc-mvp-status-failed = 실패
kyc-mvp-status-active = 활성
kyc-mvp-issue-certificate = 인증서 발급
kyc-mvp-issue-certificate-title = 인증서 발급
kyc-mvp-subject = 대상
kyc-mvp-issuer = 발급자
kyc-mvp-serial = 일련번호
kyc-mvp-issued = 발급일
kyc-mvp-valid-until = 유효 기한
kyc-mvp-validity-days = 유효 기간(일)
kyc-mvp-days-30 = 30일
kyc-mvp-days-90 = 90일
kyc-mvp-days-180 = 180일
kyc-mvp-days-365 = 365일
kyc-mvp-subject-required = 대상이 필요합니다.
kyc-mvp-certificate-issued = 인증서가 발급되었습니다.
kyc-mvp-certificate-failed = 인증서를 발급하지 못했습니다.
kyc-mvp-verify = 검증
kyc-mvp-verify-valid = 인증서가 유효합니다.
kyc-mvp-verify-invalid = 인증서가 유효하지 않습니다: {reason}
kyc-mvp-verify-failed = 인증서를 검증하지 못했습니다.
kyc-mvp-revoke = 해지
kyc-mvp-revoke-confirm = 이 인증서를 해지할까요? 더 이상 유효하게 검증할 수 없습니다.
kyc-mvp-revoked = 인증서가 해지되었습니다.
kyc-mvp-revoke-failed = 인증서를 해지하지 못했습니다.
kyc-mvp-certificate-renewed = 인증서가 갱신되었습니다.
kyc-mvp-certificate-renew-failed = 인증서를 갱신하지 못했습니다.
kyc-mvp-reason-expired = 만료됨
kyc-mvp-reason-revoked = 해지됨
kyc-mvp-reason-invalid = 유효하지 않음
