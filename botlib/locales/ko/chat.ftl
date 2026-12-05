# General Bots — ko — Chat turn indicator (#2098)
# One .ftl per feature; keys are identical across all ten locales.

status-sending = 전송 중…
status-slow = 공급자가 느립니다… 아직 대기 중
chat-slow-hint = 모델 응답이 느립니다 — 중지하고 다시 시도할 수 있습니다.

# Engine status, external-send confirmation and author heading (#3257)
chat-engine-status-label = 모델 및 대상
chat-engine-on-this-computer = 이 컴퓨터에서
chat-engine-on-your-network = 사내 네트워크에서
chat-engine-network-with-host = 사내 네트워크에서 ({ $host })
chat-engine-external = 외부
chat-engine-external-with-host = 외부: { $host }
chat-external-confirm-title = 확인
chat-external-confirm-body = { $model }을(를) 선택했습니다. 작성하고 첨부한 내용은 이 컴퓨터 밖의 { $host }(으)로 전송됩니다. 계속할까요?
chat-external-confirm-denied = 이 호스트를 이전에 거부했습니다. 정말 계속할 경우에만 진행하세요.
chat-external-confirm-cancel = 취소
chat-external-confirm-stay-local = 로컬 모델 유지
chat-external-confirm-continue = 계속
chat-author-you = 나
chat-author-assistant = 어시스턴트

# Usage and limits drawer + composer Fast toggle (#3258)
# Same keys in all ten locales; values read from /api/llm/limits only.
chat-usage-trigger = 사용량 및 한도 보기
chat-usage-fast = 빠름
chat-usage-fast-title = 더 빠르고 짧은 답변. 사용량이 늘어납니다.
chat-usage-title = 사용량 및 한도
chat-usage-close = 닫기
chat-usage-limits = 한도
chat-usage-current = 사용 중
chat-usage-no-model = 활성 모델 없음
chat-usage-refresh = 새로 고침
chat-usage-refreshing = 새로 고치는 중…
chat-usage-refresh-failed = 지금은 새로 고칠 수 없습니다.
chat-usage-checked-at = { $time }에 업데이트됨
chat-usage-loading = 한도를 읽는 중…
chat-usage-unavailable = 지금은 사용량과 한도를 사용할 수 없습니다.
chat-usage-empty = 이 서버는 엔진 한도를 보고하지 않습니다.
chat-usage-no-bars = 이 엔진은 한도나 갱신 시각을 보고하지 않습니다. 공급자에게 확인하세요.
chat-usage-local-open = 할당량도 비용도 없습니다. 한도는 이 컴퓨터의 용량입니다.
chat-usage-local-hw = { $device } · 비디오 메모리 { $vram } GB
chat-usage-unlimited = 할당량 없음
chat-usage-provenance = 이 값의 출처: { $parts }
chat-usage-seen = 확인 { $when }
chat-usage-refresh-note = 지금 읽을 수 없어 마지막으로 알려진 값을 표시합니다.
chat-usage-adjust = 설정에서 한도 조정
chat-usage-reset-unknown = 갱신 시각 미보고
chat-usage-value-left-of = { $limit } 중 { $remaining } 남음
chat-usage-value-left = { $remaining } 남음
chat-usage-value-limit = 한도 { $limit }
chat-usage-reset-midnight = 자정에 갱신
chat-usage-reset-at = { $time }에 갱신
chat-usage-reset-on = { $when }에 갱신
chat-usage-window-5h = 5시간 창
chat-usage-window-weekly = 주간 한도
chat-usage-window-requests = 요청
chat-usage-window-tokens = 토큰
chat-usage-window-input = 입력 토큰
chat-usage-window-output = 출력 토큰
chat-usage-window-daily = 일일 한도
chat-usage-window-weekly-opus = 주간 한도 · Opus
chat-usage-window-weekly-sonnet = 주간 한도 · Sonnet
chat-usage-window-plan = 요금제 할당량
chat-usage-status-within = 한도 이내
chat-usage-status-warning = 한도 근접
chat-usage-status-rejected = 할당량 소진
chat-usage-how-live = 새로 고칠 때 서비스에서 읽음
chat-usage-how-answer = 매 답변마다 보고됨
chat-usage-how-none = 할당량이 소진될 때만 알림
chat-usage-source-session = 에이전트 세션
chat-usage-source-service = 서비스에서 읽음
chat-usage-source-turn = 에이전트의 마지막 답변
chat-usage-source-headers = 공급자 응답
chat-usage-silent-codex = Codex가 아직 할당량을 보고하지 않았습니다. [새로 고침]을 누르거나 Codex로 메시지를 보내세요.
chat-usage-silent-claude = Claude Code는 매 답변마다 할당량을 보고하며, 서버 시작 후 아직 답변하지 않았습니다. claude.ai의 설정 › 사용량에서도 확인할 수 있습니다.
chat-usage-silent-antigravity = Antigravity는 여기에서 한도를 보고하지 않습니다. 같은 Google 계정으로 Antigravity에서 할당량을 확인하세요.
chat-usage-silent-plan = 요금제는 매 답변마다 한도를 보고하며, 서버 시작 후 아직 답변이 없습니다.
chat-usage-silent-api-key = 이 공급자는 아직 한도를 보내지 않았습니다. 공급자가 제공하면 매 답변과 함께 도착합니다.
