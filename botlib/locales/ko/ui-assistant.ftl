# Assistant shell — chrome, chat, consent, Drive and Sources (#3293)
#
# Korean. The shell rewrites `.` and `_` to `-` before reading the catalogue
# (modules/01_state.js, A.t), so these ids are the dashed form of the
# `assistant.x` / `settings.x` keys the modules call.

# ─── Sidebar, chat header, composer

assistant-new-chat = 새 채팅
assistant-search = 검색…
assistant-drive = Drive
assistant-settings = 설정
assistant-placeholder = 무엇을 도와드릴까요?
assistant-good-morning = 좋은 아침입니다
assistant-good-afternoon = 안녕하세요
assistant-good-evening = 좋은 저녁입니다
assistant-today = 오늘
assistant-yesterday = 어제
assistant-earlier = 이전
assistant-untitled = 제목 없음
assistant-user = 사용자
assistant-copy = 복사
assistant-copied = 복사됨
assistant-wrap = 줄 바꿈
assistant-code-lang = 코드
assistant-text-lang = 텍스트
assistant-nowrap = 줄 바꿈 안 함
assistant-rename = 이름 바꾸기
assistant-delete = 삭제
assistant-delete-confirm = 이 대화를 삭제할까요?
assistant-connected = 연결됨
assistant-connecting = 연결 중…
assistant-disconnected = 연결 끊김
assistant-on-this-computer = 이 컴퓨터에서
assistant-on-your-network = 네트워크에서
assistant-external = 외부
assistant-send = 보내기
assistant-stop = 생성 중지
assistant-attach = 파일 첨부
assistant-sign-out = 로그아웃
assistant-drive-error = Drive를 불러오지 못했습니다.
assistant-reasoning = 추론
assistant-thinking = 생각 중…
assistant-thought-for = 사고 시간
assistant-reconnecting = 다시 연결 중…
assistant-reconnected = 연결이 복구되었습니다
assistant-scroll-bottom = 끝으로 이동
assistant-sources = 소스
assistant-details = 세부 정보
assistant-tool-unavailable = 이 에디션에서는 도구를 사용할 수 없습니다
assistant-save-send = 저장 후 보내기
assistant-wait-response = 응답이 끝날 때까지 기다리세요
assistant-cancel = 취소
assistant-confirm-continue = 계속
assistant-export = 내보내기
assistant-export-md = Markdown으로 내보내기
assistant-export-error = 대화를 내보내지 못했습니다
assistant-print = 인쇄 / PDF

# ─── Errors

assistant-error-generic = 오류가 발생했습니다. 다시 시도해 주세요.
assistant-error-model-unreachable = 언어 모델에 연결하지 못했습니다.
assistant-error-model-auth = 모델 자격 증명이 거부되었습니다.
assistant-error-model-rate-limited = 모델이 요청을 제한하고 있습니다. 잠시 기다려 주세요.
assistant-error-model-error = 모델이 오류를 반환했습니다.
assistant-error-timeout = 요청 시간이 초과되었습니다.
assistant-error-context-exceeded = 이 대화는 모델이 한 번에 읽을 수 있는 길이를 넘었습니다. 새 대화를 시작하거나 더 작은 파일을 보내세요.
assistant-open-model-settings = 모델 설정 열기
assistant-retry = 다시 시도
assistant-load-error = 이 대화를 불러오지 못했습니다.

# ─── Consent and the Virtual Machine permission cards

assistant-consent-title = 권한 요청
assistant-consent-allow = 한 번 허용
assistant-consent-deny = 거부
assistant-consent-granted = 허용됨
assistant-consent-denied = 거부됨
assistant-consent-failed = 결정을 기록하지 못했습니다
assistant-consent-expired = 이 요청은 만료되었습니다.
assistant-consent-forbidden = 이 결정은 여기에서 기록할 수 없습니다.
assistant-consent-open-row = 열린 요청
assistant-vm-agent-chat = 어시스턴트
assistant-vm-wants-file-read = { $agent }이(가) 가상 머신의 파일을 읽으려고 합니다
assistant-vm-wants-file-write = { $agent }이(가) 가상 머신의 파일을 변경하려고 합니다
assistant-vm-wants-file-delete = { $agent }이(가) 가상 머신의 파일을 삭제하려고 합니다
assistant-vm-wants-browser = { $agent }이(가) 가상 머신에서 인터넷에 접속하려고 합니다
assistant-vm-wants-network = { $agent }이(가) 가상 머신에 인터넷에서 패키지를 설치하려고 합니다
assistant-vm-wants-drive-save = { $agent }이(가) 가상 머신의 파일을 Drive에 저장하려고 합니다
assistant-vm-wants-external-save = { $agent }이(가) 가상 머신의 파일을 외부 드라이브({ $provider })로 보내려고 합니다
assistant-vm-repair = 수정된 프로그램 버전
assistant-vm-background = 백그라운드에서 실행
assistant-vm-language = 언어:
assistant-vm-packages = 인터넷에서 설치:
assistant-vm-from = 보낸 곳:
assistant-vm-protected = 이 요청은 에이전트 자격 증명을 건드리므로 한 번만 허용할 수 있습니다.
assistant-vm-allow-once = 한 번 허용
assistant-vm-allow-conversation = 이 대화에서 허용
assistant-vm-allow-all = 모두 허용
assistant-vm-deny = 거부
assistant-vm-allowed-once = 한 번 허용됨
assistant-vm-allowed-conversation = 이 대화에서 허용됨
assistant-vm-allowed-all = 이 대화에서 전체 권한
assistant-vm-chip = 전체 권한: { $agent }
assistant-vm-revoke = 취소
assistant-vm-revoked = 전체 권한이 취소되었습니다
assistant-vm-agent-chat-subject = 어시스턴트
assistant-vm-agent-subject = { $name }
assistant-vm-send-head = 확인
assistant-vm-send-confirm = 지금 보내면 열린 권한 요청이 취소됩니다. 그래도 보낼까요?
assistant-vm-send-go = 보내기
assistant-vm-send-back = 요청으로 돌아가기
assistant-vm-kicker = 권한이 필요합니다
assistant-vm-where = 위치:
assistant-vm-where-vm = 가상 머신
assistant-vm-dest = 대상:
assistant-vm-where-drive = 내 Drive
assistant-vm-where-external = 외부 드라이브({ $provider })
assistant-vm-all-note = 모두 허용: 이 대화에서 이 에이전트의 모든 작업(가상 머신 내부만).
assistant-vm-outside-note = 가상 머신을 벗어납니다. “모두 허용”은 이 작업을 포함하지 않습니다.
assistant-vm-denied = 직접 거부했습니다: 아무것도 실행되지 않았습니다
assistant-vm-shown-typing = { $title }. Alt+P를 눌러 응답하세요.
assistant-vm-still-open = 권한 요청이 아직 열려 있습니다.
assistant-vm-esc-open = 권한 요청이 열려 있습니다. 옵션을 선택하세요. “거부”는 아무것도 실행하지 않습니다.
assistant-vm-waiting-row = 권한을 기다리는 중
assistant-vm-all-scope = 가상 머신 내부만

# ─── Settings chrome

settings-back = 대화로 돌아가기
settings-model = 모델
settings-agent-runtime = 에이전트 모드
settings-current-model = 현재 모델
settings-bg-opacity = 불투명도
settings-bg-scale = 배율
settings-frost = 프로스트 레이어(흐림)
settings-slider-reset = 기본값
settings-retry = 다시 시도
settings-text-small = 작게
settings-text-default = 기본
settings-text-large = 크게
settings-text-xlarge = 아주 크게
settings-preview-windowed = 창 모드 스위트
settings-preview-windowed-title = 창 모드 스위트(미리 보기)
settings-preview-windowed-desc = 채팅을 창으로 열고 모든 앱을 사용할 수 있는 클래식 스위트 창 관리자를 엽니다. 어시스턴트가 기본으로 유지됩니다.
settings-preview-windowed-open = 창 모드 스위트 열기
assistant-agent-label = 에이전트
assistant-agent-on-tip = 에이전트 켜짐: 어시스턴트가 이 컴퓨터에서 명령을 실행할 수 있습니다
assistant-agent-off-tip = 에이전트 꺼짐: 어시스턴트는 텍스트로만 응답합니다
assistant-agent-unavailable = 이 컴퓨터에서는 에이전트 모드를 사용할 수 없습니다. 필요한 항목은 설정 › 모델 › 구독 에이전트에서 확인하세요.

# ─── Drive

drive-name = 이름
drive-size = 크기
drive-modified = 수정됨
drive-root = Drive
drive-loading = 불러오는 중...
drive-empty-title = 아직 파일이 없습니다
drive-empty-desc = 위 버튼으로 파일을 업로드하거나 여기로 끌어다 놓으세요.
drive-empty-search-title = 찾을 수 없음
drive-empty-search-desc = 이름에 “{ $query }”이(가) 포함된 파일이 없습니다.
drive-empty-inbox-desc = 대화에서 첨부한 파일이 여기에 표시됩니다.
drive-empty-desc-long = 위 버튼으로 파일을 업로드하거나 여기로 끌어다 놓으세요. 그런 다음 대화에서 사용할 수 있습니다.
drive-empty-limit = PDF · WORD · EXCEL · 이미지 · 최대
drive-error-title = 불러오기 실패
drive-error-desc = 연결을 확인하고 다시 시도하세요.
drive-uploading = 업로드 중...
drive-upload-done = 업로드 완료
drive-replaced = 교체됨
drive-upload-failed = 실패
drive-upload-failed-title = 업로드가 완료되지 않았습니다
drive-search-empty = 결과 없음
drive-folder-prompt = 새 폴더 이름:
drive-folder-error = 폴더를 만들지 못했습니다
drive-folder-exists = 같은 이름의 항목이 이미 있습니다
drive-delete-confirm = 삭제
drive-rename-exists = 같은 이름의 항목이 이미 있습니다
drive-rename-error = 이름을 바꾸지 못했습니다
drive-download-error = 다운로드 실패
drive-preview-error = 미리 보기 실패
drive-fetching = 파일 불러오는 중...
drive-attached = 파일이 대화에 첨부되었습니다
drive-chat-attachments = 채팅 첨부 파일
drive-conversation-files = 대화 파일
drive-storage-unavailable = 지금은 스토리지를 사용할 수 없습니다.
drive-version-history = 버전 기록
drive-share-link = 공유 링크 복사
drive-copy-link = 링크 복사
drive-versions-loading = 버전 불러오는 중...
drive-versions-empty = 이전 버전이 없습니다. 파일을 덮어쓰면 버전이 자동으로 저장됩니다.
drive-versions-restore = 복원
drive-versions-restored = 버전이 복원되었습니다
drive-versions-denied = 이 파일의 기록을 볼 권한이 없습니다.
drive-versions-restore-denied = 이 버전을 복원할 권한이 없습니다.
drive-link-creating = 링크 만드는 중...
drive-link-denied = 이 파일을 공유할 권한이 없습니다.
attach-pdf-no-preview = 이 브라우저에서는 PDF 미리 보기를 사용할 수 없습니다.
attach-pasted-text = 붙여넣은-텍스트
attach-unavailable = 내용을 사용할 수 없습니다
panel-close = 패널 닫기
suggestion-remove = 제안 삭제
key-models-empty = 공급자가 모델을 반환하지 않았습니다.
key-models-no-match = 그 이름의 모델이 없습니다.

# ─── Sources (MCP servers and Agent Skills)

settings-sources = 소스
settings-sources-heading = 서버와 스킬
settings-sources-desc = 이 어시스턴트가 모든 대화에서 사용할 수 있는 것: 도구를 추가하는 MCP 서버와 절차를 추가하는 에이전트 스킬.
settings-sources-mcp-title = MCP 서버
settings-sources-mcp-hint = 에이전트가 Model Context Protocol로 호출할 수 있는 서버이며, 각각 도구와 UI 리소스를 추가합니다.
settings-sources-loading-mcp = MCP 서버 불러오는 중…
settings-sources-mcp-empty = 등록된 MCP 서버가 없습니다
settings-sources-mcp-empty-hint = “소스” 앱에서 MCP 서버를 추가하면 에이전트 도구가 늘어납니다.
settings-sources-mcp-count = %n개 구성됨
settings-sources-active = 활성
settings-sources-inactive = 비활성
settings-sources-enable = 활성화
settings-sources-disable = 비활성화
settings-sources-tool-single = %n개 도구
settings-sources-tool-count = %n개 도구
settings-sources-skills-title = 에이전트 스킬
settings-sources-skills-hint = SKILL.md 패키지를 붙여넣어 이 봇에 재사용 가능한 절차를 가르치세요.
settings-sources-skills-placeholder = SKILL.md 문서 붙여넣기
settings-sources-skills-import = 스킬 가져오기
settings-sources-loading-skills = 스킬 불러오는 중…
settings-sources-skills-empty = 설치된 스킬이 없습니다
settings-sources-skills-empty-hint = 위에서 첫 SKILL.md 문서를 가져오세요.
settings-sources-skills-count = %n개 설치됨
settings-sources-agent = 에이전트에서
settings-sources-importing = 가져오는 중…
settings-sources-imported = %n개 가져옴
settings-sources-import-failed = 가져오기 실패: %n
settings-sources-paste-first = 먼저 SKILL.md 문서를 붙여넣으세요
settings-sources-toggled = %n개 업데이트됨
settings-sources-toggle-failed = 업데이트 실패: %n
settings-sources-remove = 제거
settings-sources-removed = %n개 제거됨
settings-sources-remove-failed = 제거 실패: %n
settings-sources-remove-confirm = 스킬 %n을(를) 삭제할까요? 되돌릴 수 없습니다.
settings-sources-unavailable = 소스를 사용할 수 없습니다
settings-sources-unavailable-hint = 소스 서비스가 응답하지 않았습니다.
settings-sources-load-failed = 불러오지 못했습니다: %n

# ─── Machine, patterns and file kinds

assistant-loading = 불러오는 중…
file-kind-archive = 압축 파일
file-kind-data-json = 데이터 (JSON)
file-kind-presentation-pptx = 프레젠테이션 (PPTX)
file-kind-spreadsheet-ods = 스프레드시트 (ODS)
file-kind-spreadsheet-xlsx = 스프레드시트 (XLSX)
file-kind-text = 텍스트
file-kind-text-document-odt = 텍스트 문서 (ODT)
machine-configure = 에이전트 구성
machine-disk-used = 사용 중인 디스크
machine-image = 이미지
machine-no-accounts = 연결된 구독 에이전트가 없습니다.
machine-no-activity = 이 세션에 작업이 없습니다.
machine-no-snaps = 복원 지점이 없습니다.
machine-snap-count = 복원 지점
machine-snaps-off = 복원 지점을 사용할 수 없습니다.
memory-delete = 삭제
pattern-none = 없음
quota-no-usage-30-days = 최근 30일 동안 사용량이 없습니다.
shell-sidebar = 사이드바
stay-on-local-model = 로컬 모델 유지
vm-reason-file-not-found = Drive에서 파일을 찾을 수 없습니다
vm-reason-too-large = 100MB 제한을 초과한 파일
vm-verb-drive-save = Drive에 저장
vm-verb-external-save = 외부 드라이브로 보내기
vm-verb-file = 파일

# ─── Login recovery and file naming (carried over from the original file)

login-recovery-save = 저장하고 로그인
login-recovery-saving = 저장 중…
login-recovery-back = 로그인으로 돌아가기
download-failed = 다운로드 실패
no-file-named = “{$q}”라는 이름의 파일이 없습니다.

# ─── Shared keys with a shell-specific wording

assistant-shell-conversations = 대화
assistant-shell-machine = 가상 머신
assistant-shell-close = 닫기
assistant-drive-close = 닫기
assistant-drive-folders = 폴더

# Composer (#3293)
assistant-engine = 엔진
assistant-enter-sends = Enter 전송 · Shift+Enter 줄바꿈
assistant-use-drive-file = Drive 파일 사용

# #3363 — suite audit: explicit empty/denied/unavailable states and mobile recovery.
assistant-auth-retry = 워크스페이스에 다시 연결하는 중입니다. 자동으로 재시도합니다. 연결을 확인하세요.

# #3363 — suite audit: explicit empty/denied/unavailable states and mobile recovery.
assistant-title = 어시스턴트
