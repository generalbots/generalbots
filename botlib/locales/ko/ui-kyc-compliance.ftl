# =============================================================================
# General Bots — ko — KYC & compliance review (#3080)
#
# One catalogue for the CRM contact KYC panel and the KYC app decision gate:
# risk score and its reasons, the reviewable documents, the explicit
# confirmation a decision needs, and the score column of Compliance Checks.
# =============================================================================

# -----------------------------------------------------------------------------
# Risk score and reasons
# -----------------------------------------------------------------------------

crm-kyc-heading = KYC 및 규정 준수
crm-kyc-risk-score = 위험 점수
crm-kyc-risk-low = 낮음
crm-kyc-risk-medium = 보통
crm-kyc-risk-high = 높음
crm-kyc-reasons = 사유
crm-kyc-no-reasons = 위험 신호 없음
crm-kyc-reason-missing-legal-name = 법적 이름 누락
crm-kyc-reason-missing-tax-id = 납세자 번호 누락
crm-kyc-reason-no-documents = 등록된 신분증이 없습니다
crm-kyc-reason-pending-documents = 문서 확인 대기 중
crm-kyc-reason-under-review = 사례 검토 중
crm-kyc-reason-previous-rejection = 이전 사례가 거부되었습니다
crm-kyc-reason-stored-score = 저장된 평가로 점수가 높아졌습니다
crm-kyc-reason-unknown = 위험 신호

# -----------------------------------------------------------------------------
# Customer facts and documents
# -----------------------------------------------------------------------------
crm-kyc-legal-name = 법적 이름
crm-kyc-tax-id = 납세자 번호
crm-kyc-documents = 문서
crm-kyc-no-documents = 등록된 신분증이 없습니다
crm-kyc-cases = 확인
crm-kyc-empty = 이 연락처에 대한 KYC 사례가 아직 없습니다
crm-kyc-request = 신원 확인 요청
crm-kyc-request-document = 문서 참조(선택 사항)
crm-kyc-attach-image = 신분증 이미지 첨부
crm-kyc-upload-hint = 이미지는 봇 Drive에 저장되고 이 연락처에 연결됩니다.
crm-kyc-open-document = 파일 열기
crm-kyc-open-failed = 파일을 열지 못했습니다.
crm-kyc-upload-failed = 이미지를 업로드하지 못했습니다.
crm-kyc-reviewer-unknown = 검토자

# -----------------------------------------------------------------------------
# Decision and confirmation gate
# -----------------------------------------------------------------------------
crm-kyc-approve = 승인
crm-kyc-reject = 거부
crm-kyc-decided-by = 결정자
crm-kyc-decision-history = 결정 기록
crm-kyc-confirmation-note = 결정에는 명시적 확인이 필요하며 감사 로그에 기록됩니다.
crm-kyc-confirm-approve = 이 KYC 사례를 승인하시겠습니까? 결정은 고객 타임라인에 기록됩니다.
crm-kyc-reason-prompt = 이 KYC 사례를 거부하는 사유:
crm-kyc-reason-required = 거부에는 사유가 필요합니다.
crm-kyc-approved = 사용자가 승인되었습니다
crm-kyc-rejected = 사용자가 거부되었습니다
crm-kyc-request-failed = 확인을 요청할 수 없습니다.
crm-kyc-decision-failed = 결정을 기록할 수 없습니다.
crm-kyc-loading = KYC 데이터를 불러오는 중…
crm-kyc-unavailable = KYC 데이터를 사용할 수 없습니다

# -----------------------------------------------------------------------------
# Compliance Checks score column
# -----------------------------------------------------------------------------
compliance-col-score = 점수
