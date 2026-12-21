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
