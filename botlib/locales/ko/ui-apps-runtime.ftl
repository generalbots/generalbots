# =============================================================================
# General Bots — ko — App runtime strings
#
# Split from ui.ftl (#2087). English is the source of truth: author keys in
# botlib/locales/en/ and never define the same key in two files.
# =============================================================================

# Dashboards widget editing
dashboards-edit-widget = 위젯 편집
dashboards-widget-title = 제목
dashboards-widget-title-placeholder = 위젯 제목
dashboards-widget-type = 유형
dashboards-width = 폭
dashboards-height = 신장
dashboards-data-source = 데이터 소스
dashboards-x-axis = X축 필드
dashboards-y-axis = Y축 필드

# Office app chrome labels (i18n)
slides-sorter = 슬라이드 정렬
slides-title = 슬라이드
slides-undo-save-style-failed = 스타일 변경을 저장할 수 없습니다
slides-undo-delete-failed = 삭제를 저장할 수 없습니다
slides-undo-restore-failed = 요소를 복원할 수 없습니다
collab-undo-skipped = 공동 편집자가 이 항목을 변경하여 실행 취소하지 않았습니다.
collab-undo-other-worksheet = 이 변경은 다른 워크시트에 있습니다. 해당 시트에서 실행 취소하세요.
collab-undo-cell-gone = 해당 셀이 시트에 더 이상 없어 실행 취소하지 않았습니다.
collab-undo-other-slide = 이 변경은 다른 슬라이드에 있습니다. 해당 슬라이드를 열어 실행 취소하세요.
collab-undo-element-gone = 해당 요소가 슬라이드에 더 이상 없어 실행 취소하지 않았습니다.
collab-undo-other-deck = 이 변경은 다른 프레젠테이션에 있습니다. 해당 문서를 열어 실행 취소하세요.
collab-undo-partial = 내 변경만 실행 취소했습니다: 공동 편집자가 변경한 { $count }개는 유지됩니다.
collab-offline-queued = 오프라인 — 변경 사항은 다시 연결할 때 동기화됩니다.
collab-offline-synced = 다시 온라인 — 오프라인 변경 { $count }건을 병합했습니다.
docs-files = 파일
docs-panels = 패널
docs-outline = 개요
docs-styles = 스타일
docs-footnotes = 각주
docs-endnotes = 미주
docs-toc = 목차
docs-ai-panel = AI 패널
sheet-files = 파일
sheet-panels = 패널
sheet-font-family = 글꼴
sheet-font-size = 글꼴 크기
docs-font-family = 글꼴
docs-font-size = 글꼴 크기
slides-font-family = 글꼴
slides-font-size = 글꼴 크기
slides-font-identity-any = 글꼴
slides-font-identity-heading = 제목
slides-font-identity-body = 본문
slides-font-identity-mono = 고정폭
docs-no-documents-yet = 아직 문서가 없습니다. + 새로 만들기를 클릭하세요.
# #3866 — Docs startup: the file area announces progress and offers a way back.
docs-loading = 문서를 불러오는 중…
docs-auth-required = 문서를 열려면 다시 로그인하세요.
docs-sign-in = 로그인
docs-load-failed = 문서를 불러오지 못했습니다.
docs-retry = 다시 시도
docs-open-failed = 문서를 열지 못했습니다.
docs-reference-numbered = 참고 문헌 { $number }
docs-no-references-yet = 아직 참고 문헌이 없습니다. 아래에 추가한 다음 인용을 삽입하세요.
docs-presenting = 발표 중

# semantic i18n key (#2542)
templates-channel-notification = 알림

# semantic i18n key (#2542)
templates-create = 템플릿 만들기

# semantic i18n key (#2542)
templates-name-label = 템플릿 이름

# semantic i18n key (#2542)
templates-channel-label = 채널

# semantic i18n key (#2542)
templates-subject-label = 제목(이메일용)

# semantic i18n key (#2542)
templates-ai-prompt-label = AI 프롬프트(선택 사항)

# semantic i18n key (#2542)
templates-available-variables = 사용 가능한 변수

# semantic i18n key (#2542)
templates-preview-title = 템플릿 미리보기

# semantic i18n key (#2542)
project-loading-projects = 프로젝트 로드 중...

# semantic i18n key (#2542)
project-list-empty = 프로젝트를 찾을 수 없습니다

# semantic i18n key (#2542)
project-list-load-failed = 프로젝트를 불러오지 못했습니다

# semantic i18n key (#2542)
project-list-error = 프로젝트 로드 오류

# semantic i18n key (#2542)
project-list-retry = 다시 시도

# semantic i18n key (#2542)
project-list-session-expired = 세션이 만료되었습니다. 로그인하여 프로젝트를 확인하세요.

# semantic i18n key (#2542)
project-list-sign-in = 로그인

# semantic i18n key (#2542)
project-select-project-title = 프로젝트 선택

# semantic i18n key (#2542)
project-no-project-selected-status = 선택된 프로젝트 없음

# semantic i18n key (#2542)
project-no-project-selected-title = 선택된 프로젝트 없음

# semantic i18n key (#2542)
project-status-planning = 계획

# semantic i18n key (#2542)
project-status-not-started = 시작되지 않음

# semantic i18n key (#2542)
project-progress-label = 진행률:

# semantic i18n key (#2542)
project-action-comments = 💬 댓글

# semantic i18n key (#2542)
project-action-open = 📂 열기

# semantic i18n key (#2542)
project-action-export = ⬇ 내보내기

# semantic i18n key (#3698)
project-import-mpp-unsupported = 기본 Microsoft Project(.mpp) 파일은 여기에서 읽을 수 없습니다. Microsoft Project에서 파일 > 다른 이름으로 저장 > XML을 선택한 다음 다시 열기를 선택하세요. 프로젝트가 생성되지 않았습니다.
project-import-choose-xml = XML 선택
project-import-mpp-action = Microsoft Project (.mpp)
project-import-mpp-help = Microsoft Project 2010 이상은 직접 열 수 있습니다. 이전 버전은 파일 > 다른 이름으로 저장 > XML을 사용하세요.
project-export-mpp-unavailable = 이 빌드에서는 Microsoft Project(.mpp) 네이티브 저장을 사용할 수 없습니다. 대신 프로젝트를 XML(.xml)로 내보내세요. 아무것도 덮어쓰지 않았습니다.
project-export-mpp-action = Microsoft Project 사본(.mpp) 저장
project-export-save-copy-anyway = 그래도 사본 저장
project-export-overwrite-refused = 네이티브 Microsoft Project 저장 충실도를 확인할 수 없어 덮어쓰기 요청이 거부되었습니다. 원본 파일은 변경되지 않았습니다. 사본을 저장하거나 프로젝트를 XML로 내보내세요.
project-export-xml-action = 프로젝트 XML로 내보내기
project-export-unsupported-fields = {count}개 필드를 완전한 충실도로 저장할 수 없습니다: {fields}. 사본을 저장하거나 프로젝트를 XML로 내보내세요.
project-export-original-action = 원본 파일 다운로드
project-export-original-title = 업로드된 원본 파일 다운로드(편집되지 않음)
project-export-original-unavailable = 이 프로젝트에는 업로드된 원본 파일이 보관되지 않았습니다. 대신 프로젝트를 XML(.xml)로 내보내세요. 편집된 .mpp 파일은 작성되지 않았습니다.
project-export-original-corrupt = 보관된 원본 파일이 무결성 검사를 통과하지 못해 다운로드되지 않습니다. 대신 프로젝트를 XML(.xml)로 내보내세요.
project-task-xml-rename-title = 보관된 프로젝트 XML에서 이름 변경
project-task-xml-rename-label = 새 작업 이름
project-task-xml-rename-action = 이름 변경 및 XML 보존
project-task-xml-rename-success = 보관된 프로젝트 XML에서 이름을 변경했습니다. 해당 Name 부분만 변경되었습니다(리비전 {revision}).
project-task-xml-rename-failed = 바이트 보존 XML 이름 변경이 거부되었습니다: {error}. 작업이나 원본 바이트는 변경되지 않았습니다.
project-task-xml-rename-unavailable = 이 프로젝트에는 직접 패치할 보관된 프로젝트 XML이 없습니다. 작업은 프로젝트 모델에서 이름을 변경할 수 있지만 내보낸 XML은 다시 생성됩니다.
project-task-xml-rename-fallback-action = 프로젝트 모델에서만 이름 변경
project-task-xml-rename-fallback-success = 프로젝트 모델에서 작업 이름을 변경했습니다. 내보낸 프로젝트 XML은 다시 생성되며 바이트 단위로 보존되지 않습니다.
project-export-preserved-action = 보존된 프로젝트 XML 다운로드
project-export-preserved-unavailable = 현재 프로젝트 리비전과 일치하는 최신 바이트 보존 XML 후보가 없습니다. 대신 프로젝트 XML을 내보내 문서를 다시 생성하세요.
project-export-regenerated-xml-action = 재생성된 프로젝트 XML 내보내기
project-import-mpp-version-unsupported = 이 파일은 {version}입니다. Microsoft Project 2010 이상만 직접 읽을 수 있습니다. Microsoft Project에서 파일 > 다른 이름으로 저장 > XML을 선택하세요. 프로젝트가 생성되지 않았습니다.
project-import-mpp-password = 이 Microsoft Project(.mpp) 파일은 암호로 보호되어 있어 내용을 읽을 수 없습니다. Microsoft Project에서 암호를 제거한 후 다시 시도하거나 XML로 저장하세요. 프로젝트가 생성되지 않았습니다.

# semantic i18n key (#2542)
project-zoom-quarter = 분기

# semantic i18n key (#2542)
project-fit-to-screen = 화면에 맞추기

# semantic i18n key (#2542)
project-col-task-name = 작업 이름

# semantic i18n key (#2542)
project-col-duration = 기간

# semantic i18n key (#2542)
project-col-progress = 진행률

# semantic i18n key (#2542)
project-col-assignee = 담당자

# semantic i18n key (#2542)
project-select-to-view-tasks = 작업을 보려면 프로젝트를 선택하세요

# semantic i18n key (#2542)
project-no-tasks-to-display = 표시할 작업이 없습니다

# semantic i18n key (#2542)
project-select-to-view-timeline = 타임라인을 보려면 프로젝트를 선택하세요

# semantic i18n key (#2542)
project-select-from-sidebar = 사이드바에서 프로젝트를 선택하거나 새 프로젝트를 만드세요

# semantic i18n key (#2542)
project-select-task-details = 세부 정보를 보려면 작업을 선택하세요

# semantic i18n key (#2542)
campaign-wizard-step-channel = 채널

# semantic i18n key (#2542)
campaign-wizard-audience = 대상

# semantic i18n key (#2542)
campaign-wizard-schedule = 일정

# semantic i18n key (#2542)
campaign-wizard-review = 검토

# semantic i18n key (#2542)
campaign-wizard-choose-channels = 채널 선택

# semantic i18n key (#2542)
campaign-wizard-channels-hint = 멀티채널 발송은 채널별로 병렬 전송됩니다.

# semantic i18n key (#2542)
campaign-wizard-channel-push = 푸시

# semantic i18n key (#2542)
campaign-wizard-campaign-name = 캠페인 이름

# semantic i18n key (#2542)
campaign-wizard-saved-list = 저장된 목록

# semantic i18n key (#2542)
campaign-wizard-dynamic-segment = 동적 세그먼트

# semantic i18n key (#2542)
campaign-wizard-tag-filter = 태그 필터

# semantic i18n key (#2542)
campaign-wizard-list-segment = 목록 / 세그먼트

# semantic i18n key (#2542)
campaign-wizard-all-contacts = 모든 연락처

# semantic i18n key (#2542)
campaign-wizard-vip-customers = VIP 고객

# semantic i18n key (#2542)
campaign-wizard-recent-leads = 최근 리드

# semantic i18n key (#2542)
campaign-wizard-estimated-reach = 예상 도달 범위

# semantic i18n key (#2542)
campaign-wizard-estimated-contacts = —개 연락처

# semantic i18n key (#2542)
campaign-wizard-generate-copy-ai =  AI로 문구 생성

# semantic i18n key (#2542)
campaign-wizard-ai-image-instagram =  AI 이미지(Instagram)

# semantic i18n key (#2542)
campaign-wizard-ai-video-script =  AI 비디오 스크립트

# semantic i18n key (#2542)
campaign-wizard-manual-template =  수동 / 템플릿

# semantic i18n key (#2542)
campaign-wizard-ai-prompt = AI 프롬프트

# semantic i18n key (#2542)
campaign-wizard-template = 템플릿

# semantic i18n key (#2542)
campaign-wizard-template-promo = 프로모션

# semantic i18n key (#2542)
campaign-wizard-template-newsletter = 뉴스레터

# semantic i18n key (#2542)
campaign-wizard-template-event-invite = 이벤트 초대

# semantic i18n key (#2542)
campaign-wizard-mode = 모드

# semantic i18n key (#2542)
campaign-wizard-send-now = 지금 보내기

# semantic i18n key (#2542)
campaign-wizard-at-specific-time = 지정 시간에

# semantic i18n key (#2542)
campaign-wizard-drip-sequence = 드립 시퀀스

# semantic i18n key (#2542)
campaign-wizard-when = 시간

# semantic i18n key (#2542)
campaign-wizard-timezone-sao-paulo = 아메리카/상파울루

# semantic i18n key (#2542)
campaign-wizard-timezone-new-york = 아메리카/뉴욕

# semantic i18n key (#2542)
campaign-wizard-timezone-lisbon = 유럽/리스본

# semantic i18n key (#2542)
campaign-wizard-channels = 채널

# semantic i18n key (#2542)
campaign-wizard-launch-campaign = 캠페인 시작

# semantic i18n key (#2542)
campaigns-loading = 캠페인 로드 중…

# semantic i18n key (#2542)
campaigns-unavailable = 캠페인을 사용할 수 없음

# semantic i18n key (#2542)
campaigns-email-filter = 📧 이메일

# semantic i18n key (#2542)
campaigns-instagram-filter = 📸 Instagram

# semantic i18n key (#2542)
campaigns-facebook-filter = 📘 Facebook

# semantic i18n key (#2542)
campaigns-table-campaign = 캠페인

# semantic i18n key (#2542)
campaigns-table-delivered = 전달됨

# semantic i18n key (#2542)
campaigns-table-opened = 열람됨

# semantic i18n key (#2542)
campaigns-table-clicked = 클릭됨

# semantic i18n key (#2542)
campaigns-table-replied = 응답됨
campaigns-table-suppressed = 억제됨
campaigns-table-failed = 실패
campaigns-table-pending = 대기 중
campaigns-table-queued = 대기열

# semantic i18n key (#2542)
campaigns-new-list = 새 목록

# semantic i18n key (#2542)
campaigns-loading-lists = 목록 로드 중...

# semantic i18n key (#2542)
campaigns-new-template = 새 템플릿

# semantic i18n key (#2542)
campaigns-loading-templates = 템플릿 로드 중...

# semantic i18n key (#2542)
campaigns-publish-campaign-title = 🚀 캠페인 게시

# semantic i18n key (#2542)
campaigns-recipient-list = 수신자 목록

# semantic i18n key (#2542)
campaigns-whatsapp-business = WhatsApp Business
campaigns-whatsapp-channels-unsupported = WhatsApp Business 메시지는 선택한 수신자 목록과 설정된 전송 방식을 사용합니다. WhatsApp 채널 게시 기능은 지원되지 않습니다.

campaigns-instagram-feed-post =  📸 Instagram(피드 게시물)

# semantic i18n key (#2542)
campaigns-publishing = 게시 중…

# semantic i18n key (#2542)
campaigns-publish-btn = 🚀 게시
# #3078 — publish totals must name every counter, not only sent/failed.
campaigns-edit-title = 캠페인 편집
campaigns-create-title = 캠페인 만들기
campaigns-published-totals = 게시됨: { $channels }에서 전송 { $sent }, 실패 { $failed }, 건너뜀 { $skipped }.
campaigns-published-errors = 제공자가 없습니다: { $channels }. 해당 채널에서는 아무것도 전송되지 않았습니다.
campaigns-published-unavailable = 채널을 사용할 수 없습니다: { $channels }. 해당 채널에서는 아무것도 전송되지 않았습니다. 전송 트랜스포트를 설정하고 다시 시도하세요.

# semantic i18n key (#2542)
campaigns-ai-image-generator = 🖼 AI 이미지 생성기

# semantic i18n key (#2542)
campaigns-prompt = 프롬프트

# semantic i18n key (#2542)
campaigns-style = 스타일

# semantic i18n key (#2542)
campaigns-no-style = 스타일 없음

# semantic i18n key (#2542)
campaigns-photorealistic = 포토리얼리스틱

# semantic i18n key (#2542)
campaigns-minimalist = 미니멀리스트

# semantic i18n key (#2542)
campaigns-vibrant = 생동감 있는

# semantic i18n key (#2542)
campaigns-generating = 생성 중…

# semantic i18n key (#2542)
campaigns-generate-image-btn = 🖼 생성

# semantic i18n key (#2542)
campaigns-ai-content-writer = ✨ AI 콘텐츠 작성기

# semantic i18n key (#2542)
campaigns-goal = 목표

# semantic i18n key (#2542)
campaigns-persuasive = 설득력 있는

# semantic i18n key (#2542)
campaigns-length = 길이

# semantic i18n key (#2542)
campaigns-short = 짧게

# semantic i18n key (#2542)
campaigns-long = 길게

# semantic i18n key (#2542)
campaigns-generating-with-ai = AI로 생성 중…

# semantic i18n key (#2542)
campaigns-generate-btn = ✨ 생성

# semantic i18n key (#2542)
campaigns-list-name = 목록 이름

# semantic i18n key (#2542)
campaigns-static = 정적

# semantic i18n key (#2542)
campaigns-dynamic-query-based = 동적(쿼리 기반)

# semantic i18n key (#2542)
campaigns-segment-query-optional = 세그먼트 쿼리(선택 사항)

# semantic i18n key (#2542)
campaigns-create-list = 목록 만들기

# semantic i18n key (#2542)
hr-management-title = 인사 관리

hr-dashboard-cycle = 평가 주기
hr-dashboard-source-updated = 원본 데이터 업데이트
hr-dashboard-on-leave = 휴가 중
hr-sync-incomplete = 인사 대시보드 응답이 불완전합니다.
hr-cycle-unconfigured = 활성 평가 주기가 없습니다(구성되지 않음)
hr-refreshed-label = 확인됨
hr-sync-denied-data = 액세스가 거부되었습니다 — 마지막으로 승인된 데이터를 표시합니다.
hr-sync-denied = 액세스가 거부되었습니다 — HR 데이터에는 승인된 역할이 필요합니다.
hr-sync-stale = 오래된 데이터 — 새로 고침에 실패했습니다. 마지막으로 로드된 데이터를 표시합니다.
hr-sync-error = 사용할 수 없음 — HR 데이터를 로드할 수 없습니다.
hr-sync-partial = 일부만 — 일부 HR 데이터를 로드할 수 없습니다. 합계가 불완전할 수 있습니다.

# semantic i18n key (#2542)
hr-tab-recruitment = 채용

# semantic i18n key (#2542)
hr-tab-attendance = 근태

# semantic i18n key (#2542)
hr-tab-payroll = 급여

# semantic i18n key (#2542)
hr-tab-benefits = 복리후생

# semantic i18n key (#2542)
hr-stat-headcount = 인원수

# semantic i18n key (#2542)
hr-stat-on-leave-today = 오늘 휴가

# semantic i18n key (#2542)
hr-stat-open-requisitions = 채용 공고

# semantic i18n key (#2542)
hr-stat-pending-reviews = 대기 중인 평가

# semantic i18n key (#2542)
hr-stat-turnover-90d = 이직률(90일)

# semantic i18n key (#2542)
hr-employee-directory = 직원 디렉터리

# semantic i18n key (#2542)
hr-add-employee = 직원 추가

# semantic i18n key (#2542)
hr-filter-all-departments = 모든 부서

# semantic i18n key (#2542)
hr-dept-engineering = 엔지니어링

# semantic i18n key (#2542)
hr-status-on-leave = 휴가 중

# semantic i18n key (#2542)
hr-status-terminated = 퇴사

# semantic i18n key (#2542)
hr-filter-all-locations = 모든 위치

# semantic i18n key (#2542)
hr-location-remote = 원격

# semantic i18n key (#2542)
hr-field-hire-date = 입사일

# semantic i18n key (#2542)
hr-field-employment-type = 고용 형태

# semantic i18n key (#2542)
hr-employment-full-time = 정규직

# semantic i18n key (#2542)
hr-employment-part-time = 파트타임

# semantic i18n key (#2542)
hr-employment-contractor = 계약직

# semantic i18n key (#2542)
hr-employment-intern = 인턴

# semantic i18n key (#2542)
hr-job-postings = 내부 공석

# semantic i18n key (#2542)
hr-post-job = 내부 공석 추가

# semantic i18n key (#2542)
hr-pipeline-overview = 파이프라인 개요

# #4441 — internal vacancies and truthful pipeline states
hr-internal-vacancies = 내부 공석
hr-add-internal-vacancy = 내부 공석 추가
hr-internal-vacancies-empty = 저장된 내부 공석이 아직 없습니다.
hr-vacancies-unavailable = 내부 공석을 불러올 수 없습니다.
hr-vacancy-internal = 내부
hr-vacancy-candidates = 후보자 { $count }명
hr-vacancy-view-details = 공고 보기: { $title }
hr-vacancy-opened = 개시일: { $date }
hr-vacancy-opened-label = 개시일
hr-vacancy-status-open = 모집 중
hr-vacancy-status-closed = 마감
hr-vacancy-details = 내부 공석 세부 정보
hr-vacancy-visibility = 공개 범위
hr-vacancy-public-posting = 공개 공고
hr-vacancy-public-unavailable = 사용할 수 없습니다. 이 화면은 내부 공석만 저장하며 공개 채용 페이지가 없습니다.
hr-vacancy-applications = 지원 파이프라인
hr-vacancy-applications-unavailable = 사용할 수 없습니다. 내부 공석에는 지원 단계가 저장되지 않으며, 가져온 연락처와 검토 결정은 지원으로 집계되지 않습니다.
hr-internal-vacancy-note = 내부 HR 추적용으로만 저장됩니다. 공개 채용 페이지나 외부 알림은 생성되지 않습니다.
hr-vacancy-title-label = 공석 제목
hr-vacancy-select-department = 부서 선택
hr-vacancy-title-required = 공석 제목을 입력하세요.
hr-vacancy-department-required = 부서를 선택하세요.
hr-save-internal-vacancy = 내부 공석 저장
hr-vacancy-saved = 내부 공석이 저장되었습니다.
hr-vacancy-save-failed = 내부 공석을 저장할 수 없습니다.
hr-vacancy-not-found = 공석 세부 정보를 사용할 수 없습니다. 목록을 새로 고치세요.
hr-pipeline-applied = 지원
hr-pipeline-screening = 서류 검토
hr-pipeline-interview = 면접
hr-pipeline-hired = 채용
hr-pipeline-unavailable-note = 내부 공석에는 지원 단계가 저장되지 않습니다. 가져온 연락처와 검토 결정은 지원으로 집계되지 않습니다.
hr-pipeline-partial-note = 저장된 데이터가 없는 단계는 사용할 수 없음으로 표시됩니다.
hr-pipeline-load-failed-note = 채용 데이터를 불러올 수 없어 파이프라인 수를 사용할 수 없습니다.
hr-dept-hr = 인사

# semantic i18n key (#2542)
hr-todays-attendance = 오늘 출근 현황

# semantic i18n key (#2542)
hr-col-employee = 직원

# semantic i18n key (#2542)
hr-col-clock-in = 출근

# semantic i18n key (#2542)
hr-col-clock-out = 퇴근

# semantic i18n key (#2542)
hr-col-hours = 시간

# semantic i18n key (#2542)
hr-department-summary = 부서 요약

# semantic i18n key (#2542)
hr-review-cycles = 평가 주기

# semantic i18n key (#2542)
hr-start-new-cycle = 새 주기 시작

# semantic i18n key (#2542)
hr-goal-completion = 목표 달성

# semantic i18n key (#2542)
hr-payroll-runs = 급여 실행

# semantic i18n key (#2542)
hr-run-payroll = 급여 실행

# semantic i18n key (#2542)
hr-col-period = 기간

# semantic i18n key (#2542)
hr-col-gross = 총액

# semantic i18n key (#2542)
hr-col-taxes = 세금

# semantic i18n key (#2542)
hr-benefits-enrollment = 복리후생 등록

# semantic i18n key (#2542)
hr-col-plan = 플랜

# semantic i18n key (#2542)
hr-col-enrolled = 등록됨

# semantic i18n key (#2542)
hr-col-monthly-cost = 월 비용

# semantic i18n key (#2542)
hr-training-certifications = 교육 및 자격증

# semantic i18n key (#2542)
hr-add-course = + 과정 추가

# semantic i18n key (#2542)
hr-col-course = 과정

# semantic i18n key (#2542)
hr-col-duration = 기간

# semantic i18n key (#2542)
hr-col-assigned = 할당됨

# semantic i18n key (#2542)
hr-analytics-title = 인사 분석

# semantic i18n key (#2542)
hr-report-headcount-by-department = 부서별 인원수

# semantic i18n key (#2542)
hr-report-attrition-12m = 이직률(12개월)

# semantic i18n key (#2542)
hr-report-time-to-hire = 채용 소요 시간

# semantic i18n key (#2542)
hr-report-compensation-distribution = 보상 분포

# semantic i18n key (#2542)
templates-search-placeholder = 템플릿 검색...
templates-name-placeholder = 예: 환영 이메일
templates-subject-placeholder = 예: {{company}}에 오신 것을 환영합니다!
templates-body-placeholder = 여기에 메시지를 작성하세요. {{contact.name}}, {{company}} 등을 사용할 수 있습니다.
templates-ai-prompt-placeholder = AI가 콘텐츠를 생성하는 방법을 설명하세요...

# semantic i18n key (#2542)
project-search-placeholder = 프로젝트 검색...

# semantic i18n key (#2542)
docs-font-size-placeholder = 12 pt

# semantic i18n key (#2542)
hr-search-employees-placeholder = 직원 검색...
hr-manager-placeholder = 관리자 이름 또는 이메일

# semantic i18n key (#2542)
dashboards-loading = 대시보드 로딩 중

# semantic i18n key (#2542)
dashboards-query-results = 쿼리 결과
# semantic i18n key (#2542)
campaign-wizard-campaign-name-placeholder = 2026 봄 세일
campaign-wizard-ai-prompt-placeholder = 캠페인 목표, 톤, 핵심 제안을 설명하세요…
campaigns-img-prompt-placeholder = 예: 현대적인 카페 내부, 따뜻한 조명, 나무 테이블 위 제품, Instagram용 4:5 세로 구도
campaigns-ai-goal-placeholder = 예: 이번 주말 재구매 고객에게 20% 할인 안내
campaigns-ai-audience-placeholder = 예: 기술에 관심 있는 25~40세 기존 고객
campaigns-list-name-placeholder = 예: 뉴스레터 구독자
campaigns-segment-query-placeholder = 예: status = 'active' AND country = 'BR'
# semantic i18n key (#2542)
dashboards-width-placeholder = 4
dashboards-height-placeholder = 2
dashboards-x-axis-placeholder = 날짜
dashboards-y-axis-placeholder = 값
# semantic i18n key (#2542)
campaigns-list-name-required = 목록 이름은 필수입니다
campaigns-failed-save-list = 목록을 저장하지 못했습니다
campaigns-delete-list-confirm = 이 목록을 삭제하시겠습니까?
campaigns-failed-delete-list = 목록을 삭제하지 못했습니다
campaigns-no-lists-yet = 아직 목록이 없습니다 — 첫 번째 목록을 만드세요.
campaigns-members = 명
campaigns-failed-load-lists = 목록을 불러오지 못했습니다
campaigns-template-name-required = 템플릿 이름은 필수입니다
campaigns-failed-save-template = 템플릿을 저장하지 못했습니다
campaigns-delete-template-confirm = 이 템플릿을 삭제하시겠습니까?
campaigns-failed-delete-template = 템플릿을 삭제하지 못했습니다
campaigns-no-templates-yet = 아직 템플릿이 없습니다 — 첫 번째 템플릿을 만드세요.
campaigns-failed-load-templates = 템플릿을 불러오지 못했습니다
# semantic i18n key (#2542)
dashboards-widget-kpi-card = KPI 카드
dashboards-widget-map = 지도
dashboards-widget-embed = 임베드
dashboards-widget-filter = 필터
dashboards-widget-date-range = 날짜 범위
# semantic i18n key (#2542)
sheet-formula-placeholder = 값 또는 수식을 입력하세요

# semantic i18n key (#2542)
slides-files = 파일

canvas-clear = 캔버스 지우기

project-dependency-lag-days = 지연 일수
project-critical-task = 중요
project-dependency-lag = 지연 { $days }

project-more-actions = 추가 작업
project-action-details = 세부 정보
project-view-label = 보기
project-view-gantt = 간트
project-view-timeline = 타임라인
project-view-list = 목록
project-view-board = 보드
project-view-resources = 리소스
project-mobile-actions = 프로젝트 작업

player-seek-back-10 = 10초 뒤로
player-play-pause = 재생/일시정지
player-seek-forward-10 = 10초 앞으로
player-loop = 반복
viewer-zoom-in = 확대
viewer-zoom-out = 축소
code-line-numbers = 줄 번호
code-word-wrap = 줄 바꿈

# Artifact download (#2542)
artifact-drawing-not-started = 그리기가 아직 시작되지 않았습니다.

# Shared app kit toasts (#2521)
app-kit-api-error = API 오류
app-kit-download-complete = 다운로드 완료
app-kit-download-failed = 다운로드 실패

# ============================================================================
# Tasks quick-intent result card strings (#2838)
# ============================================================================
tasks-intent-processing = 요청을 처리하는 중...
tasks-intent-done = 완료!
tasks-intent-open-app = 앱 열기 →
tasks-intent-task-id = 작업 ID:
tasks-intent-error = 문제가 발생했습니다
tasks-intent-failed = 응답을 처리하지 못했습니다

docs-export-degraded = 표/차트 없이 내보냄: 원본 데이터를 사용할 수 없음 ({count}개 건너뜀)

# ── Completed translations (issue #2970) ──
analytics-aging-report = 미수금 노후화 보고서
analytics-ai-resolution = AI 해결률
analytics-billing-reports = 청구 보고서
analytics-cases-category = 범주별 사례
analytics-cases-priority = 우선순위별 미해결 사례
analytics-xrm-reports = XRM 보고서
analytics-lead-conversion = 리드 전환율
analytics-monthly-revenue = 월간 수익
analytics-payment-history = 결제 내역
analytics-resolution-time = 해결 시간 (평균)
analytics-revenue-summary = 수익 요약
analytics-sales-forecast = 판매 예측
analytics-sales-pipeline = 판매 파이프라인
analytics-support-reports = 고객 지원 보고서
analytics-won-lost = 수주/실주 분석
assistant-rows-chars = 문자
assistant-rows-items = 항목
assistant-rows-read = 읽기
assistant-rows-results = 결과
assistant-rows-sources = 출처
campaign-new = 새 캠페인
campaigns-all = 모니터
campaigns-lists = 목록
campaigns-templates = 템플릿
campaigns-title = 캠페인 스튜디오
canvas-clear-confirm = 모든 요소를 지우시겠습니까?
canvas-collaborate = 공유
canvas-export = 내보내기
canvas-export-title = 캔버스 내보내기
canvas-redo = 다시 실행 (Ctrl+Y)
canvas-saved = 저장됨
canvas-saved-local = 저장됨 (로컬)
canvas-share-copied = 공유 링크가 클립보드에 복사되었습니다
canvas-share-link = 공유 링크: {url}
canvas-undo = 실행 취소 (Ctrl+Z)
xrm-orders-empty = 아직 주문이 없습니다
xrm-orders-error = 주문을 불러올 수 없습니다.
xrm-quotes-empty = 아직 견적이 없습니다
xrm-quotes-error = 견적을 불러올 수 없습니다.
dashboards-add-data-source = 데이터 소스 추가
dashboards-add-source = 데이터 소스 추가
dashboards-add-widget = 위젯 추가
dashboards-all-sources = 모든 데이터 소스
dashboards-analyzing = 데이터를 분석하고 있습니다...
dashboards-api-key = API 키
dashboards-api-url = API URL
dashboards-apis = API
dashboards-ask-data = 데이터에 대해 질문하세요
dashboards-blank = 비어 있음
dashboards-charts = 차트
dashboards-connection-string = 연결 문자열
dashboards-content = 내용
dashboards-create = 새 대시보드
dashboards-create-title = 새 대시보드 만들기
dashboards-custom-range = 사용자 지정 범위
dashboards-data-display = 데이터 표시
dashboards-data-sources = 데이터 소스
dashboards-database = 데이터베이스
dashboards-databases = 데이터베이스
dashboards-description = 설명
dashboards-description-placeholder = 이 대시보드가 보여주는 내용을 설명하세요...
dashboards-file-url = 파일 URL 또는 경로
dashboards-files = 파일
dashboards-filter-all = 모든 대시보드
dashboards-filter-finance = 재무
dashboards-filter-hr = 인사
dashboards-filter-marketing = 마케팅
dashboards-filter-operations = 운영
dashboards-filter-sales = 판매
dashboards-filters = 필터
dashboards-host = 호스트
dashboards-internal = 내부
dashboards-last-30d = 최근 30일
dashboards-last-7d = 최근 7일
dashboards-last-90d = 최근 90일
dashboards-last-year = 작년
dashboards-layout = 레이아웃
dashboards-layout-12col = 12열
dashboards-layout-4col = 4열
dashboards-layout-6col = 6열
dashboards-marketing-template = 마케팅
dashboards-my-dashboards = 내 대시보드
dashboards-name = 이름
dashboards-name-placeholder = 내 대시보드
dashboards-operations-template = 운영
dashboards-password = 비밀번호
dashboards-port = 포트
dashboards-public = 대시보드 공개
dashboards-query-placeholder = 예: 지난 분기 지역별 판매를 보여줘...
dashboards-sales-template = 판매
dashboards-search-placeholder = 대시보드 검색...
dashboards-select-type = 유형 선택...
dashboards-shared = 나와 공유됨
dashboards-source-description = 설명
dashboards-source-description-placeholder = 선택적 설명...
dashboards-source-name = 이름
dashboards-source-name-placeholder = 내 데이터베이스
dashboards-source-type = 유형
dashboards-start-from = 시작 위치
dashboards-tags = 태그
dashboards-tags-placeholder = 판매, 마케팅
dashboards-templates = 템플릿
dashboards-test-connection = 연결 테스트
dashboards-title = 대시보드
dashboards-today = 오늘
dashboards-use-ssl = SSL 사용
dashboards-username = 사용자 이름
dashboards-warehouses = 클라우드 데이터 웨어하우스
docs-comment = 댓글
docs-compare-failed = 비교 실패: {error}
docs-compare-ids-required = 두 문서 ID가 모두 필요합니다.
docs-compare-no-differences = 차이점이 없습니다.
docs-compare-running = 비교 중...
docs-export-replacements = 적용된 바꾸기: {count}
docs-open-from-drive-failed = 드라이브에서 열지 못했습니다: {error}
docs-opened-from-drive = 드라이브에서 열림
docs-page-count = {count}페이지
docs-references = 참조
docs-status-offline = 오프라인
docs-status-online = 온라인
docs-word-count = {count}단어
paper-clear-confirm = 모든 메모를 지우시겠습니까?
paper-empty-warning = 먼저 메모를 작성해 주세요!
paper-error = 오류
paper-no-actions = 선택된 작업이 없습니다!
paper-synced = 동기화됨
project-create-failed = 프로젝트를 만들지 못했습니다: {error}
project-create-task-failed = 작업을 만들지 못했습니다
project-critical-path = 중요 경로 표시
project-dependency-add-failed = 종속성을 추가하지 못했습니다
project-dependency-remove-failed = 종속성을 제거하지 못했습니다
project-empty-tasks = 이 프로젝트에 작업이 없습니다
project-empty-tasks-found = 작업을 찾을 수 없습니다
project-empty-tasks-short = 작업 없음
project-error = 오류: {error}
project-export-failed = 내보내기 실패: {error}
project-import-failed = 가져오기 실패: {error}
project-milestones = 이정표 표시
project-name-required = 프로젝트 이름을 입력하세요
project-resources-empty = 이 프로젝트에 할당된 리소스가 없습니다
project-resources-error = 리소스를 불러오는 중 오류 발생
# #4088 — 리소스 초과 부하 시뮬레이션
project-load-title = 리소스 부하
project-load-hint = 임시 미리보기 — 저장되지 않습니다
project-load-total-over = 총 초과 부하
project-load-over-days = 용량 초과 일수
project-load-missing = 누락된 추정치
project-load-hours = { $hours }시간
project-load-resource = 리소스
project-load-day = 일
project-load-assigned = 할당됨
project-load-available = 사용 가능
project-load-over = 초과
project-load-tasks = 작업
project-load-empty = 시뮬레이션할 날짜별 공수가 없습니다. 할당에 시간을 추가하면 부하가 표시됩니다.
project-load-table-caption = 담당자별 일별 부하
project-load-reason-holiday = 휴일
project-load-reason-time-off = 휴가
project-load-reason-weekend = 비근무일
project-load-candidate = 기여 할당
project-load-target = 이동 대상
project-load-preview-action = 이동 미리보기
project-load-discard = 미리보기 버리기
project-load-select-empty = 이동할 초과 할당이 없습니다
project-load-status-feasible = 실행 가능
project-load-status-overload = 여전히 초과 부하
project-load-status-blocked = 종속성으로 차단됨
project-load-status-delay = 마일스톤 지연
project-load-status-unknown = 알 수 없음 — 추정치 누락
project-load-status-cycle = 종속성 순환으로 차단됨
project-load-status-invalid = 미리보기할 수 없습니다
project-load-preview-title = 임시 이동
project-load-milestone = 마일스톤
project-load-contractual-milestone = 계약 마일스톤
project-load-load-line = 영향받는 날의 초과 부하
project-load-violation = { $task }은(는) { $requested }에 시작할 수 없습니다: { $predecessor }은(는) { $required }에 종료됩니다.
project-load-snapped = 대상 날짜가 근무일이 아닙니다. 가장 가까운 근무일을 사용했습니다.
project-load-critical-changed = 중요 경로가 변경되었습니다.
project-load-impacted = 영향받는 작업
project-load-task = 작업
project-load-before = 이전
project-load-after = 이후
project-load-stale = 프로젝트가 변경되어 이 미리보기가 삭제되었습니다.

# #4292 — whole-schedule resource leveling
project-load-level-action = 자원 평준화
project-load-level-allow-reassign = 재배정 허용
project-load-level-allow-overtime = 초과 근무 허용
project-load-level-allow-splitting = 분할 허용
project-load-level-preserve-deadlines = 기한 유지
project-load-level-title = 제안된 평준화
project-load-level-before-total = 이전 초과
project-load-level-after-total = 이후 초과
project-load-level-moves = 제안된 이동
project-load-level-milestones = 영향받는 마일스톤
project-load-level-none = 평준화할 초과 부하가 없습니다.
project-load-level-pinned = 고정됨
project-load-level-pin = 고정
project-load-level-reject = 거부
project-load-level-task = 작업
project-load-level-owner = 담당자
project-load-level-original = 원본
project-load-level-proposed = 제안
project-load-finish = 완료
project-load-level-daily-hours = 일일 시간
project-load-level-float = 여유
project-load-level-reason = 이유
project-load-level-unresolved = 미해결 병목
project-load-level-scarce-role = 부족 역할: { $role }
project-load-level-feasible = 초과 부하 해결됨
project-load-level-infeasible = 불가능으로 증명됨
project-load-level-limit = 시간 제한으로 검색 중단
project-load-level-shift-reason = { $float }일 여유 내에서 { $date }(으)로 이동하여 { $day }의 { $hours } 초과 부하를 해소했습니다.
project-load-level-reassign-reason = 날짜 변경 없이 자격 있는 { $resource }에게 재배정하여 { $day }의 { $hours } 초과 부하를 해소했습니다.
project-load-level-unresolved-reason = { $resource }은(는) { $start }..{ $end }에 { $hours } 용량 초과가 남아 있습니다.
project-load-level-alt-unlock = 잠긴 작업을 해제하거나 초과 근무, 자격 있는 인력 추가 또는 기한 연장을 고려하세요.
project-load-level-alt-role = 부족 역할: { $role }.
project-load-level-explanation = 초과 { $before } → { $after }; { $count }개 이동.
project-load-level-explanation-unresolved = 초과 { $before } → { $after }; { $count }개 미해결 병목.
project-resources-failed = 리소스를 불러오지 못했습니다
project-select-project-first = 먼저 프로젝트를 선택하세요
project-select-project-resources = 리소스를 보려면 프로젝트를 선택하세요
project-task-name-required = 작업 이름을 입력하세요
project-task-not-found = 작업을 찾을 수 없습니다
project-title = 프로젝트
sheet-advanced-ranges = 고급 작업
sheet-ai-assistant = AI 비서
sheet-ai-close = 비서 닫기
sheet-ai-panel = 시트 비서
sheet-ai-proposal = 제안된 변경
sheet-ai-discard = 취소
sheet-ai-refresh-proposal = 제안 새로 고침
sheet-ai-empty-cell = (비어 있음)
sheet-ai-stale-preview = 제안을 기다리는 동안 셀이 변경되었습니다. 적용하기 전에 새로 고치세요.
sheet-ai-applying = 제안된 변경을 적용하는 중…
sheet-ai-applied = 변경이 적용되었습니다.
sheet-ai-apply-failed = 변경이 저장되지 않았습니다. 다시 시도하세요.
sheet-ai-undo-failed = 변경을 취소할 수 없습니다. 다시 시도하세요.
sheet-ai-undone = 변경이 취소되었습니다.
sheet-ai-discarded = 제안이 취소되었습니다.
sheet-ai-unsupported = 도우미가 이 대화상자에서 적용할 수 없는 변경을 제안했습니다.
sheet-ai-invalid-proposal = 도우미의 제안을 읽을 수 없습니다.
sheet-array-formulas = 배열 수식
sheet-bold = 굵게
sheet-charts = 차트
sheet-comments = 댓글
sheet-conditional-format = 조건부 서식
sheet-custom-format = 사용자 지정 숫자 서식
sheet-data-validation = 데이터 유효성 검사
sheet-external-links = 외부 링크
sheet-find-replace = 찾기 및 바꾸기
sheet-insert-chart = 차트 삽입
sheet-invalid-value = 잘못된 값
sheet-italic = 기울임꼴
sheet-loading = 불러오는 중...
sheet-merge-cells = 셀 병합
sheet-merge-refresh-failed = 병합 후 시트를 새로 고칠 수 없습니다
sheet-my-sheets = 내 시트
sheet-named-ranges = 명명된 범위
sheet-new = + 새로 만들기
sheet-none = 아직 스프레드시트가 없습니다. 만들어 시작하세요.
sheet-panel-load-error = 패널을 불러오는 중 오류가 발생했습니다.
sheet-panel-back = 시트로 돌아가기
sheet-pivot-table = 피벗 테이블
sheet-pivot-stale-sheet = 이 피벗은 다른 워크시트에 속합니다. 피벗을 닫았다가 다시 여세요.
sheet-ai-stale-workbook = 이 AI 요청은 다른 통합 문서에 속합니다. 도우미를 닫았다가 다시 여세요.
sheet-ai-change-range = 범위 변경
sheet-ai-range-use = 범위 사용
sheet-ai-range-cancel = 선택 취소
sheet-ai-select-cells = 셀을 선택하세요…
sheet-ai-range-updated = AI 대상이 {range}(으)로 업데이트되었습니다
sheet-ai-range-invalid = B2:D8과 같은 올바른 범위를 입력하세요.
sheet-ai-waiting = 비서의 응답을 기다리는 중…
sheet-ai-cancel-request = 요청 취소
sheet-ai-request-cancelled = 요청이 취소되었습니다.
sheet-ai-offline = 비서에 연결할 수 없습니다. 연결을 확인하고 다시 시도하세요.
sheet-ai-request-error = 비서가 응답하지 못했습니다. 요청을 다시 시도하세요.
sheet-print = 인쇄
sheet-protection = 보호
sheet-sheets-count = {count}개 시트
sheet-sidebar-load-error = 시트를 불러오는 중 오류가 발생했습니다.
sheet-sidebar-load-first = 먼저 스프레드시트를 불러오세요.
sheet-strikethrough = 취소선
sheet-tab-add = 새 워크시트
sheet-tab-confirm-delete = 워크시트 {name}을(를) 삭제하시겠습니까?
sheet-tab-delete = 워크시트 삭제
sheet-tab-rename-prompt = 새 워크시트 이름:
sheet-underline = 밑줄
sheet-untitled = 제목 없는 스프레드시트
sheet-validations = 유효성 검사
slides-delete-confirm = 이 프레젠테이션을 삭제하시겠습니까?
slides-delete-failed = 삭제 실패: {error}
slides-deleted = 프레젠테이션이 삭제되었습니다
slides-save-failed = 저장 실패: {error}
slides-saving = 저장 중...
tasks-status-awaiting = 대기 중
tasks-status-blocked = 차단됨
tasks-status-complete = 완료
tasks-status-paused = 일시 중지됨
tasks-status-running = 실행 중
templates-title = 메시지 템플릿

# 3073 campaign approval gate
campaigns-col-approval = 승인
campaigns-col-recipients = 수신자
campaigns-approval-request = 검토 요청
campaigns-approval-approve = 승인
campaigns-approval-reject = 거절
campaigns-approval-none = 요청 없음
campaigns-approval-pending = 검토 중
campaigns-approval-approved = 승인됨
campaigns-approval-rejected = 거절됨

# Campaign review actions (#3100)
campaigns-failed-request-review = 검토를 요청하지 못했습니다: { $message }
campaigns-failed-record-approval = 승인을 기록하지 못했습니다: { $message }

slides-ai-stale-slide = 프레젠테이션이나 슬라이드가 변경되었습니다. 선택 항목을 확인하고 다시 시도하세요.
slides-deck-prompt-label = 덱 설명
slides-deck-prompt-placeholder = 예: 항만 물류, 6장 슬라이드
slides-deck-page-count-placeholder = 장 수
slides-deck-audience-placeholder = 예: 이사회
slides-deck-generate = 생성
slides-deck-prompt-needed = 먼저 덱을 설명하세요.
slides-deck-generating = 덱과 포스터 생성 중…
slides-deck-generated = {count}장 슬라이드 생성됨.
slides-deck-generated-poster = 포스터도 생성되었습니다.
slides-deck-error = 덱을 생성할 수 없습니다.
slides-deck-refine-label = 슬라이드 하나 수정
slides-deck-refine-placeholder = 예: 3번 슬라이드를 차트로
slides-deck-refine-apply = 적용
slides-deck-refine-needed = 먼저 수정 명령을 입력하세요.
slides-deck-refining = 수정 적용 중…
slides-deck-refined = 수정 적용됨: {action}
slides-deck-refine-error = 수정이 거부되었습니다.

# Slides AI notes proposal (#3845)
slides-ai-notes-review = 슬라이드 {n} 노트 검토
slides-ai-notes-preview = 제안된 발표자 노트
slides-ai-notes-current = 현재 노트
slides-ai-notes-empty = 현재 노트 없음
slides-ai-notes-apply = 적용
slides-ai-notes-discard = 버리기
slides-ai-notes-undo = 실행 취소
slides-ai-notes-applying = 제안된 노트를 적용하는 중…
slides-ai-notes-applied = 슬라이드 {n}에 노트를 적용했습니다.
slides-ai-notes-restoring = 이전 노트를 복원하는 중…
slides-ai-notes-undone = 이전 노트를 복원했습니다.
slides-ai-notes-failed = 노트를 저장하지 못했습니다. 다시 시도하세요.

# XRM quote/order approval (#3077)
xrm-approve = 승인
xrm-approved = 승인됨
xrm-approve-failed = 승인하지 못했습니다
xrm-recheck = 다시 확인
xrm-recheck-title = 청구서 없이 승인됨. 청구서를 다시 확인하세요.
xrm-quote-product = 제품
xrm-quote-no-product = 카탈로그 제품 없음
sheet-delete-workbook = 통합 문서 삭제
sheet-delete-confirm = 공유된 모든 사람에게서 이 통합 문서를 삭제할까요?
sheet-delete-done = 통합 문서가 삭제되었습니다

# Sheet co-editing version cursor (#3208)
sheet-conflict-title = 편집하는 동안 이 셀이 변경되었습니다
sheet-conflict-body = { $cell }: { $actor } 님이 “{ $value }”을(를) 저장했습니다. 편집이 적용되지 않았습니다.
sheet-conflict-empty = (비어 있음)
sheet-conflict-someone = 다른 작성자
sheet-conflict-keep = 내 값 유지
sheet-conflict-take = 상대 값 사용
sheet-conflict-merge = 둘 다 병합
sheet-conflict-took-theirs = 다른 작성자의 값을 유지했습니다.
sheet-conflict-resolved = 해결됨 — 편집이 저장되었습니다.
sheet-conflict-unavailable = 셀이 변경되었습니다. 다시 편집하기 전에 새로 고치세요.
sheet-conflict-peer-updated = 다른 작성자가 이 셀을 먼저 저장했습니다 — 상대 값을 표시합니다
sheet-collab-reconciled = 놓친 변경 { $count }개를 동기화했습니다

# Sheet recalculation report (#3309)
sheet-recalc-warning-title = 재계산이 중간에 중단되었습니다
sheet-recalc-warning-body = 이전 값을 유지한 셀 { $count }개: { $cells }.
sheet-recalc-warning-more = 외 { $count }개
sheet-recalc-warning-cap = 재계산 한도에 도달했습니다. 다시 계산하려면 BOTSHEET_MAX_RECALC_CELLS 값을 높이세요.
sheet-recalc-warning-cycle = 그중 { $count }개는 순환 참조라 계산할 수 없습니다.
sheet-recalc-warning-dismiss = 닫기
slides-deck-no-deck = 슬라이드를 다듬기 전에 프레젠테이션을 열거나 만드세요.
slides-deck-prompt-refused = 다듬기가 거부되었습니다. 다른 지시를 시도하세요.
slides-deck-read-retry = 프레젠테이션을 읽을 수 없습니다. 현재 덱은 변경되지 않았습니다. 다시 시도하세요.
slides-deck-open-from-drive-retry = Drive에서 파일을 열 수 없습니다. 현재 덱은 변경되지 않았습니다. 다시 시도하세요.
slides-deck-rename-retry = 프레젠테이션 이름을 바꿀 수 없습니다. 편집 내용은 유지되었습니다. 다시 시도하세요.
slides-retry-action = 다시 시도
slides-save-not-persisted = 저장되지 않음 — 이 프레젠테이션에는 아직 서버 사본이 없습니다. 편집 내용은 유지됩니다. 다시 시도하세요.

# #3362 — audit fixes
project-load-failed = 선택한 프로젝트를 불러오지 못했습니다.
project-tasks-load-failed = 이 프로젝트의 작업을 불러오지 못했습니다.
project-loading-tasks = 작업 불러오는 중…
project-loading-resources = 리소스 불러오는 중…
project-not-loaded = 프로젝트 로드가 끝난 후 다시 시도하세요.

# #3357 — mobile layouts, contextual draft and denied-action feedback
hr-candidates = 지원자
hr-position = 직위
hr-queue-applications = 지원 기록
hr-queue-review = 검토할 가져오기
hr-queue-description = 명시적인 지원만 여기에 표시됩니다. 분류되지 않은 가져오기는 별도로 검토하세요.
hr-queue-restricted = HR 관리자 권한이 필요합니다
hr-open-profile = 프로필 열기
hr-none = 일치하는 기록이 없습니다

# #3363 — suite audit: explicit empty/denied/unavailable states and mobile recovery.
campaigns-service-unavailable = 현재 캠페인을 사용할 수 없습니다. 아무것도 전송되지 않았습니다.
# #4098 — monitor counts only measured activity; missing telemetry is explicit.
campaigns-metric-not-measured = 측정되지 않음
campaigns-totals-summary = 캠페인 { $count }개
campaigns-totals-unmeasured = 측정되지 않음 { $count }개 — 합계가 일부만 반영됨
campaigns-publish-failed = 게시 실패: { $error }
dashboards-state-denied = 대시보드에 접근할 수 없습니다.
dashboards-state-unavailable = 현재 대시보드를 사용할 수 없습니다.

# #3363 — suite audit: explicit empty/denied/unavailable states and mobile recovery.
templates-channel-bot = 봇
templates-new = 새 템플릿

# #3444 — actionable candidate review queue
hr-candidate-queue-title = 대기열 선택
hr-review-keyboard-hint = 레코드의 검토 패널을 열어 채용 공고로 진행, 보류, 거절 또는 관련 없음으로 표시하세요. 사유는 필수이며 결정에는 검토자와 시간이 기록됩니다.
hr-review-disposition = 결정
hr-review-state-advance = 진행됨
hr-review-state-hold = 보류
hr-review-state-reject = 거절됨
hr-review-state-unrelated = 관련 없음
hr-review-state-none = 검토 필요
hr-review-state-application = 지원
hr-review-open = 결정 검토
hr-review-change = 결정 변경
hr-review-vacancy = 채용 공고
hr-review-reason = 사유
hr-review-reason-placeholder = 이 결정의 이유는?
hr-review-save = 검토 저장
hr-review-none-vacancy = 채용 공고 없음
hr-review-unknown-actor = 알 수 없는 검토자
hr-review-restricted = 검토 상태를 사용할 수 없습니다(HR 접근 필요).
hr-review-reason-required = 저장하기 전에 사유를 입력하세요.
hr-review-vacancy-required = 이 후보자를 진행할 채용 공고를 선택하세요.
hr-review-saved = 검토가 저장되었습니다.
hr-review-failed = 검토를 저장하지 못했습니다.

# #3376 — Message Templates moved into Campaigns.
templates-edit = 템플릿 편집
templates-save-changes = 변경 사항 저장
templates-use-in-campaign = 캠페인에 사용
templates-loading = 템플릿 불러오는 중…
templates-load-failed = 메시지 템플릿을 불러오지 못했습니다. 연결을 확인하고 다시 시도하세요.
templates-no-match = 이 필터나 검색과 일치하는 템플릿이 없습니다.
templates-clear-search-hint = 검색을 지우거나 다른 채널을 선택하세요.
templates-name-required = 템플릿 이름은 필수입니다
templates-saving = 저장 중…
templates-save-failed = 템플릿을 저장하지 못했습니다: { $reason }
templates-delete-failed = 템플릿을 삭제하지 못했습니다: { $reason }
templates-delete-confirm = 이 템플릿을 삭제할까요?
templates-copy-suffix = (복사본)
templates-duplicate-failed = 템플릿을 복제하지 못했습니다: { $reason }
templates-invalid-json = 잘못된 JSON 파일
templates-import-failed = 파일을 가져오지 못했습니다: { $reason }
templates-body-label = 본문
templates-variable-hint = 개인화에는 {{variable}}을 사용하세요
templates-unnamed = 이름 없음
templates-moved-to-campaigns = 메시지 템플릿이 캠페인으로 이동했습니다.
templates-open-in-campaigns = 캠페인에서 열기
templates-channel-email = 이메일
templates-channel-whatsapp = WhatsApp
templates-channel-social = 소셜
templates-empty-catalog = 아직 메시지 템플릿이 없습니다 — 첫 템플릿을 만드세요.
templates-unknown-variable = [변수]

# #3614 — 템플릿 변경이 예약 메시지에 적용되기 전 영향 미리보기.
templates-impact-title = 영향을 받는 예약 메시지
templates-impact-summary = 이 템플릿을 참조하는 예약 메시지: { $count }개. 다시 고정할 때까지 고정된 내용으로 전송됩니다.
templates-impact-checking = 영향을 받는 예약 메시지를 확인하는 중…
templates-impact-failed = 영향을 받는 예약 메시지를 확인할 수 없습니다: { $reason }
templates-impact-confirm = 저장하고 메시지 { $count }개 다시 고정
templates-impact-cancel = 계속 편집
templates-impact-unscheduled = 전송 날짜 없음
templates-impact-status = 상태
templates-impact-channel = 채널
templates-impact-scheduled-for = 예약 시간
templates-impact-preview-note = 미리보기 전용 — 전송되거나 대기열에 추가되지 않습니다.
templates-impact-old = 현재 전송 내용
templates-impact-proposed = 제안 내용
templates-impact-pinned = 고정된 내용 { $version }
templates-impact-untracked = 고정된 내용 없음
templates-impact-changed = 변경된 변수: { $vars }
templates-impact-missing = 매핑되지 않은 변수: { $vars }
templates-impact-approval = 승인이 갱신되지 않습니다. 제안된 내용은 기존 승인에 포함되지 않습니다.
templates-impact-back-to-campaign = 캠페인으로 돌아가기
campaigns-template-draft-kept = { $campaign }(으)로 돌아왔습니다. 템플릿 초안이 유지됩니다.
campaigns-template-draft-restored = { $template } 템플릿의 저장되지 않은 초안을 복원했습니다.

# #3593 — 표 이름, 결과 수, 정렬 방향
table-result-count = 결과 { $count }개
table-result-count-one = 결과 1개
table-no-results = 결과 없음
table-sort-ascending = { $column } 기준 오름차순 정렬
table-sort-descending = { $column } 기준 내림차순 정렬

# #3504-#3509 — paragraph preview, filmstrip, paper actions, task move, KR panel, project status
project-status-panel-title = Project status
project-blockers-none = No blocked tasks.
project-next-milestone = Next milestone
project-no-date = No date
project-no-milestone = No upcoming milestone.
project-linked-tasks = Linked tasks
project-no-linked-tasks = No tasks are linked by a dependency yet.
project-blockers = Blockers
project-status-counts = {open} open · {done} complete · {total} total
project-complete-preview-title = Open tasks before completing
project-complete-preview-hint = These tasks are still open. Completing the project does not close them.
project-complete-no-open = No open tasks.
project-complete-apply = Mark complete
project-status-cancelled = Status change cancelled. Nothing was saved.
project-status-saving = Saving the new status…
project-status-saved = Status saved. Reloading the project…
project-status-rejected = The status change was rejected: {error}. The project and its tasks are unchanged.

# #3474 — campaign audience, validation and contextual Chat.
campaigns-audience-title = 오디언스
campaigns-audience-all = 대상 연락처 전체
campaigns-audience-all-source = 모든 연락처
campaigns-audience-eligible = 대상
campaigns-audience-suppressed = 동의로 제외됨
campaigns-audience-sample = 수신자 미리보기
campaigns-audience-pick-list = 목록을 선택하면 제외 수를 정확히 계산합니다.
campaigns-audience-calculating = 오디언스 계산 중…
campaigns-audience-ready = 자격 재계산: {eligible}명 대상, {excluded}명 제외.
campaigns-audience-denied = 이 오디언스를 미리 볼 권한이 없습니다. 예약이 차단됩니다.
campaigns-audience-unavailable = 오디언스 미리보기를 사용할 수 없습니다. 복구될 때까지 예약이 차단됩니다.
campaigns-audience-load-failed = 목록을 사용할 수 없습니다. 오디언스 수를 표시할 수 없습니다.
campaigns-audience-no-matches = 이 오디언스에 해당하는 대상 수신자가 없습니다.
campaigns-audience-ready-frequency = 자격이 다시 계산되었습니다: 적격 {eligible}, 빈도 한도로 보류 {held}, 제외 {excluded}.
campaigns-frequency-title = 연락 빈도
campaigns-frequency-hint = 롤링 기간 내 캠페인 간 유효 발송을 계산합니다. 미리보기는 발송 슬롯을 예약하지 않습니다.
campaigns-frequency-enable = 롤링 연락 한도 적용
campaigns-frequency-legend = 롤링 정책
campaigns-frequency-limit = 연락처당 메시지 수
campaigns-frequency-window = 롤링 기간(일)
campaigns-frequency-eligible = 적격
campaigns-frequency-held = 빈도로 보류
campaigns-frequency-suppressed = 동의로 제외
campaigns-frequency-sample = 빈도 한도로 보류된 연락처
campaigns-frequency-calculating = 최근 발송을 다시 집계하는 중…
campaigns-frequency-stale = 빈도 자격이 오래되었습니다. 예약 전에 다시 계산하세요.
campaigns-frequency-unavailable = 빈도 수를 계산할 수 없습니다. 다시 돌아올 때까지 예약이 차단됩니다.
campaigns-frequency-ready = 적격 {eligible}, 빈도 한도로 보류 {held}, 동의로 제외 {suppressed}.
campaigns-frequency-next = 다음 연락처는 {time}에 적격이 됩니다.
campaigns-frequency-none-next = 보류된 연락처에 이후 자격 시간이 없습니다.
campaigns-frequency-none-held = 일치한 모든 연락처가 아직 한도 이내입니다.
campaigns-frequency-held-item = {name} — 빈도로 보류({limit} 중 {exposure}), {time}에 다시 적격.
campaigns-frequency-roster = {matched} 일치, 빈도 한도 후 적격 {eligible}.
campaigns-frequency-validation-stale = 빈도 자격이 오래되었습니다. 예약 전에 다시 계산하세요.
campaigns-validation-content = 예약 전에 메시지 내용을 추가하세요.
campaigns-validation-denied = 오디언스 미리보기가 거부되었습니다. 예약할 수 없습니다.
campaigns-validation-unavailable = 오디언스 자격을 확인할 수 없습니다. 예약할 수 없습니다.
campaigns-validation-approval = 이 리비전의 승인이 오래되었습니다.
campaigns-validation-name = 저장 전에 캠페인 이름을 입력하세요.
campaigns-approval-stale = 이 리비전은 기록된 승인과 일치하지 않습니다. 예약 전에 새 검토를 요청하세요.
campaigns-approval-already = 이미 승인된 캠페인입니다.
campaigns-approval-delivery = 발송이 시작되어 승인을 변경할 수 없습니다.
campaigns-approval-draft = 초안만 검토할 수 있습니다.
campaigns-approval-empty = 조건에 맞는 수신자가 없습니다. 검토를 요청하기 전에 대상을 확인하세요.
campaigns-approval-ended = 더 이상 검토 대기 중이 아닙니다. 최근 결정을 확인하세요.
campaigns-approval-changed = 캠페인이 변경되었습니다. 최신 버전을 확인한 후 다시 시도하세요.
campaigns-chat-question = 제외 사유를 설명하고 더 명확한 제목을 제안하세요.
campaigns-chat-save-first = Chat이 리비전 참조를 받도록 캠페인을 한 번 저장하세요.
campaigns-chat-campaign = 캠페인
campaigns-chat-audience = 오디언스: {eligible}명 대상, {excluded}명 동의로 제외.
campaigns-saving = 저장 중…
campaigns-save-failed = 캠페인을 저장할 수 없습니다: {message}. 초안은 남아 있습니다.
campaigns-load-failed = 이 캠페인을 불러올 수 없습니다. 초안은 변경되지 않았습니다.
campaigns-run-confirm = 이 캠페인을 지금 실행할까요?
campaigns-run-started = 캠페인이 실행 중입니다.
campaigns-run-failed = 캠페인을 시작할 수 없습니다: {message}.
campaigns-publish-desc = {name}({channel}) 발송. 테스트와 실제 발송은 분리됩니다.
campaigns-no-lists = 목록 없음
campaigns-lists-error = 목록을 사용할 수 없음
campaigns-pick-list = 수신자 목록을 선택하세요.
campaigns-pick-channel = 채널을 하나 이상 선택하세요.
campaigns-live-ack = 테스트가 아닌 실제 발송입니다.
campaigns-live-note = 편집기 미리보기만 테스트 수단이며, 게시하면 선택한 목록으로 발송됩니다.
campaigns-live-ack-required = 게시 전에 실제 발송임을 확인하세요.
campaigns-review-requested = 검토를 요청했습니다.
campaigns-approval-recorded = 승인 결정이 기록되었습니다.
campaigns-delete-confirm = 이 캠페인을 영구 삭제할까요?
campaigns-deleted = 캠페인이 삭제되었습니다.
campaigns-delete-failed = 캠페인을 삭제할 수 없습니다: {message}
campaigns-list-created = 목록이 생성되었습니다.
campaigns-list-deleted = 목록이 삭제되었습니다.
campaigns-delete-list-hint = 데스크톱 셸에서 확인하세요.
campaigns-preview-subject-empty = 제목 미설정
campaigns-preview-message-empty = 메시지가 여기에 표시됩니다
campaigns-preview-caption-empty = 캡션이 여기에 표시됩니다
campaigns-preview-post-empty = 게시물이 여기에 표시됩니다
campaigns-preview-sms-empty = SMS가 여기에 표시됩니다
campaigns-preview-brand = @your.brand
campaigns-preview-page = 내 페이지
campaigns-preview-generated-image = 생성된 이미지
campaigns-sms-chars = 자
campaigns-sms-split = 자 — 분할됩니다

# #3509 — project blockers contextual chat
project-blockers-chat = Summarize the blockers for this milestone
project-blockers-context = Project {project} · milestone {milestone}
project-blockers-question = Summarize the blockers for this milestone. Use only this project and its tasks.
project-blockers-placeholder = Ask about the blockers in this project
project-blockers-stale = The project changed. Select the milestone again; the draft was not created.
project-blockers-no-milestone = Select a milestone before summarizing its blockers.
campaigns-image-need-prompt = 먼저 이미지를 설명하세요.
campaigns-image-applied = 이미지가 생성되어 {channel} 미리보기에 자동 적용됩니다.
campaigns-image-regenerate-prompt = 이 이미지의 새 프롬프트(다시 생성)?
campaigns-ai-need-input = 먼저 목표와 오디언스를 설명하세요.
campaigns-ai-draft-ready = AI 초안이 준비되었습니다. 제목과 본문을 확인한 뒤 저장하세요.
campaigns-instagram-scheduled = Instagram 캠페인이 예약되었습니다(AI 콘텐츠 파이프라인).
campaigns-instagram-failed = Instagram 캠페인 실패: {message}

# #3480 — live variable preview in message templates.
templates-live-preview = 실시간 미리보기
templates-sample-values = 예시 값 — 전송되지 않습니다
templates-insert-at-caret = 커서 위치에 삽입
templates-ask = 이유 묻기
templates-ask-question = 모든 변수를 유지한 더 짧은 버전을 제안해 주세요.
templates-unresolved = 해결되지 않은 필드: {fields}
templates-missing-count = 미해결 {count}개
templates-dirty = 저장되지 않은 변경
templates-revision = 리비전 {revision}
templates-preview-empty = 아직 미리 볼 내용이 없습니다.
templates-context-revision = 리비전: {revision}
templates-context-unresolved = 해결되지 않은 필드: {fields}
templates-context-body = 현재 본문: {body}
templates-access = 더 이상 이 템플릿에 접근할 수 없습니다.
templates-import-title = 가져오기

# Missing keys restored from the UI fallbacks (#i18n gate)
campaigns-delete-list-title = Delete list?
collab-undo-worksheet = Worksheet { $index }
collab-undo-cell = that cell
collab-undo-element = element
collab-undo-slide = Slide { $index }
collab-undo-present = present
collab-undo-deleted = deleted
collab-undo-element-change = Element change
sheet-open-failed-kept = 이전 통합 문서는 계속 열려 있으며 변경되지 않았습니다. 요청한 파일을 열려면 다시 시도하세요.

# Worksheet rename and cell-note dialogs (#3794)
sheet-tab-rename-title = Rename worksheet
sheet-tab-rename-action = Rename
sheet-tab-rename-empty = Enter a worksheet name.
sheet-tab-rename-duplicate = A worksheet with that name already exists.
sheet-tab-rename-error = The worksheet could not be renamed. Try again.
sheet-tab-rename-offline = You are offline. The worksheet was not renamed.
sheet-note-add = Add note
sheet-note-edit = Edit note
sheet-note-clear = Clear note
sheet-note-clear-error = The note could not be cleared. Try again.
sheet-note-comment = Note
sheet-note-empty = No note on this cell.
sheet-note-error = The note could not be saved. Try again.
sheet-note-offline = You are offline. The note was not saved.
sheet-note-prompt = Note text
sheet-note-save = Save note
sheet-note-dialog-title = Note on { $ref }
docs-ai-prompt-required = AI에 요청하기 전에 지시를 입력하세요.
sheet-cell-update-failed = {cell}을(를) 업데이트하지 못했습니다. 이전 값이 유지되었습니다.
sheet-cell-update-queued = {cell}은(는) 아직 저장되지 않았습니다. 변경 사항은 다음 연결 시 전송됩니다.
sheet-cell-update-stale = {cell}을(를) 업데이트하지 못했습니다. 통합 문서가 먼저 변경되어 이전 값이 유지되었습니다.

# #3745 — inclusive task duration and the computed schedule values
project-days-value = { $days }일
project-analysis-title = 일정 분석
project-analysis-late-start = 최지연 시작
project-analysis-late-finish = 최지연 종료
project-analysis-total-float = 총 여유
project-analysis-free-float = 자유 여유
project-analysis-elapsed-span = 총 기간
open-chat = 채팅 열기
preview-recent-title = 최근 미리보기
entity-chat-suggestions-loading = 추천 준비 중…
entity-chat-suggestions-unavailable = 추천을 사용할 수 없습니다. 채팅 열기를 사용하거나 직접 질문을 입력하세요.
entity-chat-suggestions-ready = 추천
mail-inline-completion = 다음 단어 제안
entity-chat-contextual-title = {app}에 대해 묻기
entity-chat-open-conversation = 채팅 열기
entity-chat-context-label = 이 질문에 사용된 컨텍스트
entity-chat-suggestions = 추천
mail-inline-insert = 추천 삽입
vision-copied = 클립보드에 복사됨
vision-copy-all = 모두 복사
vision-copy-empty = 먼저 텍스트를 선택하세요
vision-copy-failed = 텍스트를 복사할 수 없습니다
vision-copy-selection = 선택 항목 복사
vision-mode-unavailable = 이 모드는 아직 사용할 수 없습니다. 텍스트 읽기를 사용하세요.
vision-recognized-text = 인식된 텍스트
vision-revert-text = 되돌리기
vision-text-reverted = 텍스트를 되돌렸습니다

vision-word-review-heading = 불확실한 단어 검토
vision-word-review-threshold = 신뢰도 {percent}% 미만 단어 검토
vision-word-review-threshold-explanation = 이 기준 미만으로 엔진이 평가한 단어만 대기열에 넣습니다. 점수가 없으면 0으로 처리하지 않습니다.
vision-word-review-remaining = 검토할 단어: {count}
vision-word-review-done = 이 실행에는 불확실한 단어가 남아 있지 않습니다.
vision-word-review-current = 현재 텍스트
vision-word-review-original = 원본 텍스트
vision-word-review-position = {total}개 중 {position}번째 단어
vision-word-review-confidence = 엔진 점수: {percent}%
vision-word-review-location = 원본 영역: 왼쪽 {left}%, 위 {top}%, 너비 {width}%, 높이 {height}%
vision-word-review-no-region = 이 단어의 원본 영역이 기록되지 않았습니다.
vision-word-review-next = 다음 불확실한 단어
vision-word-review-keep = 원본 유지
vision-word-review-correct = 수정
vision-word-review-undo = 실행 취소
vision-word-review-redo = 다시 실행
vision-word-review-unscored-heading = 점수 없는 단어
vision-word-review-unscored-hint = 이 단어들은 엔진 점수가 없어 순위가 매겨지지 않습니다. 하나를 선택해 원본과 대조하세요.
vision-word-review-no-score = 점수 없음
vision-word-review-trail-heading = 수정 기록
vision-word-review-trail-count = {count}개 수정됨
vision-word-review-select = 이 단어 검토
video-image-to-video-check-status = 상태 확인
video-image-to-video-job-restored = 이전 클립을 아직 사용할 수 있습니다. 상태 확인으로 읽어 오세요.
video-image-to-video-new-clip = 다른 클립 만들기
video-image-to-video-status-error = 아직 이 클립을 확인할 수 없습니다. 다시 시도하세요.
vibe-git-no-files-selected = 커밋하기 전에 파일을 하나 이상 선택하세요.
plugins-find-placeholder = 이름 또는 명령
plugins-find-label = 플러그인 또는 명령 찾기
plugins-find-empty = 이 검색과 일치하는 설치된 플러그인 또는 명령이 없습니다.
o365-empty-folder-title = 폴더가 비어 있습니다
editor-save-verify-failed = 최신 파일 버전을 확인할 수 없습니다. 변경 사항이 기록되지 않았습니다.
editor-save-ahead = 저장했습니다. 최신 편집 내용은 아직 저장되지 않았습니다.
editor-save-project-changed = 저장 중 활성 프로젝트가 변경되었습니다. 초안이 보관되었습니다.
editor-save-buffer-invalid = 이 파일은 더 이상 저장용으로 열려 있지 않습니다. 초안이 보관되었습니다.
vibe-deploy-start-failed = 배포 시작 실패:
vibe-deploy-error = 배포 오류:
vibe-db-no-table = 선택된 테이블 없음
video-image-to-video-history-no-match = 이 검색과 일치하는 완료된 클립이 없습니다.
video-image-to-video-history-search = 완료된 클립 찾기
video-image-to-video-history-search-placeholder = 템플릿 또는 프롬프트 검색
video-image-to-video-history-unknown = 모션 클립
video-image-to-video-selection-expired = 이전 템플릿을 더 이상 사용할 수 없습니다. 새 템플릿을 선택하세요.
video-image-to-video-history-empty = 아직 생성된 클립이 없습니다.
video-image-to-video-history-error = 최근 클립을 불러올 수 없습니다. 다시 시도하세요.
video-image-to-video-history-failed = 이 클립을 사용할 수 없습니다.
video-image-to-video-history-loading = 최근 클립 불러오는 중…

# #3799 — Sheet task dialogs: rename worksheet and cell note.
sheet-tab-rename-description = “{ $sheet }”의 “{ $name }” 이름을 바꿉니다. 셀, 메모, 서식은 그대로 유지됩니다.
sheet-tab-rename-field = 시트 이름
sheet-tab-rename-hint = 최대 31자. 이 통합 문서에서 이름은 고유해야 합니다.
sheet-tab-rename-too-long = 31자 이하로 입력하세요.
sheet-tab-rename-duplicate-name = “{ $name }” 이름의 시트가 이미 있습니다.
sheet-note-description = 메모는 { $ref }에 첨부되며 이 통합 문서를 열 수 있는 모든 사람에게 표시됩니다.
sheet-note-field = 메모
sheet-note-hint = 짧게 작성하세요. 삭제하려면 셀 메뉴에서 메모 지우기를 사용하세요.
sheet-note-required = 메모를 입력하거나 메모 지우기로 삭제하세요.

# #4109 — HR review progress: participant roster, private drafts and agreed follow-ups.

hr-review-progress-title = 평가 진행 상황
hr-review-progress-hint = 직원을 열어 날짜가 있는 근거를 읽고, 의견을 추가하고, 합의된 후속 목표를 정하세요.
hr-review-roster-title = 평가 명단
hr-review-loading = 평가를 불러오는 중…
hr-review-load-error = 평가를 불러올 수 없습니다.
hr-review-retry = 다시 시도
hr-review-count = {total}개 중 {done}개 평가 완료
hr-review-empty-cycle = 활성 평가 주기가 없습니다. 주기를 시작해 평가 명단을 여세요.
hr-review-empty-roster = 이 주기에 아직 등록된 직원이 없습니다.
hr-review-stage-self = 자기 평가
hr-review-stage-manager = 관리자 평가
hr-review-stage-revision = 수정 요청됨
hr-review-stage-completed = 완료
hr-review-pending-you = 내 의견 대기 중
hr-review-employee-id = 직원 ID
hr-review-reviewer = 평가자
hr-review-reviewer-change = 평가자 변경
hr-review-private-restricted = 비공개 메모는 직원과 지정된 평가자만 볼 수 있습니다.
hr-review-dated-evidence = 날짜별 근거
hr-review-evidence-empty = 아직 기록된 근거가 없습니다.
hr-review-employee-input = 직원 의견
hr-review-employee-input-hint = 이 초안은 공유할 때까지 비공개입니다.
hr-review-manager-feedback = 관리자 피드백
hr-review-manager-feedback-hint = 피드백을 공유하면 직원이 읽을 수 있습니다.
hr-review-private-draft = 비공개 초안
hr-review-shared = 공유됨
hr-review-not-shared = 아직 공유되지 않음
hr-review-share = 평가자와 공유
hr-review-share-feedback = 직원과 피드백 공유
hr-review-save-draft = 초안 저장
hr-review-save-feedback = 피드백 저장
hr-review-acknowledge = 수령 확인
hr-review-agree = 동의
hr-review-disagree = 동의하지 않음
hr-review-agreement-separate = 수령 확인은 동의를 의미하지 않습니다.
hr-review-acknowledged = {date}에 수령 확인
hr-review-followups = 합의된 후속 목표
hr-review-followup-title = 후속 목표
hr-review-followup-owner = 담당자
hr-review-followup-due = 마감일
hr-review-followup-add = 후속 목표 추가
hr-review-followup-empty = 아직 합의된 후속 목표가 없습니다.
hr-review-followup-required = 후속 목표에는 목표, 담당자, 마감일이 필요합니다.
hr-review-followup-open = 진행 중
hr-review-followup-done = 완료
hr-review-followup-reopen = 다시 열기
hr-review-followup-owned-by = 담당자: {owner}
hr-review-followup-due-on = 마감: {date}
hr-review-request-revision = 수정 요청
hr-review-finalize = 평가 확정
hr-review-stale = 다른 곳에서 평가가 변경되었습니다. 입력한 내용은 유지됩니다.
hr-review-interrupted = 저장이 중단되었습니다. 입력한 내용은 그대로 있습니다.
hr-review-resume = 저장 재개
hr-review-actions-error = 평가 작업을 저장할 수 없습니다.

# CI i18n remediation
editor-background-conflict = This file has a pending version conflict
editor-recovery-title = RECOVERY
editor-compare-more = Show more
editor-compare-no-changes = No changes
editor-compare-page = Page
editor-conflict-postponed = Conflict postponed
editor-conflict-recheck = Recheck conflict
editor-draft-available = Draft available
editor-draft-base-revision = Base revision
editor-draft-discard = Discard draft
editor-draft-restore = Restore draft
editor-draft-restored = Draft restored
editor-draft-server-changed = The server file changed
editor-draft-unavailable = Draft unavailable

project-load-conflict = { $resource } · { $date }: 용량 { $capacity }, 할당 { $allocated }, 초과 { $excess }. 기여 작업: { $tasks }.
project-load-incomplete = 리소스 부하가 불완전합니다. 완전한 데이터가 필요한 결정은 비활성화되었습니다.
project-load-last-good = 마지막 완전한 보기: { $date }
project-import-unsaved = 가져오기가 영구적으로 저장되지 않았습니다. 현재 계획은 변경되지 않았습니다.
project-import-revision-title = 일정 가져오기
project-import-compare-help = 새 프로젝트를 만들지, 계획 계보와 원본 UID로 현재 프로젝트와 비교할지 선택하세요.
project-import-as-new = 새 프로젝트로 가져오기
project-import-compare = 현재 프로젝트와 비교
project-import-preview-loading = 일정 비교 중…
project-import-preview-failed = 일정을 비교할 수 없습니다: {error}
project-import-preview-new-title = 새 프로젝트 미리 보기
project-import-preview-dates = 프로젝트 날짜: {start} – {finish}
project-import-preview-counts = 작업 {tasks}개 · 리소스 {resources}개 · 할당 {assignments}개 · 일정 {calendars}개
project-import-preview-create = 프로젝트 만들기
project-import-preview-hierarchy-detail = 상위 UID {parent} · 개요 수준 {level}
project-import-preview-milestone-detail = 마일스톤
project-import-preview-unsupported = 지원되지 않는 필드
project-import-lineage-verified = 원본 계획 계보가 확인됨
project-import-lineage-uncertain = 원본 계획 계보를 확인할 수 없음
project-import-lineage-mismatch = 다른 원본 계획 — 새 프로젝트로 가져오세요
project-import-changes-summary = 추가 {added} · 이동 {moved} · 변경 {changed} · 삭제 {deleted} · 충돌 {conflicting}
project-import-already-applied = 이 개정은 이미 적용되었습니다. 다시 적용해도 새 개정이 생성되지 않습니다.
project-import-duplicate-uids = 중복 원본 UID
project-import-unresolved-references = 해결되지 않은 참조
project-import-entity = 엔터티
project-import-source-uid = 원본 UID
project-import-row = 행
project-import-details = 세부 정보
project-import-change-added = 추가됨
project-import-change-moved = 이동됨
project-import-change-changed = 변경됨
project-import-change-deleted = 삭제됨
project-import-change-conflicting = 충돌
project-import-change-unchanged = 변경 없음
project-import-pending-decisions = 필요한 결정
project-import-choose-decision = 결정 선택…
project-import-apply-revision = 개정 적용
project-import-decision-required = 적용하기 전에 충돌하거나 해결되지 않은 각 행에 대해 결정을 선택하세요.
project-import-applied = 개정 {revision}이(가) 하나의 영구 변경으로 적용되었습니다.
project-import-decision-accept-uncertain-lineage = 원본 UID로 계속 비교
project-import-decision-import-as-new = 새 프로젝트로 가져오기
project-import-decision-skip-duplicates = 이후 중복 UID 건너뛰기
project-import-decision-keep-local = 로컬 실적 유지
project-import-decision-use-incoming = 수신 실적 사용
project-import-decision-remove = 승인된 작업 제거
project-import-decision-keep = 승인된 작업 유지

# #4278 / #4279 / #4281 — baselines, actuals, earned value and engineering views
project-view-variance = Variance
project-view-earned-value = Earned Value
project-command-bar = Project commands
project-presets-label = Engineering view
project-preset-entry = Entry
project-preset-tracking = Tracking Gantt
project-preset-variance = Variance
project-preset-resource-usage = Resource Usage
project-reset-default = Reset to default
project-task-commands = Task commands
project-cmd-insert = Insert
project-cmd-indent = Indent
project-cmd-outdent = Outdent
project-cmd-link = Link
project-cmd-unlink = Unlink
project-cmd-undo = Undo
project-cmd-redo = Redo
project-tracking-toolbar = Baseline and actuals
project-status-date = Status date
project-baseline-slot = Baseline slot
project-save-baseline = Save approved baseline
project-reschedule-remaining = Move remaining work
project-handover-report = Handover report
project-import-csv = Open
project-col-id = ID
project-col-indicators = Indicators
project-col-mode = Task mode
project-col-wbs = WBS
project-col-start = Start
project-col-finish = Finish
project-col-predecessors = Predecessors
project-col-resources = Resource names
project-select-to-view-variance = Select a project with an approved baseline to view variance
project-select-to-view-earned-value = Select a project to view earned value
project-task-mode-manual = Manual
project-task-mode-auto = Auto scheduled
project-expand-summary = Expand summary
project-collapse-summary = Collapse summary
project-physical-short = phys
project-work-short = work
project-indicator-milestone = Milestone
project-indicator-baseline = Baselined
project-indicator-actual = Actuals recorded
project-indicator-error = Cell error
project-predecessor-parse-error = Use expressions like 7FS+2d or 12SS-4h.
project-predecessor-row-missing = Predecessor row { $id } does not exist.
project-predecessor-duplicate = Predecessor { $id } is listed more than once.
project-predecessor-cycle = That dependency creates a cycle.
project-predecessor-self = A task cannot depend on itself.
project-impact-preview = Preview: finish { $before } → { $after }; { $changed } critical milestone(s) changed.
project-impact-span = Span { $before }d → { $after }d.
project-impact-saved = Saved — { $finish }.
project-duration-invalid = Duration must be a whole number of working days.
project-progress-invalid = Progress must be between 0 and 100.
project-date-invalid = Enter a date as YYYY-MM-DD.
project-date-order = Finish cannot be before start.
project-task-update-failed = Could not save the task change.
project-tasks-label = tasks
project-new-task-name = New task
project-task-inserted = Task inserted.
project-indent-first = The first row cannot be indented.
project-indent-done = Task indented.
project-outdent-done = Task outdented.
project-link-needs-predecessor = Select a task with a previous row to link.
project-undo-failed = Could not undo the change.
project-undo-done = Undo applied as one operation.
project-undo-empty = Nothing to undo.
project-redo-empty = Nothing to redo.
project-baseline-empty = empty
project-baseline-bar-label = Baseline { $slot } r{ $revision }: { $start } → { $end }
project-gantt-bar-aria = { $name }, { $start } to { $finish }, { $percent }% complete
project-status-line-label = Status date { $date }
project-loading-variance = Loading variance…
project-variance-unavailable = Approve a baseline before comparing variance.
project-tracking-variance-title = Tracking variance
project-baseline-summary = Approved baseline { $slot } ({ $name }) revision { $revision } · approved by { $approver } · status date { $status }
project-original-task-count = Original task count (baseline): { $count }
project-current-task-count = Current task count: { $count }
project-total-finish-variance = Finish variance
project-total-work-variance = Work variance
project-total-cost-variance = Cost variance
project-working-days = working days
project-overdue-milestones = Overdue milestones
project-baseline-start = Baseline start
project-baseline-finish = Baseline finish
project-working-day-delta = Working-day delta
project-work-delta = Work delta
project-cost-delta = Cost delta
project-accountable-owner = Accountable owner
project-variance-reason = Approval reason: { $reason }
project-metric-undefined = Undefined
project-evc-chart-label = Cumulative planned and actual cost by reporting period ({ $currency })
project-evc-legend = Planned value / earned value / actual cost
project-evc-revision = Project revision { $revision } · Reporting date { $date }
project-evc-measures-label = Performance measures for Goals
project-evc-goal-key-result = Goal key result ID
project-evc-export-snapshot = Export snapshot
project-evc-exporting = Exporting reporting snapshot…
project-evc-exported = Reporting snapshot exported.
project-evc-export-failed = Could not export the reporting snapshot: { $error }
project-evc-publish-goals = Publish selected to Goals
project-evc-publishing = Publishing selected measures…
project-evc-published = Published { $count } measure(s) at project revision { $revision }, reporting date { $date }.
project-evc-publish-failed = Could not publish measures.
project-evc-select-measure = Select at least one performance measure.
project-evc-published-title = Published measures
project-evc-no-publications = No measures have been published to Goals yet.
project-evc-missing-inputs = Missing inputs
project-evc-work-intervals = Work intervals
project-evc-published-measure = Measure
project-evc-published-value = Value
project-evc-published-unit = Unit
project-evc-published-revision = Project revision
project-evc-published-date = Reporting date
project-evc-published-baseline = Baseline revision
project-loading-earned-value = Loading earned value…
project-earned-value-unavailable = Earned value is unavailable for this project.
project-earned-value-title = Earned value report
project-evc-source = Status date { $status } · Approved baseline { $slot } r{ $revision } · Currency { $currency } · Method { $method }
project-evc-missing-baseline = No approved baseline is available; planned value and baseline-based figures are incomplete.
project-evc-bac = Budget at completion
project-evc-pv = Planned value
project-evc-ev = Earned value
project-evc-ac = Actual cost
project-evc-sv = Schedule variance (cost units)
project-evc-cv = Cost variance
project-evc-spi = Schedule performance index
project-evc-cpi = Cost performance index
project-evc-eac = Estimate at completion (constant CPI)
project-evc-etc = Estimate to complete
project-evc-vac = Variance at completion
project-calendar-delay = Calendar delay
project-source-completeness = Source completeness
project-report-warnings = Warnings
project-report-no-warnings = No warnings.
project-evc-packages-title = WBS packages (aggregate amounts)
project-package = Package
project-evc-detail-title = Task, resource and accrual drill-down
project-actual-work = Actual work
project-fixed-cost-accrual = Fixed cost accrual
project-resources-and-rates = Resources / rates
project-save-baseline-title = Save approved baseline: { $slot }
project-save-baseline-hint = Capturing a baseline records a dated, approved revision. Rescheduling later will not overwrite it.
project-baseline-author = Author
project-baseline-reason = Reason
project-baseline-approver = Approved by
project-save-baseline-confirm = Approve and save baseline
project-baseline-fields-required = Enter a reason and an approver to save the baseline.
project-baseline-saving = Saving approved baseline…
project-baseline-save-failed = Could not save the baseline.
project-baseline-saved = Baseline { $slot } revision { $revision } saved.
project-reschedule-title = Move remaining work
project-reschedule-hint = Incomplete work moves to the target working day. Actual work and approved baselines are preserved.
project-move-remaining-to = Move remaining work to
project-reschedule-confirm = Move remaining work
project-status-date-required = Set a status date first.
project-reschedule-saving = Moving remaining work…
project-reschedule-failed = Could not move remaining work.
project-reschedule-done = Moved remaining work on { $count } task(s).
project-handover-exported = Handover report exported for { $slot }.
project-handover-failed = Could not export the handover report: { $error }
project-reset-default-done = Default Entry split view restored.
project-status-date-failed = Could not set the status date.
project-status-date-saved = Status date set to { $date }.
project-edit-conflict = 다른 곳에서 프로젝트가 변경되었습니다. 초안은 유지됩니다. 저장 전에 새로고침하세요.
project-edit-conflict-revisions = 예상 리비전 { $expected }, 현재 리비전 { $current }.
project-predecessor-conflict = 종속성이 작업 제약 또는 마감일과 충돌합니다.
project-row-label = 행 { $row }
project-redo-done = 다시 실행이 적용되었습니다.
project-paste-done = { $rows }개 행을 붙여넣었습니다.
project-zoom-day = 일
project-gantt-week-label = 주 { $date }
project-gantt-quarter-label = Q{ $quarter } { $year }
project-gantt-keyboard-hint = Alt+왼쪽/오른쪽으로 막대를 이동하고 Enter로 작업을 선택합니다.

# #4287 — 자연어 프로젝트 계획 입력
project-intake-open = AI로 일정 만들기
project-intake-short = AI
project-intake-title = AI로 일정 만들기
project-intake-hint = 프로젝트를 자연어로 설명하세요. 플래너가 편집 가능한 초안을 만듭니다. 게시하기 전까지 프로젝트, 할당, 알림에는 아무것도 확정되지 않습니다.
project-intake-suggestions-label = 요청 예시
project-intake-example-schedule = 일정 만들기
project-intake-example-schedule-prompt = 200명의 엔지니어로 36개월 동안 상업용 항공기 개발 일정을 만드세요.
project-intake-example-allocate = 팀 배정
project-intake-example-allocate-prompt = 역할별로 팀을 배정하고 과부하인 사람을 보여 주세요.
project-intake-example-delay = 지연 설명
project-intake-example-delay-prompt = 프로젝트 지연과 마감을 막는 원인을 설명하세요.
project-intake-example-compare = 수정 마감 비교
project-intake-example-compare-prompt = 수정 마감을 현재 예측과 비교하고 차이를 보여 주세요.
project-intake-brief-label = 프로젝트 개요
project-intake-brief-placeholder = 예: 200명의 엔지니어로 36개월 동안 상업용 항공기 개발 일정을 만드세요.
project-intake-submit = 초안 만들기
project-intake-manual = 이 개요로 수동 계속
project-intake-drafts = 초안
project-intake-resume = 이어서 하기
project-intake-no-drafts = 아직 계획 초안이 없습니다.
project-intake-nothing-committed = 입력 중에는 프로젝트 행, 할당, 알림이 생성되지 않습니다.
project-intake-constraints = 알려진 제약
project-intake-name = 초안 이름
project-intake-start-date = 시작 날짜
project-intake-target-finish = 종료 날짜
project-intake-horizon = 기간(개월)
project-intake-headcount = 인원 상한
project-intake-budget = 예산
project-intake-currency = 통화
project-intake-calendar = 현장 달력
project-intake-calendar-none = 표준 달력
project-intake-calendar-site = 현장 달력
project-intake-save-constraints = 제약 저장
project-intake-roster = 팀
project-intake-roster-count = 팀 구성원 { $count }명
project-intake-roster-missing = 팀이 없습니다: 역할별로 계획하며 이름별 할당은 사용할 수 없습니다.
project-intake-missing-title = 플래너가 아직 확인해야 할 항목
project-intake-no-missing = 결과를 바꾸는 누락은 없습니다.
project-intake-assumptions = 가정 및 한계
project-intake-tasks = 초안 작업
project-intake-followup = 후속 요청 또는 변경
project-intake-followup-placeholder = 확정하지 않고 제약을 추가하거나 초안을 다듬으세요.
project-intake-send = 초안 업데이트
project-intake-cancel = 초안 취소
project-intake-question-label = 계획을 바꾸지 않고 질문
project-intake-question-placeholder = 누가 과부하인가요?
project-intake-ask = 질문
project-intake-status = 초안 상태
project-intake-cancelled = 초안이 취소되었습니다. 프로젝트에는 아무것도 확정되지 않았습니다.
project-intake-loading = 초안 불러오는 중…
project-intake-saving = 초안 업데이트 중…
project-intake-asking = 초안 확인 중…
project-intake-error = 계획 초안을 업데이트할 수 없습니다.
project-intake-unavailable = 계획을 사용할 수 없습니다. 개요가 유지됩니다. 수동으로 계속하세요.
project-intake-disabled = 자동화가 꺼져 있습니다. 개요가 유지됩니다. 수동으로 계속하세요.
project-intake-viewer = 뷰어 권한은 읽기 전용입니다. 개요가 유지됩니다. 수동으로 계속하세요.
project-intake-conflict = 프로젝트 또는 초안이 변경되었습니다. 초안을 다시 불러오고 다시 시도하세요.
project-intake-question-readonly = 읽기 전용 답변입니다. 계획은 변경되지 않았습니다.
project-intake-suggest-schedule = AI로 일정 만들기
project-intake-suggest-allocate = 팀 배정
project-intake-suggest-delay = 지연 설명
project-intake-suggest-deadline = 수정 마감 비교
project-intake-suggest-overloaded = 누가 과부하인가요?
project-intake-suggest-missing = 게시 전 누락 항목 보기

# #4278 — actuals entry, baseline revision comparison and export loss decision
project-record-actuals = 실적 입력
project-actuals-title = 실적 입력: { $task }
project-actuals-hint = 실제 진척, 남은 작업, 기간별 실제 시간을 입력하세요. 일관되지 않은 값은 저장 전에 표시됩니다.
project-actuals-task = 작업
project-actuals-status-date = 상태 날짜
project-actuals-start = 실제 시작
project-actuals-finish = 실제 완료
project-actuals-remaining-duration = 남은 기간(일)
project-actuals-remaining-work = 남은 작업(시간)
project-actuals-physical = 물리적 완료율
project-actuals-percent-work = 작업 완료율
project-actuals-percent-complete = 완료율
project-actuals-work = 기간별 실제 작업(한 줄: YYYY-MM-DD=시간)
project-actuals-work-placeholder = 2026-03-02=8
project-actuals-work-invalid = 실제 작업 { $line }번째 줄은 YYYY-MM-DD=시간 형식이어야 합니다.
project-actuals-number-invalid = { $field }은(는) 숫자여야 합니다.
project-actuals-select-task = 먼저 작업이 있는 프로젝트를 선택하세요.
project-actuals-saving = 실적 저장 중…
project-actuals-saved = { $task }의 실적을 저장했습니다.
project-actuals-failed = 실적을 저장하지 못했습니다.
project-actuals-confirm = 실적 저장
project-baseline-compare-title = 기준선 수정본 비교
project-baseline-compare-summary = 이전 r{ $previous } ({ $previousApprover }) → 최신 r{ $latest } ({ $latestApprover })
project-baseline-compare-changed = 수정본 간 { $count }개 작업이 변경됨
project-baseline-compare-none = 두 수정본 간에 변경된 작업 값이 없습니다.
project-baseline-compare-work = 작업
project-baseline-compare-cost = 비용
project-export-csv-loss = 이 형식은 승인된 기준선이나 추적 필드를 보존할 수 없습니다. 영향 행: { $rows }
project-export-csv-ack = 축소된 CSV 그대로 내보내기
project-total-baseline-work = 기준 작업
project-total-forecast-work = 예측 작업

# #4276 — task scheduling, constraints and Task Inspector
project-schedule-direction = 일정 방향
project-schedule-direction-forward = 프로젝트 시작부터
project-schedule-direction-backward = 프로젝트 완료부터
project-schedule-direction-failed = 일정 방향을 변경하지 못했습니다: { $error }
project-task-inspector = 작업 검사기
project-task-scheduling = 일정
project-task-constraint = 제약
project-task-constraint-date = 제약 날짜
project-task-deadline = 마감일
project-task-scheduling-save = 일정 저장
project-task-scheduling-saving = 일정 저장 중…
project-task-scheduling-saved = 일정이 저장되었습니다.
project-task-scheduling-failed = 일정을 저장하지 못했습니다: { $error }
project-schedule-rules-ack = 이 일정 규칙을 이해합니다
project-schedule-rules-confirm = 이 변경을 적용하기 전에 일정 규칙을 확인하고 승인하세요.
project-constraint-asap = 가능한 한 빨리
project-constraint-alap = 가능한 한 늦게
project-constraint-snet = 시작일은 다음 날짜 이후
project-constraint-snlt = 시작일은 다음 날짜 이전
project-constraint-fnet = 완료일은 다음 날짜 이후
project-constraint-fnlt = 완료일은 다음 날짜 이전
project-constraint-mso = 시작일 지정
project-constraint-mfo = 완료일 지정
project-link-fs = 완료 → 시작
project-link-ss = 시작 → 시작
project-link-ff = 완료 → 완료
project-link-sf = 시작 → 완료
project-dependency-state-upcoming = 예정
project-dependency-state-satisfied = 충족됨
project-dependency-state-blocking = 차단 중
project-conflict-cycle = 종속성 순환
project-conflict-constraint = 제약 충돌
project-conflict-start-no-later = 시작이 최지연 시작 제약을 초과했습니다
project-conflict-finish-no-later = 완료가 최지연 완료 제약을 초과했습니다
project-conflict-deadline = 마감일 초과
project-conflict-negative-float = 음수 여유 시간
project-conflict-constraint-date-missing = 제약 날짜 누락
project-conflict-manual-constraint = 수동 작업은 제약을 무시합니다
project-conflict-manual-link = 수동 작업은 연결을 무시합니다
project-conflict-project-finish = 프로젝트 완료 충돌
project-conflict-generic = 일정 충돌
project-analysis-negative-float = 음수 여유 시간
project-inspector-no-conflicts = 일정 충돌이 없습니다.
project-inspector-none = 주도 선행 작업 없음
project-inspector-delays = 이 작업으로 지연됨
project-inspector-no-milestones = 후속 마일스톤이 없습니다.
project-inspector-driving-predecessor = 주도 선행 작업
project-inspector-restriction = 제어 제약
project-inspector-calendar = 제어 달력
project-inspector-remaining-float = 남은 여유 시간
project-inspector-dates = 예정 시작 / 완료
project-inspector-conflicts = 충돌
project-inspector-dependencies = 종속성 상태
project-inspector-downstream-milestones = 후속 마일스톤 영향
project-task-calendar-task = 작업 달력 { $uid }
project-task-calendar-project = 프로젝트 달력

project-accelerate-action = Simulate earlier delivery
project-accelerate-months = Months earlier
project-accelerate-title = Earlier delivery scenario
project-accelerate-select-project = Select a project to simulate earlier delivery.
project-accelerate-loading = Simulating earlier delivery…
project-accelerate-unavailable = Simulation unavailable: { $error }
project-accelerate-stale = The preview was discarded because the project changed.
project-accelerate-move-staff = { $task }: { $from } → { $to } ({ $hours }h)
project-accelerate-move-date = { $task }: { $from } → { $to }
project-accelerate-pin = Pin package
project-accelerate-pinned = Pinned: { $tasks }
project-accelerate-goal-line = { $title }: { $baseline } → { $projected }
project-accelerate-gap = Residual gap: { $days } working days (~{ $months } months)
project-accelerate-driving-path = Driving path
project-accelerate-bottleneck = Bottleneck
project-accelerate-peak-load = Peak load
project-accelerate-before = before
project-accelerate-cost-delta = Cost delta
project-accelerate-roster = Roster: { $count } existing people, no headcount increase
project-accelerate-moves = People moved / package changes
project-accelerate-risks = Residual risks
project-accelerate-assumptions = Evidence and assumptions
project-accelerate-goals = Linked Goals milestones
project-accelerate-compare = Compare in Tracking Gantt
project-accelerate-why = Why not earlier?
project-accelerate-approve = Approve selected revision
project-accelerate-reject-all = Reject all alternatives
project-accelerate-revision = Bound to revision { $revision }
project-accelerate-month-rule = Month-end rule: { $rule }
project-accelerate-original = Current finish
project-accelerate-requested = Requested finish
project-accelerate-feasible = Target feasible
project-accelerate-infeasible = Target infeasible
project-accelerate-baseline = Approved baseline
project-accelerate-earliest = Earliest legal finish: { $date }
project-accelerate-controlling = Controlling activities
project-accelerate-approve-required = Explicit approval is required before any change is saved.
project-accelerate-no-candidates = No legal alternative meets the requested date.
project-accelerate-compare-status = Showing { $candidate } against the unchanged plan in Tracking Gantt.
project-accelerate-no-gap = The requested date is already feasible within the existing roster.
project-accelerate-approve-confirm = Apply the selected alternative to the project? The original baseline and actuals are preserved.
project-accelerate-saving = Saving approved revision…
project-accelerate-approve-failed = Could not approve the selected alternative.
project-accelerate-approved = Approved and applied to revision { $revision }.
project-accelerate-rejected = All proposed alternatives rejected; the unchanged plan is kept.

# #4291 — generated Project plan review and exactly-once publication
project-planning-actions = Actions
project-planning-add-recipient = Add recipient
project-planning-approved-revision = Approving revision { $revision }
project-planning-approve-publish = 승인 및 게시
project-planning-assignments = Assignments
project-planning-assumptions = Assumptions
project-planning-before-after = Before { $beforeFinish } / { $beforeCost } → after { $afterFinish } / { $afterCost }
project-planning-binding = Bound to project { $project }, source revision { $source }, availability snapshot { $snapshot }
project-planning-booked = Booked (h)
project-planning-cancel = Cancel draft
project-planning-cancelled = Draft cancelled; nothing was published.
project-planning-capacity = Capacity (h)
project-planning-change-counts = +{ $added } added · -{ $removed } removed · ~{ $changed } changed
project-planning-change-summary = Change summary
project-planning-committed-ids = Committed tasks: { $tasks } · assignments: { $assignments } · resources: { $resources }
project-planning-committed-list = Committed IDs
project-planning-confirm-external = I have separate authorization to send external communications
project-planning-confirm-review = I reviewed the changed proposal and its conflicting rows.
project-planning-conflicts = The plan changed and needs review before publishing:
project-planning-cost-detail = Partial: { $unrated }h unrated, { $unstaffed }h unstaffed
project-planning-critical-path = Critical path
project-planning-dates = Dates
project-planning-dates-affected = Dates affected
project-planning-dates-value = { $start } → { $finish } (target { $target })
project-planning-downstream = Downstream actions
project-planning-draft-meta = Draft revision { $revision } · { $status }
project-planning-edit-failed = Could not update the row: { $error }
project-planning-edit-saved = Plan draft updated.
project-planning-effort = Effort range (h)
project-planning-empty = No generated plan drafts to review.
project-planning-empty-rows = No rows.
project-planning-estimate-cost = Estimated cost
project-planning-estimate-work = Estimated work
project-planning-existing-project = Existing project { $id }
project-planning-export = Export capabilities
project-planning-gantt = Gantt
project-planning-goal-id = Goal ID
project-planning-goal-link = Goal { $goal } (milestone { $milestone })
project-planning-goal-required = Enter a Goal ID for every selected milestone link.
project-planning-goals-links = Goals links
project-planning-goals-preview = Selected milestone links: { $count }. Publishing never accepts a gate, changes a KPI or replaces an approved target.
project-planning-hours = Hours
project-planning-load-failed = Could not load the plan draft.
project-planning-loading = Loading plan draft…
project-planning-locked = Locked
project-planning-milestones = Dated milestones
project-planning-missing = Missing evidence and invalid inputs
project-planning-mpp-label = Native MPP: { $state }
project-planning-new-project = New project
project-planning-no-assumptions = No assumptions recorded.
project-planning-no-overloads = No capacity overloads.
project-planning-notification-queued = Queued after publication.
project-planning-notifications = Optional notifications
project-planning-open = Review plan
project-planning-open-project = Open project
project-planning-overload = Overload (h)
project-planning-overloads = Overloads
project-planning-people = People
project-planning-picker-title = Generated plan drafts
project-planning-pinned = Pinned
project-planning-preview-only = Preview only; not queued.
project-planning-project = Project
project-planning-published = Published revision { $revision } to project { $project }.
project-planning-publish-failed = Could not publish the plan: { $error }
project-planning-publish-progress = Publishing plan…
project-planning-recipient-email = Email
project-planning-recipient-message = Message
project-planning-recipient-name = Name
project-planning-recipient-preview = Preview recipients and content
project-planning-reconciliation = Reconciliation: { $state }
project-planning-remaining = Remaining (h)
project-planning-rerun-done = Selected packages rerun.
project-planning-rerun-failed = Could not rerun packages: { $error }
project-planning-rerun-hint = Selected packages rerun; pinned decisions stay locked.
project-planning-rerun-selected = Rerun selected packages
project-planning-resource = Resource
project-planning-resource-usage = Resource Usage
project-planning-retry-done = Downstream work retried without recreating the project.
project-planning-retry-downstream = Retry failed downstream work
project-planning-role = Role
project-planning-row-error = Row { $row }: { $message }
project-planning-scope = Scope
project-planning-select-goal = Link milestone { $name } to Goal
project-planning-shortfall = Shortfall: { $days } working day(s)
project-planning-supported = supported
project-planning-title = Plan review
project-planning-unfilled = Unfilled roles
project-planning-units = Units
project-planning-unsupported = unsupported
project-planning-week = Week
project-planning-xml-label = Project XML (.xml): { $state }
project-link-filtered = 해당 작업 또는 마일스톤이 현재 필터에 의해 숨겨져 있습니다.
project-link-archived = 해당 작업 또는 마일스톤이 보관되어 있습니다.
project-link-removed = 해당 작업 또는 마일스톤이 더 이상 이 프로젝트에 없습니다.
project-link-inaccessible = 해당 작업 또는 마일스톤을 열 수 없습니다.

# #4442 — 공개 채용공고, 지원 양식 및 사이트맵.

## HR 공개 제어
hr-vacancy-public-page = 공개 페이지
hr-vacancy-publish = 공개 페이지 게시
hr-vacancy-update-public = 공개 페이지 업데이트
hr-vacancy-withdraw-public = 공개 페이지 철회
hr-vacancy-publish-title = 공개 채용공고 게시
hr-vacancy-edit-public-title = 공개 채용공고 편집
hr-vacancy-public-state = 공개 페이지
hr-vacancy-public-published = 공개 페이지 게시됨
hr-vacancy-public-closed = 공개 사이트에서 철회됨
hr-vacancy-public-internal = 내부 전용 — 공개 페이지 없음
hr-vacancy-public-create-hint = 공개 커리어 페이지에 표시할 준비가 되었을 때만 이 공고를 게시하세요.
hr-vacancy-public-url = 공개 URL
hr-vacancy-public-open = 공개 페이지 열기
hr-vacancy-public-saved = 공개 페이지가 저장되었습니다.
hr-vacancy-public-save-failed = 공개 페이지를 저장하지 못했습니다.
hr-vacancy-public-withdrawn = 공개 페이지가 철회되었습니다. 새 지원이 마감되었습니다.
hr-vacancy-public-withdraw-failed = 공개 페이지를 철회하지 못했습니다.
hr-vacancy-public-withdraw-confirm = 이 공개 페이지를 철회하시겠습니까? 새 지원이 즉시 중단됩니다.
hr-vacancy-employer-label = 고용주
hr-vacancy-description-label = 설명
hr-vacancy-duties-label = 업무
hr-vacancy-location-label = 근무지
hr-vacancy-work-mode-label = 근무 방식
hr-vacancy-work-mode-onsite = 사무실
hr-vacancy-work-mode-hybrid = 하이브리드
hr-vacancy-work-mode-remote = 원격
hr-vacancy-employment-type-label = 고용 형태
hr-vacancy-employment-temporary = 계약직
hr-vacancy-language-label = 공개 페이지 언어
hr-vacancy-deadline-label = 지원 마감일
hr-vacancy-deadline-hint = 선택 사항. 이 날짜 이후에는 지원이 중단됩니다.
hr-vacancy-employer-required = 고용주 이름을 입력하세요.
hr-vacancy-description-required = 설명을 입력하세요.
hr-vacancy-duties-required = 업무를 입력하세요.
hr-vacancy-location-required = 근무지를 입력하거나 원격을 선택하세요.
hr-vacancy-publish-note = 게시하면 공개 페이지가 생성됩니다. HR 내부 메모는 비공개로 유지됩니다.
hr-vacancy-internal-note-public = 내부 채용공고로 저장되었습니다. 명시적으로 게시하기 전에는 공개 페이지가 생성되지 않습니다.
hr-vacancy-applications-title = 지원서
hr-vacancy-applications-count = 지원서 { $count }건
hr-vacancy-applications-empty = 아직 접수된 지원서가 없습니다.
hr-vacancy-applications-restricted = 지원서는 HR 관리자 권한이 필요합니다.
hr-vacancy-applications-load-failed = 지원서를 불러오지 못했습니다.
hr-vacancy-applications-derived-note = 숫자는 이 공고에 저장된 지원서에서 계산됩니다. 서류 심사, 면접, 채용 단계는 저장되지 않습니다.
hr-vacancy-applications-col-name = 지원자
hr-vacancy-applications-col-email = 이메일
hr-vacancy-applications-col-date = 접수일

## 공개 커리어 페이지
hr-careers-open-positions = 채용 중인 포지션
hr-careers-list-description = 이 조직에서 채용 중인 포지션입니다.
hr-careers-list-empty-note = 이 조직에 게시된 채용공고가 없습니다.
hr-careers-no-openings = 현재 채용 중인 포지션이 없습니다.
hr-careers-back = 모든 채용 중인 포지션
hr-careers-employer = 고용주
hr-careers-department = 부서
hr-careers-location = 근무지
hr-careers-location-remote = 원격
hr-careers-work-mode = 근무 방식
hr-careers-work-mode-onsite = 사무실
hr-careers-work-mode-hybrid = 하이브리드
hr-careers-work-mode-remote = 원격
hr-careers-employment-type = 고용 형태
hr-careers-employment-full-time = 정규직
hr-careers-employment-part-time = 시간제
hr-careers-employment-contractor = 계약직
hr-careers-employment-intern = 인턴
hr-careers-employment-temporary = 임시직
hr-careers-posted = 게시일
hr-careers-deadline = 지원 마감
hr-careers-about = 직무 소개
hr-careers-duties = 업무
hr-careers-apply-title = 이 포지션에 지원
hr-careers-contact-hint = 연락처 정보는 이 지원서를 검토하고 응답하는 데에만 사용합니다.
hr-careers-privacy = 이름, 이메일, 전화번호 및 메시지는 이 공고에만 저장되며 승인된 HR 검토자만 볼 수 있습니다.
hr-careers-label-name = 성명
hr-careers-label-email = 이메일
hr-careers-label-phone-optional = 전화번호(선택)
hr-careers-label-message-optional = 자기소개서(선택)
hr-careers-form-errors = 강조 표시된 항목을 수정하세요.
hr-careers-submit = 지원서 제출
hr-careers-confirmation = 감사합니다 — 지원서가 접수되었습니다.
hr-careers-confirmation-note = 이 페이지를 닫아도 됩니다. 입력하신 연락처로 연락드리겠습니다.
hr-careers-closed-title = 채용 마감
hr-careers-closed-message = 이 공고는 더 이상 지원을 받지 않습니다.
hr-careers-not-found-title = 공고를 찾을 수 없음
hr-careers-not-found-message = 이 공고는 존재하지 않거나 이용할 수 없습니다.
hr-careers-rate-limited-title = 요청이 너무 많습니다
hr-careers-rate-limited-message = 다시 제출하기 전에 잠시 기다려 주세요.
hr-careers-unavailable-title = 일시적으로 사용할 수 없음
hr-careers-unavailable-message = 지금은 커리어 페이지를 불러올 수 없습니다.
hr-careers-error-name = 성명을 입력하세요.
hr-careers-error-email = 유효한 이메일 주소를 입력하세요.
hr-careers-error-phone = 유효한 전화번호를 입력하세요.
hr-careers-error-message = 자기소개서가 너무 깁니다.
hr-careers-error-long = 이 항목이 너무 깁니다.

# Missing user-facing strings added for UI coverage
editor-shared-leave-recovery = 로컬 초안을 복원하기 전에 공동 편집을 종료하세요.
project-intake-summary = 작업 { $tasks }개, 예상 완료 { $finish }, 개정 { $revision }
slides-files-new = 새 프레젠테이션
slides-open-device = 기기에서 열기
slides-open-drive = Drive에서 열기
slides-open-recent = 최근
slides-files-actions = 프레젠테이션 작업
slides-files-search-label = 프레젠테이션 검색
slides-files-search-placeholder = 프레젠테이션 검색
slides-files-empty-recent = 최근 프레젠테이션이 없습니다.
slides-files-browse = 찾아보기
slides-files-empty = 아직 프레젠테이션이 없습니다. 새로 만들거나 이 기기 또는 Drive에서 PowerPoint 파일을 여세요.
slides-files-permission = 로그인하여 프레젠테이션을 보세요.
slides-files-unavailable = 현재 프레젠테이션을 사용할 수 없습니다. 연결을 확인하고 다시 시도하세요.
slides-files-read-failure = 프레젠테이션 목록을 읽을 수 없습니다. 다시 시도하세요.
slides-file-last-opened-unknown = 알 수 없음
slides-file-meta = 원본: Drive · 마지막으로 연 시간: {when} · 위치: 내 드라이브
slides-file-actions-menu = 파일 작업
slides-files-search-empty = 검색과 일치하는 프레젠테이션이 없습니다.
slides-drive-loading = Drive에서 파일을 불러오는 중…
slides-drive-empty = Drive에 PowerPoint 파일이 없습니다.
slides-drive-file-meta = Drive · {location}
slides-zoom-reset = 100%
slides-filmstrip-save-order = 순서 저장
campaigns-action-pause = 일시정지
campaigns-action-download-eml = EML 다운로드
campaigns-eml-unavailable = 이 캠페인에 저장된 EML 스냅샷이 없습니다.
campaigns-action-resume = 재개
campaigns-action-stop = 중지
campaigns-add-recipients = 수신자 추가
campaigns-add-recipients-prompt = 수신자 이메일을 쉼표 또는 줄바꿈으로 구분해 입력하세요
campaigns-add-recipients-empty = 이메일 주소를 하나 이상 입력하세요.
campaigns-recipients-added = 수신자 {added}명을 추가했고 중복 {skipped}개를 건너뛰었습니다.
campaigns-add-recipients-failed = 수신자를 추가할 수 없습니다: {message}
campaigns-add-recipients-invalid = 다음 이메일 주소가 유효하지 않습니다: {list}
campaigns-control-failed = 캠페인을 업데이트할 수 없습니다: {message}
campaigns-paused = 캠페인이 일시정지되었습니다.
campaigns-resumed = 캠페인이 재개되었습니다.
campaigns-stopped = 캠페인이 중지되었습니다.
campaigns-control-done = 캠페인이 업데이트되었습니다.
project-import-preview-source-kind = 원본 종류
project-import-preview-schedule-precision = 일정 정밀도
project-import-preview-save-status = 내부 저장 상태
project-import-preview-output-filename = 출력 파일 이름
project-import-preview-affected-tasks = 영향을 받을 것으로 예상되는 작업
project-import-preview-blocked = 이 수정본은 적용할 수 없습니다
project-import-restore-action = 이전 수정본 복원
project-import-restored = 이전 수정본을 {revision}번 수정본으로 복원했습니다.
project-import-preview-stale = 미리보기가 오래되었습니다. 적용하기 전에 수정본을 다시 미리 보세요.
project-import-approval-required = 적용하기 전에 최신 승인을 받으려면 수정본을 다시 미리 보세요.
slides-ai-failed = 슬라이드를 생성하지 못했습니다. 다시 시도하세요.
slides-ai-generating = 슬라이드를 생성하는 중…
slides-ai-prompt-required = 계속하기 전에 프레젠테이션을 설명하세요.
slides-input-destination = 슬라이드 프레젠테이션
slides-default-title = 제목 없는 프레젠테이션
slides-opened = 프레젠테이션 열림
slides-deck-not-found = 프레젠테이션을 찾을 수 없음
slides-open-file = 파일
slides-open-permission = { $file }을(를) 열려면 로그인하세요. 현재 덱은 변경되지 않았습니다.
slides-open-too-large = { $file }이(가) 너무 커서 가져올 수 없습니다. 현재 덱은 변경되지 않았습니다.
slides-open-drive-missing = Drive에서 { $file }을(를) 찾을 수 없습니다. 현재 덱은 변경되지 않았습니다.
slides-open-offline = 오프라인 상태인 것 같습니다. { $file }이(가) 열리지 않았고 현재 덱은 변경되지 않았습니다. 연결된 후 다시 시도하세요.
slides-open-invalid = { $file }을(를) 열 수 없습니다. 파일이 손상되었거나 암호로 보호되었거나 지원되지 않는 프레젠테이션 파일일 수 있습니다. 현재 덱은 변경되지 않았습니다.
slides-open-temporary = 지금은 { $file }을(를) 열 수 없습니다. 현재 덱은 변경되지 않았습니다. 다시 시도하세요.
slides-open-failed = { $file }을(를) 열 수 없습니다. 현재 덱은 변경되지 않았습니다.
slides-open-unsupported = { $file }은(는) 지원되는 프레젠테이션 파일이 아닙니다. .pptx 파일을 선택하세요.
slides-open-cancelled = 열기가 취소되었습니다. 현재 덱이 유지됩니다.
slides-open-importing = { $file } 가져오는 중…
slides-opened-from-drive = Drive에서 열림
