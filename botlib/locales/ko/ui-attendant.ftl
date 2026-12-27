# =============================================================================
# General Bots — ko — Attendant (support queue)
#
# Split from ui.ftl (#2087). English is the source of truth: author keys in
# botlib/locales/en/ and never define the same key in two files.
# =============================================================================

# =============================================================================
# ATTENDANT / XRM SCREENS
# =============================================================================
# -----------------------------------------------------------------------------
# XRM Disabled State
# -----------------------------------------------------------------------------
attendant-xrm-disabled = XRM 기능이 활성화되지 않음
attendant-xrm-disabled-desc = Attendant Console에서는 이 봇에 대해 XRM 기능을 활성화해야 합니다. 이를 통해 인간 에이전트는 봇에서 전송된 대화를 수신하고 응답할 수 있습니다.
attendant-xrm-enable-instruction = XRM 기능을 활성화하려면 봇의
attendant-xrm-config-file = 구성.csv
attendant-xrm-create-attendant = 그런 다음
attendant-xrm-attendant-file = 수행자.csv
attendant-xrm-configure-team = 팀 구성을 위한 파일

# -----------------------------------------------------------------------------
# Queue Sidebar
# -----------------------------------------------------------------------------
attendant-title = 교환원 콘솔
attendant-status-online = 온라인
attendant-status-busy = 바쁨
attendant-status-away = 떨어져
attendant-status-offline = 오프라인
attendant-status-ready = 온라인 - 대화 준비 완료
attendant-status-busy-msg = 다른 용무 중 - 대화 처리 중
attendant-status-away-msg = 어웨이 - 곧 돌아올 예정
attendant-status-offline-msg = 오프라인 - 사용할 수 없음

# -----------------------------------------------------------------------------
# Queue Stats
# -----------------------------------------------------------------------------
attendant-waiting = 대기 중
attendant-active = 활성
attendant-resolved = 해결됨
attendant-mine = 광산

# -----------------------------------------------------------------------------
# Queue Filters
# -----------------------------------------------------------------------------
attendant-filter-all = 모두
attendant-filter-waiting = 대기 중
attendant-filter-mine = 광산
attendant-filter-priority = 우선순위

# -----------------------------------------------------------------------------
# Conversation List
# -----------------------------------------------------------------------------
attendant-no-conversations = 대기열에 대화가 없습니다.
attendant-new-conversations-appear = 여기에 새 대화가 표시됩니다.
attendant-unread = 읽지 않음
attendant-typing = 타이핑 중...
attendant-select-conversation = 대화를 선택하세요
attendant-select-conversation-desc = 응답을 시작하려면 대기열에서 대화를 선택하세요.

# -----------------------------------------------------------------------------
# Channel Tags
# -----------------------------------------------------------------------------
attendant-channel-whatsapp = 왓츠앱
attendant-channel-teams = 팀
attendant-channel-instagram = 인스타그램
attendant-channel-web = 웹
attendant-channel-telegram = 텔레그램
attendant-channel-email = 이메일

# -----------------------------------------------------------------------------
# Priority Tags
# -----------------------------------------------------------------------------
attendant-priority-urgent = 긴급
attendant-priority-high = 높음
attendant-priority-normal = 보통

# -----------------------------------------------------------------------------
# Chat Area
# -----------------------------------------------------------------------------
attendant-message-placeholder = 메시지를 입력하세요...
attendant-send = 보내기
attendant-attach-file = 파일첨부
attendant-insert-emoji = 이모티콘 삽입
attendant-quick-responses = 빠른 응답
attendant-transfer = 환승
attendant-resolve = 해결
attendant-more-actions = 추가 작업

# -----------------------------------------------------------------------------
# Quick Responses
# -----------------------------------------------------------------------------
attendant-quick-greeting = 안녕하세요! 오늘은 무엇을 도와드릴까요?
attendant-quick-thanks = 양해해 주셔서 감사합니다.
attendant-quick-checking = 제가 확인해 보겠습니다.
attendant-quick-moment = 잠시만 기다려주세요.

# -----------------------------------------------------------------------------
# Transfer Modal
# -----------------------------------------------------------------------------
attendant-transfer-title = 대화 전송
attendant-transfer-to = 다음으로 환승
attendant-transfer-reason = 이유(선택사항)
attendant-transfer-reason-placeholder = 이 대화를 전달하는 이유는 무엇인가요?
attendant-transfer-cancel = 취소
attendant-transfer-confirm = 환승

# -----------------------------------------------------------------------------
# AI Insights Sidebar
# -----------------------------------------------------------------------------
attendant-ai-insights = AI 인사이트
attendant-ai-summary = 대화 요약
attendant-ai-tips = 팁
attendant-ai-sentiment = 고객 감정
attendant-sentiment-positive = 긍정적
attendant-sentiment-neutral = 중립
attendant-sentiment-negative = 네거티브
attendant-smart-replies = 스마트 답장
attendant-confidence = 자신감
attendant-source = 소스

# -----------------------------------------------------------------------------
# Customer Details
# -----------------------------------------------------------------------------
attendant-customer-details = 고객 세부정보
attendant-customer-name = 이름
attendant-customer-email = 이메일
attendant-customer-phone = 전화
attendant-customer-location = 위치
attendant-customer-tags = 태그

# -----------------------------------------------------------------------------
# Conversation History
# -----------------------------------------------------------------------------
attendant-history = 역사
attendant-history-resolved = 해결됨
attendant-history-transferred = 전송됨
attendant-history-abandoned = 버려진
attendant-view-history = 전체 기록 보기

# -----------------------------------------------------------------------------
# Toast Messages
# -----------------------------------------------------------------------------
attendant-toast-transferred = 대화가 성공적으로 전송되었습니다.
attendant-toast-resolved = 해결된 것으로 표시된 대화
attendant-toast-assigned = 나에게 할당된 대화
attendant-toast-error = 오류가 발생했습니다
attendant-toast-connection-lost = 연결이 끊겼습니다. 다시 연결하는 중...
attendant-toast-connection-restored = 연결이 복원되었습니다.

# semantic i18n key (#2542)
handoff-title = 챗봇 핸드오프 및 분석

# semantic i18n key (#2542)
handoff-tab-queue = 핸드오프 대기열

# semantic i18n key (#2542)
handoff-tab-agents = 상담원

# semantic i18n key (#2542)
handoff-tab-channels = 채널

# semantic i18n key (#2542)
handoff-tab-csat = CSAT

# semantic i18n key (#2542)
handoff-tab-transcripts = 대화 기록

# semantic i18n key (#2542)
handoff-tab-sla = SLA 모니터

# semantic i18n key (#2542)
handoff-transfer-title = 대화 이관

# semantic i18n key (#2542)
handoff-transfer-reason-skill = 스킬 불일치

# semantic i18n key (#2542)
handoff-transfer-reason-workload = 업무량 분산

# semantic i18n key (#2542)
handoff-transfer-reason-escalation = 고객 에스컬레이션

# semantic i18n key (#2542)
handoff-transfer-reason-vip = VIP 처리

# semantic i18n key (#2542)
handoff-placeholder-search-conversations = 대화 검색...
handoff-placeholder-search-transcripts = 키워드 또는 상담원으로 기록 검색...
handoff-placeholder-transfer-note = 인수 상담원을 위한 추가 정보(선택)

# semantic i18n key (#2542)
attendant-placeholder-transfer-reason = 예: 기술 문제, 전문가 필요

# -----------------------------------------------------------------------------
# AI insights placeholder while the model answers
# -----------------------------------------------------------------------------
attendant-insights-analyzing = 분석 중...

# #3363 — suite audit: explicit empty/denied/unavailable states and mobile recovery.
attendant-open-queue = 대화 대기열 열기

# #3438 — Handoff console: queue → claim → resolve → transcript.
handoff-auth-required = Handoff를 열려면 로그인하세요
handoff-queue-error = 대기열을 불러오지 못했습니다: {error}
handoff-summary-pending = 대기 중인 전환
handoff-summary-total = 대기열 총계
handoff-summary-avg-wait = 평균 대기 시간
handoff-summary-longest = 최장 대기
handoff-queue-empty-title = 열린 핸드오프가 없습니다
handoff-queue-empty-desc = 고객이 채팅에서 상담원을 요청하거나(TRANSFER TO HUMAN) 상담원이 대화를 에스컬레이션하면 여기에 표시됩니다.
handoff-claimed-by = {agent}에게 배정됨
handoff-unassigned = 미배정
handoff-unknown-customer = 알 수 없는 고객
handoff-no-topic = 기록된 주제 없음
handoff-wait = 대기
handoff-priority = 우선순위
handoff-claim = 가져오기
handoff-open = 열기
handoff-resolve = 해결
handoff-claimed = 대화를 가져왔습니다
handoff-claim-failed = 가져오기 실패: {error}
handoff-no-conversation = 선택된 대화가 없습니다
handoff-select-agent = 상담원 선택…
handoff-transferred = 대화가 배정되었습니다
handoff-transferred-context = {conversation}이(가) {agent}에게 전환되었습니다.
handoff-transfer-failed = 전환 실패: {error}
handoff-conversation = 대화
handoff-conversation-error = 대화를 불러오지 못했습니다: {error}
handoff-no-session = 이 핸드오프에는 연결된 채팅 세션이 없습니다.
handoff-thread-empty = 이 대화에 저장된 메시지가 아직 없습니다.
handoff-customer = 고객
handoff-agent = 상담원
handoff-reply-sent = 답변이 대화에 저장되었습니다
handoff-reply-failed = 답변 실패: {error}
handoff-rating-none = 평가 없음
handoff-resolved-transcript = 해결됨 — 기록 {id} 저장됨
handoff-resolved = 대화가 해결되었습니다
handoff-resolve-failed = 해결 실패: {error}
handoff-agents-empty = 이 워크스페이스에는 아직 상담원이 없습니다.
handoff-agents-error = 상담원을 사용할 수 없습니다: {error}
handoff-join-agent = 상담원으로 참여
handoff-you = 나
handoff-agent-joined = 이제 상담원입니다
handoff-agent-join-failed = 상담원 자리를 만들지 못했습니다: {error}
handoff-agent-name = 상담원 이름:
handoff-agent-email = 상담원 이메일:
handoff-agent-skills = 기술(쉼표로 구분):
handoff-agent-create-failed = 상담원을 만들지 못했습니다: {error}
handoff-sla-error = SLA를 사용할 수 없습니다: {error}
handoff-sla-no-data = 아직 해결된 대화가 없습니다
handoff-sla-first-response = 첫 응답 < 30초
handoff-sla-resolution = 해결 < 4시간
handoff-sla-csat = CSAT > 4.0
handoff-sla-target = 목표 {target}%
handoff-sla-first-response-short = 첫 응답
handoff-sla-breached = 위반
handoff-sla-no-breaches = 활성 SLA 위반 없음
handoff-transcripts-error = 기록을 사용할 수 없습니다: {error}
handoff-transcripts-empty = 아직 기록이 없습니다. 대화를 해결하면 저장됩니다.
handoff-transcript = 기록
handoff-transcript-empty = 이 기록에는 메시지 스냅샷이 저장되지 않았습니다.
handoff-transcript-notes = 해결 메모
handoff-transcript-error = 기록을 사용할 수 없습니다: {error}
handoff-deflection-empty = 회피 데이터가 없습니다
handoff-deflection-error = 회피 데이터를 사용할 수 없습니다
handoff-analytics-error = 분석을 사용할 수 없습니다: {error}
handoff-analytics-empty = 아직 해결된 대화가 없습니다 — 첫 기록 후 분석이 표시됩니다.
handoff-analytics-transfers = 전환(저장됨)
handoff-analytics-periods = 활동이 있는 날 {count}일
handoff-analytics-avg-wait = 상담원 연결 전 평균 대기
handoff-analytics-avg-handle = 평균 처리 시간
handoff-analytics-satisfaction = 만족도
handoff-channels-error = 채널을 사용할 수 없습니다: {error}
handoff-channels-empty = 아직 채널이 없습니다. 채팅에서 핸드오프가 오면 표시됩니다.
handoff-channel-active = 활성
handoff-channel-waiting = 대기 중
handoff-channel-agents = 상담원
handoff-channel-kind = 종류
handoff-channel-source = 출처
handoff-channel-derived = 대기열에서
handoff-channel-configured = 구성됨
handoff-csat-error = CSAT를 사용할 수 없습니다: {error}
handoff-csat-overall = 종합 점수
handoff-csat-count = 평가 {count}건
handoff-csat-positive = 4 또는 5 평가
handoff-csat-helpfulness = 유용성
handoff-csat-responses = 응답
handoff-csat-collected = 해결 시 수집
handoff-csat-recent = 최근 평가
handoff-csat-empty = 아직 평가가 없습니다
handoff-csat-no-comment = 댓글 없음
handoff-analytics-day-detail = 대기 {wait} · 처리 {handle}
handoff-all-channels = 모든 채널
handoff-channel-webchat = 웹채팅
handoff-channel-whatsapp = WhatsApp
handoff-channel-telegram = Telegram
handoff-channel-email = 이메일
handoff-refresh = 새로고침
handoff-stat-active = 진행 중인 대화
handoff-stat-queue = 대기열
handoff-stat-agents = 사용 가능한 상담원
handoff-stat-wait = 평균 대기(초)
handoff-stat-csat = CSAT 점수
handoff-agents-invite = + 상담원 초대
handoff-agents-export = CSV 내보내기
handoff-col-agent = 상담원
handoff-col-status = 상태
handoff-col-active-chats = 진행 중인 채팅
handoff-col-handled-today = 오늘 처리
handoff-col-avg-handling = 평균 처리 시간
handoff-col-csat = CSAT
handoff-col-skills = 기술
handoff-col-actions = 작업
handoff-deflection-title = 주요 회피 사유
handoff-col-reason = 사유
handoff-col-count = 건수
handoff-col-trend = 추세
handoff-recent-csat = 최근 CSAT 응답
handoff-col-date = 날짜
handoff-col-customer = 고객
handoff-col-channel = 채널
handoff-col-rating = 평가
handoff-col-comment = 댓글
handoff-col-duration = 시간
handoff-col-messages = 메시지
handoff-col-outcome = 결과
handoff-sla-breaches-title = 활성 SLA 위반
handoff-col-conversation = 대화
handoff-col-stage = 단계
handoff-col-elapsed = 경과
handoff-col-sla = SLA
handoff-target-agent = 대상 상담원
handoff-transfer-reason = 전환 사유
handoff-internal-note = 내부 메모
handoff-reply-placeholder = 고객에게 답변 작성…
handoff-reply-send = 답변 보내기
handoff-resolve-title = 대화 해결
handoff-outcome = 결과
handoff-outcome-resolved = 해결됨
handoff-outcome-transferred = 전환됨
handoff-outcome-abandoned = 중단됨
handoff-csat-rating = 고객 평가
handoff-notes = 해결 메모
handoff-notes-placeholder = 이 고객을 위해 무엇을 했습니까?

# --- #3427 attendant join, queue and connection states ---
attendant-queue-loading = 대화 불러오는 중…
attendant-queue-empty = 대기 중인 대화가 없습니다
attendant-filter-empty = 이 필터에 맞는 대화가 없습니다.
attendant-filter-queue = 대화 필터
attendant-join-title = 상담원으로 참여
attendant-join-desc = 이 로그인 계정을 등록하면 봇에서 전달된 대화를 받을 수 있습니다.
attendant-join = 상담원으로 참여
attendant-joining = 참여 중…
attendant-join-failed = 상담원으로 참여할 수 없습니다.
attendant-join-first = 대화를 맡기 전에 상담원으로 참여하세요.
attendant-join-rejoin = 이전 세션이 종료되었습니다. 다시 참여하면 대화를 받을 수 있습니다.
attendant-not-joined = 참여 안 함
attendant-status-not-joined = 참여하면 대화를 받을 수 있습니다
attendant-status-waiting = 대기 중
attendant-status-queued = 대기열
attendant-status-assigned = 배정됨
attendant-status-active = 진행 중
attendant-status-resolved = 해결됨
attendant-anonymous = 익명
attendant-you = 나
attendant-claim = 맡기
attendant-claim-next = 다음 대화 맡기
attendant-claim-next-title = 대기열의 다음 대화를 맡습니다 (N)
attendant-claim-next-hint = 대기열 다음 · N 키
attendant-claim-next-empty = 대기 중인 대화가 없습니다. 대기열이 비어 있습니다.
attendant-claim-next-taken = 다른 상담원이 해당 대화를 맡았습니다. 대기열을 새로 고쳤습니다.
attendant-claim-next-denied = 다음 대화를 맡기 전에 상담원으로 참여하세요.
attendant-claim-next-unavailable = 현재 대기열을 사용할 수 없습니다. 다시 시도하세요.
attendant-claim-next-success = {name} 맡음 · 대기열 위치 {position}
attendant-claim-next-in-progress = 다음 대화를 맡는 중…
attendant-retry = 다시 시도
attendant-connection-offline = 오프라인
attendant-connection-live = 실시간
attendant-connection-polling = 주기적 갱신
attendant-sign-in-required = 상담원 콘솔을 사용하려면 로그인하세요.
attendant-forbidden = 상담원 콘솔을 사용할 권한이 없습니다.
attendant-server-error = 상담원 서비스를 사용할 수 없습니다. 다시 시도하세요.
attendant-http-error = 요청 실패 ({status})
attendant-history-empty = 이전 대화가 없습니다.
attendant-no-messages = 아직 메시지가 없습니다.
attendant-intent-empty = 메시지를 기다리는 중…
attendant-intent-general = 일반 문의
attendant-summary-empty = 선택한 대화 없음
attendant-ai-intent = 감지된 의도
attendant-transfer-no-agents = 다른 상담원이 온라인 상태가 아닙니다.
attendant-select-attendant = 먼저 상담원을 선택하세요.
attendant-select-first = 먼저 대화를 선택하세요.
attendant-toast-joined = 상담원으로 온라인 상태입니다.
attendant-toast-message-sent = 메시지를 보냈습니다
attendant-toast-message-accepted = 메시지가 전달 대기로 접수되었습니다
attendant-toast-new-conversation = 대기열에 새 대화가 있습니다
attendant-toast-new-message = {name}님의 새 메시지
attendant-toast-transfer-in = 대화가 나에게 전달되었습니다
attendant-just-now = 방금
attendant-reply-greeting = 안녕하세요! 오늘 어떻게 도와드릴까요?
attendant-reply-help = 기꺼이 도와드리겠습니다. 확인해 보겠습니다.
attendant-reply-anything = 더 도와드릴 일이 있을까요?
attendant-polish = AI로 메시지 다듬기
attendant-polish-disabled = 메시지 다듬기가 비활성화되어 있습니다.
attendant-polish-done = 메시지를 다듬었습니다.
attendant-polish-empty = 먼저 메시지를 입력하세요.
attendant-quick-anything = 더 도와드릴 일이 있을까요?
attendant-status-abandoned = 중단됨

# --- #4727 attendant MVP: fixture, canned responses, tags and wrap-up ---
attendant-fixture-load = 샘플 데이터 불러오기
attendant-fixture-ready = 상담원 샘플 데이터가 준비되었습니다.
attendant-fixture-forbidden = 샘플 데이터를 불러오려면 관리자 권한이 필요합니다.
attendant-fixture-failed = 샘플 데이터를 불러오지 못했습니다: {error}
attendant-canned-load-failed = 정형 응답을 불러오지 못했습니다.
attendant-tags-edit = 대화 태그 편집
attendant-tags-title = 대화 태그
attendant-tags-empty = 적용된 태그 없음
attendant-tags-none-available = 사용 가능한 태그 없음
attendant-tags-save = 태그 저장
attendant-tags-saved = 태그를 저장했습니다
attendant-tags-load-failed = 태그를 불러오지 못했습니다.
attendant-wrap-up-title = 대화 마무리
attendant-wrap-up-code = 마무리 코드
attendant-wrap-up-code-none = 마무리 코드 없음
attendant-wrap-up-no-codes = 사용 가능한 마무리 코드 없음
attendant-wrap-up-notes = 마무리 메모
attendant-wrap-up-notes-placeholder = 기록용 해결 메모를 추가하세요
attendant-wrap-up-follow-up = 후속 조치 필요
attendant-wrap-up-follow-up-date = 후속 조치 날짜
attendant-wrap-up-confirm = 종료 및 마무리
attendant-wrap-up-codes-load-failed = 마무리 코드를 불러오지 못했습니다.
attendant-wrap-up-failed = 대화를 마무리하지 못했습니다: {error}
attendant-toast-wrap-up-done = 대화를 마무리했습니다
