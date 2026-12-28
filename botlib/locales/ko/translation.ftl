# =============================================================================
# General Bots — ko — 번역 작업 공간 (#3096)
#
# English is the source of truth: botlib/locales/en/translation.ftl owns the
# keys; this file only translates them, never invents one.
# =============================================================================

# -----------------------------------------------------------------------------
# 화면 구성
# -----------------------------------------------------------------------------
translation-title = 번역
translation-subtitle = 문서를 번역하고, 각 세그먼트를 검토한 뒤 버전을 승인합니다.
translation-refresh = 새로 고침
translation-new-draft = 새 초안
translation-review = 검토
translation-drafts = 초안
translation-drafts-empty = 아직 초안이 없습니다.
translation-segments = 세그먼트
translation-segments-empty = 이 초안에는 세그먼트가 없습니다.
translation-segments-count = 세그먼트: { $count }
translation-review-empty = 초안을 시작하거나 목록에서 선택하세요.
translation-versions = 버전
translation-versions-empty = 아직 승인된 버전이 없습니다.
translation-export-empty = 아직 내보낼 내용이 없습니다.

# -----------------------------------------------------------------------------
# 입력 패널
# -----------------------------------------------------------------------------
translation-field-title = 제목
translation-field-title-placeholder = 제목 없는 초안
translation-field-source = 원문
translation-field-source-placeholder = 번역할 텍스트를 붙여넣으세요
translation-field-source-language = 원문 언어
translation-field-target-language = 대상 언어
translation-field-strategy = 전략
translation-field-mode = 모드
translation-field-glossaries = 용어집
translation-field-glossary-name = 용어집 이름
translation-field-glossary-terms = 용어
translation-field-glossary-terms-placeholder = 줄마다 하나: 원문 = 번역
translation-mode-fast = 빠르게
translation-mode-faithful = 정확하게
translation-mode-hint = 빠르게는 한 번에 번역합니다. 정확하게는 각 세그먼트에 용어집을 적용합니다.
translation-glossary-new = 용어 추가
translation-glossary-none = 아직 용어집이 없습니다.
translation-glossary-required = 정확하게 모드에는 용어집 또는 하나 이상의 용어가 필요합니다.
translation-glossary-skipped = 건너뛴 줄: { $count }
translation-source-lang-auto = 자동 감지

# -----------------------------------------------------------------------------
# 동작
# -----------------------------------------------------------------------------
translation-action-detect = 언어 감지
translation-action-start = 초안 만들기
translation-action-translate = 번역
translation-action-cancel = 실행 취소
translation-action-approve = 버전 승인
translation-action-save = 저장
translation-action-restore = 복원
translation-action-create-glossary = 용어집 저장
translation-action-export-csv = CSV로 내보내기
translation-action-export-text = 텍스트로 내보내기

# -----------------------------------------------------------------------------
# 검토
# -----------------------------------------------------------------------------
translation-col-position = 위치
translation-col-source = 원문
translation-col-target = 번역
translation-col-status = 상태
translation-detected = 감지됨: { $language } ({ $confidence }%)
translation-detected-none = 언어가 아직 감지되지 않았습니다.
translation-approve-note = 승인 메모
translation-approve-note-placeholder = 무엇이 바뀌었는지 (기록용)
translation-meta-pair = { $source } → { $target }
translation-meta-version = 버전 { $version }
translation-meta-cost = 비용: { $cost } { $unit }
translation-unit-usd = USD

# -----------------------------------------------------------------------------
# 예산
# -----------------------------------------------------------------------------
translation-budget-unlimited = 예산: 무제한
translation-budget-left = 남은 예산: { $amount }
translation-budget-reached = 예산 소진

# -----------------------------------------------------------------------------
# 세그먼트 및 실행 상태
# -----------------------------------------------------------------------------
translation-status-pending = 대기 중
translation-status-translated = 번역됨
translation-status-edited = 편집됨
translation-status-draft = 초안
translation-status-approved = 승인됨
translation-run-queued = 대기열
translation-run-running = 실행 중
translation-run-done = 완료
translation-run-failed = 실패
translation-run-cancelled = 취소됨

# -----------------------------------------------------------------------------
# 알림 및 거부
# -----------------------------------------------------------------------------
translation-notice-started = 초안을 만들었습니다.
translation-notice-translating = 번역 중입니다. 각 세그먼트는 준비되는 대로 표시됩니다.
translation-notice-translated = 번역이 완료되었습니다.
translation-notice-approved = 버전을 승인했습니다.
translation-notice-restored = 버전을 복원했습니다.
translation-notice-saved = 세그먼트를 저장했습니다.
translation-notice-glossary = 용어집을 저장했습니다.
translation-empty-source = 먼저 번역할 텍스트를 붙여넣으세요.
translation-empty-glossary = 그 텍스트에서 용어 쌍을 읽을 수 없습니다.
translation-error-generic = 이 요청을 완료하지 못했습니다.
translation-error-access-denied = 이 번역 작업 공간에 액세스할 권한이 없습니다.
translation-error-no-provider = 이 봇에는 번역 제공자가 설정되어 있지 않습니다.
translation-error-budget = 이 실행의 번역 예산이 소진되었습니다.
translation-error-nothing-pending = 이 초안의 모든 세그먼트가 이미 번역되었습니다.

# -----------------------------------------------------------------------------
# 용어집 검토 (#3544)
# -----------------------------------------------------------------------------
translation-glossary-differences = 용어집 차이
translation-glossary-difference = { $source }은(는) { $target }이어야 합니다
translation-action-resolve = 용어 적용
translation-notice-resolved = 용어집 용어를 적용했습니다.
translation-error-difference = 이 용어집 차이는 더 이상 적용되지 않습니다.

# ---------------------------------------------------------------------------
# #3533-#3547 utility app interaction improvements
# ---------------------------------------------------------------------------
translation-next-unreviewed = 다음 미검토
translation-direction = { $source } → { $target }
translation-estimate-done = 대기 중인 유료 작업이 없습니다.
translation-estimate-usage = 예상 사용량: { $count }개 세그먼트에 약 { $tokens } 토큰
translation-review-complete = 검토 완료. 검토하지 않은 세그먼트가 남아 있지 않습니다.
translation-review-wrap = 검토 끝에 도달했습니다. 첫 번째 미검토 세그먼트로 돌아갑니다.
