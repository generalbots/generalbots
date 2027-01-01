# =============================================================================
# General Bots — ko — Settings
#
# Split from ui.ftl (#2087). English is the source of truth: author keys in
# botlib/locales/en/ and never define the same key in two files.
# =============================================================================

# -----------------------------------------------------------------------------
# Settings
# -----------------------------------------------------------------------------
settings-title = 설정
settings-general = 일반
settings-account = 계정
settings-notifications = 알림
settings-privacy = 개인정보 보호
settings-security = 보안 설정

# -----------------------------------------------------------------------------
# Settings navigation of the assistant shell (#3293)
# -----------------------------------------------------------------------------
settings-persona = 페르소나
settings-back-to-chat = 대화로 돌아가기
settings-sign-out = 로그아웃
settings-language = 언어
settings-theme = 테마
settings-theme-light = 빛
settings-theme-dark = 어둠
settings-theme-system = 시스템
settings-save = 변경 사항 저장
settings-saved = 설정이 성공적으로 저장되었습니다.
settings-create-api-key = API 키 생성
settings-api-key-name = 키 이름
settings-api-key-scopes = 범위(쉼표로 구분)
settings-api-key-scopes-hint = 기본 "사용자" 범위의 경우 비워 두세요.
settings-api-key-expiry = (일) 후에 만료됩니다.
settings-api-key-expiry-hint = 만료되지 않으려면 비워 두세요.
settings-add-webhook = 웹훅 추가
settings-webhook-url = 웹훅 URL
settings-webhook-events = 이벤트(쉼표로 구분)
settings-webhook-events-hint = 모든 이벤트를 수신하려면 비워 두세요.
settings-timezone = 시간대
settings-date-format = 날짜 형식
settings-time-format = 시간 형식

# -----------------------------------------------------------------------------
# Settings - Language & Localization
# -----------------------------------------------------------------------------
settings-language-desc = 선호하는 언어를 선택하세요
settings-display-language = 표시 언어
settings-language-affects = 애플리케이션의 모든 텍스트에 영향을 미칩니다.
settings-date-format-desc = 날짜 표시 방법
settings-time-format-desc = 12시간제 또는 24시간제
settings-language-changed = 언어가 성공적으로 변경되었습니다
settings-reload-required = 변경 사항을 적용하려면 페이지를 다시 로드해야 합니다.

# Settings - Profile
settings-profile-desc = 개인 정보 및 기본 설정 관리
settings-profile-photo = 프로필 사진
settings-profile-photo-desc = 귀하의 프로필 사진이 다른 사용자에게 표시됩니다.
settings-upload-photo = 사진 업로드
settings-remove-photo = 제거
settings-basic-info = 기본정보
settings-display-name = 표시 이름
settings-username = 사용자 이름
settings-email-address = 이메일 주소
settings-bio = 바이오
settings-bio-placeholder = 자신에 대해 말해 보세요...
settings-contact-info = 연락처 정보
settings-phone-number = 전화번호
settings-location = 위치
settings-website = 웹사이트

# Settings - Security
settings-security-desc = 강화된 보안으로 계정을 보호하세요
settings-change-password = 비밀번호 변경
settings-change-password-desc = 보안 강화를 위해 정기적으로 비밀번호를 업데이트하세요.
settings-current-password = 현재 비밀번호
settings-new-password = 새 비밀번호
settings-confirm-password = 새 비밀번호 확인
settings-update-password = 비밀번호 업데이트
settings-2fa = 2단계 인증
settings-2fa-desc = 계정에 추가 보안 계층을 추가하세요
settings-authenticator-app = 인증자 앱
settings-authenticator-desc = 2FA 코드용 인증 앱 사용
settings-enable-2fa = 2FA 활성화
settings-disable-2fa = 2FA 비활성화
settings-active-sessions = 활성 세션
settings-active-sessions-desc = 활성 로그인 세션을 관리하세요
settings-this-device = 이 장치
settings-terminate-session = 종료
settings-terminate-all = 다른 모든 세션 종료

# Settings - Appearance
settings-appearance = 외관
settings-appearance-desc = 애플리케이션의 모양을 사용자 정의하세요.
settings-theme-selection = 테마
settings-theme-selection-desc = 원하는 색상 테마를 선택하세요
settings-theme-blue = 블루
settings-theme-purple = 보라색
settings-theme-green = 녹색
settings-theme-orange = 오렌지
settings-layout-preferences = 레이아웃 환경설정
settings-compact-mode = 컴팩트 모드
settings-compact-mode-desc = 더 많은 콘텐츠를 위해 간격을 줄입니다.
settings-show-sidebar = 사이드바 표시
settings-show-sidebar-desc = 항상 탐색 사이드바 표시
settings-animations = 애니메이션
settings-animations-desc = UI 애니메이션 및 전환 활성화

# Settings - Notifications
settings-notifications-title = 알림
settings-notifications-desc = 알림 수신 방법 제어
settings-email-notifications = 이메일 알림
settings-direct-messages = 직접 메시지
settings-direct-messages-desc = 새로운 다이렉트 메시지에 대한 이메일 받기
settings-mentions = 언급
settings-mentions-desc = 누군가가 귀하를 언급하면 이메일을 받습니다.
settings-weekly-digest = 주간 다이제스트
settings-weekly-digest-desc = 주간 활동 요약을 받아보세요.
settings-marketing = 마케팅
settings-marketing-desc = 뉴스 및 제품 업데이트 받기
settings-push-notifications = 푸시 알림
settings-enable-push = 푸시 알림 활성화
settings-enable-push-desc = 브라우저 푸시 알림 수신
settings-notification-sound = 소리
settings-notification-sound-desc = 알림 소리 재생
settings-in-app-notifications = 인앱 알림

# Settings - Storage
settings-storage = 저장
settings-storage-desc = 저장용량 사용량 관리
settings-storage-usage = 스토리지 사용량
settings-storage-used = { $total } 중 { $used } 사용됨
settings-storage-upgrade = 스토리지 업그레이드

# Settings - Privacy
settings-privacy-title = 개인정보 보호
settings-privacy-desc = 개인 정보 보호 설정 관리
settings-data-collection = 데이터 수집
settings-analytics = 분석
settings-analytics-desc = 익명의 사용 데이터를 보내 개선에 도움을 주세요.
settings-crash-reports = 충돌 보고서
settings-crash-reports-desc = 충돌 보고서 자동 보내기
settings-download-data = 데이터 다운로드
settings-download-data-desc = 모든 데이터의 사본을 받으세요
settings-delete-account = 계정 삭제
settings-delete-account-desc = 계정과 모든 데이터를 영구적으로 삭제합니다.
settings-delete-account-warning = 이 작업은 취소할 수 없습니다.

# Settings - Billing
settings-billing = 청구
settings-billing-desc = 구독 및 결제 방법 관리
settings-current-plan = 현재 계획
settings-free-plan = 무료 플랜
settings-pro-plan = 프로 플랜
settings-enterprise-plan = 엔터프라이즈 플랜
settings-upgrade-plan = 업그레이드 계획
settings-payment-methods = 결제 방법
settings-add-payment = 결제 수단 추가
settings-billing-history = 청구 내역

# -----------------------------------------------------------------------------
# OAuth Account Linking (Settings)
# -----------------------------------------------------------------------------
oauth-connected-accounts = 연결된 계정
oauth-connect = 연결하다
oauth-unlink = 연결 해제
oauth-not-connected = 연결되지 않음
oauth-linked = 연결됨
oauth-no-accounts = 아직 연결된 계정이 없습니다.
oauth-loading = 연결된 계정 로드 중…

## Payment cards (Stripe SetupIntent)
cards-title = 결제 및 카드
cards-saved = 저장된 카드
cards-hint = 카드는 당사의 결제 제공업체에 의해 안전하게 보관됩니다. 카드 번호는 우리 서버에 절대 도달하지 않습니다.
cards-add = 카드 추가
cards-add-first = 첫 번째 카드 추가
cards-none = 아직 저장된 카드가 없습니다.
cards-empty-hint = 자동 청구 및 더 빠른 결제를 활성화하려면 카드를 추가하세요. 카드 정보를 입력하기 위해 당사의 보안 결제 제공업체로 리디렉션됩니다.
cards-default = 기본값
cards-set-default = 기본값 설정
cards-default-btn = 기본 카드
cards-remove = 제거
cards-remove-confirm = 이 카드를 삭제하시겠습니까?
cards-expires = 만료
cards-load-error = 저장된 카드를 로드할 수 없습니다.
cards-add-error = 카드를 추가할 수 없습니다.
cards-default-error = 기본값을 업데이트할 수 없습니다.
cards-remove-error = 카드를 제거할 수 없습니다.
cards-default-updated = 기본 카드가 업데이트되었습니다.
cards-removed = 카드가 삭제됨

# Settings → Model (#2568)
mdl-title = 모델
mdl-subtitle = 어시스턴트가 생각하는 위치입니다. 이 컴퓨터에서 실행되는 모델, 공급자 엔드포인트, 무료 호스팅 모델 또는 구독 에이전트를 선택하세요.
mdl-current = 현재 모델
mdl-where = 어시스턴트가 생각하는 위치
mdl-local = 이 컴퓨터
mdl-own = 조직 서버 또는 공급자 키
mdl-free = 무료 호스팅 모델
mdl-active = 사용 중
mdl-endpoint = 엔드포인트 URL
mdl-model = 모델
mdl-key = API 키
mdl-key-stored = 키 저장됨
mdl-test = 테스트
mdl-save = 저장
mdl-test-ok = 연결 가능, 지연 %ms ms
mdl-test-fail = 실패: %e
mdl-testing = 테스트 중…
mdl-saving = 저장 중…
mdl-saved = 저장되었습니다. 다음 메시지부터 적용됩니다.
mdl-swapped = 준비 완료. 새 모델이 활성화되었습니다.
mdl-restart = 저장되었습니다. 새 모델을 사용하려면 앱을 다시 시작하세요.
mdl-admin-only = 관리자만 모델을 변경할 수 있습니다.
mdl-loading = 불러오는 중…
mdl-local-active = 활성 로컬 모델: %m
mdl-local-hint = On-device AI 페이지에서 모델을 선택하면 여기에서 사용할 수 있습니다.
mdl-local-open = On-device AI 열기
mdl-free-note = 작성하고 첨부한 내용은 %h 로 전송됩니다.
mdl-inconsistent = 모델 구성이 일치하지 않습니다.
mdl-restore-free = 무료 모델로 복원
mdl-confirm-external = 작성하고 첨부한 내용은 이 컴퓨터 외부의 %h 로 전송됩니다. 계속할까요?
mdl-scope-machine = 이 컴퓨터
mdl-scope-network = 조직 서버 (%h)
mdl-scope-external = 외부 호스트 (%h)
mdl-unavailable = 이 서버는 모델 API를 제공하지 않습니다.
mdl-acp = 구독 에이전트
mdl-acp-hint = 에이전트는 시스템의 나머지와 분리되어 이 컴퓨터의 격리된 가상 머신에서 실행됩니다. 구독은 그 에이전트를 통해 응답하며, 채팅 엔진 메뉴에서 선택합니다.
mdl-acp-none = 아직 연결된 구독 계정이 없습니다.
mdl-acp-connect = 계정 연결
mdl-acp-use = 채팅에서 사용
mdl-acp-used = 채팅이 이제 %a을(를) 사용합니다.

mdl-acp-scope = 채팅에서 사용 중이며, 이 컴퓨터의 격리된 공간에서 실행됩니다.
mdl-acp-retry = 다시 시도
mdl-acp-store-fail = 이 브라우저에서는 페이지가 채팅 엔진 선택을 저장할 수 없습니다.
mdl-local-failed = 로컬 모델 %m을(를) 시작하지 못했습니다. %e
mdl-fail-too-old = 추론 엔진이 이 모델보다 오래되었습니다. On-device AI 페이지에서 로컬 엔진을 업데이트한 뒤 다시 시도하세요.
mdl-fail-memory = 이 모델에 사용할 여유 메모리가 부족합니다. On-device AI 페이지에서 더 작은 모델을 선택하세요.
mdl-fail-integrity = 설치 후 엔진 파일이 변경되었습니다. On-device AI 페이지에서 로컬 엔진을 다시 설치하세요.
mdl-fail-generic = 모델을 시작할 수 없습니다.
mdl-local-retry = 로컬 다시 시도
mdl-local-retrying = 로컬 모델을 다시 시작하는 중…
mdl-local-retry-ok = 로컬 모델이 다시 실행 중입니다.
mdl-local-use-free = 무료 모델 사용
# Settings → Model: sampling, response cache and the engine values (#3236)
mdl-cache-title = 응답 캐시
mdl-cache-subtitle = 같은 질문에 대한 응답을 다시 지불하지 않고 재사용합니다.
mdl-cache-enabled = 응답 캐시 사용
mdl-cache-semantic = 동일한 텍스트뿐 아니라 비슷한 질문도 일치로 처리
mdl-cache-semantic-note = 이 컴퓨터에 임베딩 엔진이 설치되어 있어야 합니다.
mdl-cache-threshold = 유사도 임계값
mdl-cache-threshold-hint = 저장된 질문과 이만큼 비슷하면 그 응답을 재사용합니다. 기본값: %v.
mdl-cache-ttl = 응답 보관 시간(초)
mdl-cache-save = 캐시 저장
mdl-cache-saved = 캐시를 저장했습니다. 다음 메시지부터 적용됩니다.
mdl-cache-invalid-threshold = 임계값은 0보다 크고 1 이하여야 합니다.
mdl-cache-invalid-ttl = 보관 시간은 %min초에서 %max초 사이여야 합니다.
mdl-temp-title = 생성
mdl-temp-label = 온도
mdl-temp-hint = 0은 출처에 가까운 응답, 2는 더 다양한 응답을 만듭니다(기본값 %v). 파이프라인이 이 값을 읽기 전까지 채팅 요청은 공급자 기본값을 보냅니다.
mdl-temp-invalid = 온도는 0에서 2 사이여야 합니다.
mdl-temp-save = 생성 저장
mdl-temp-saved = 생성을 저장했습니다.
mdl-derived-title = 고급: 엔진이 정하는 값
mdl-derived-subtitle = 설정이 아니라 설치된 엔진과 이 컴퓨터에서 결정됩니다. 로컬 모델 진단용이며 여기서는 편집할 수 없습니다.
mdl-derived-source-engine = 설치된 엔진
mdl-derived-source-host = 이 컴퓨터
mdl-derived-source-model = 모델 파일
mdl-derived-source-limits = 실행 한도
mdl-derived-source-stack = 설치 구성
mdl-tuning-loading = 불러오는 중…
mdl-tuning-unavailable = 이 서버는 모델 설정 API를 제공하지 않습니다.
# Settings → Model — provider picker and per-key models (#2568)
mdl-prov-intro = 공급자를 선택하세요. 주소는 자동으로 채워지며 모델을 고르고 키를 붙여넣기만 하면 됩니다.
mdl-prov-search = 공급자 검색
mdl-prov-connect = 연결
mdl-prov-none = 해당 이름의 공급자가 없습니다.
mdl-prov-org-title = 조직 서버
mdl-prov-org-desc = OpenAI API와 호환되는 모든 서버(vLLM, Ollama, LM Studio, Azure…)
mdl-prov-add = 추가
mdl-prov-back = 모든 공급자
mdl-prov-address = 주소
mdl-prov-auto = 자동
mdl-prov-url-ph = https://server.example/v1/chat/completions
mdl-prov-model-list = 모델 목록
mdl-prov-other = 다른 모델…
mdl-prov-other-ph = 정확한 모델 이름
mdl-prov-get-key = 키 받는 곳
mdl-prov-key-ph = 여기에 키 붙여넣기
mdl-prov-key-opt = 서버에 키가 필요 없으면 비워 두세요.
mdl-prov-key-again = 저장된 키가 있습니다. 저장하려면 키를 다시 붙여넣으세요.
mdl-prov-sent = 작성하고 첨부한 내용은 이 컴퓨터 밖의 %h로 전송됩니다.
mdl-prov-said = 공급자 응답:
mdl-prov-test = 연결 테스트
mdl-prov-use = 이 공급자 사용
mdl-prov-url-needed = 서버 주소를 입력하세요.
mdl-prov-model-needed = 모델을 선택하세요.
mdl-prov-key-needed = API 키를 붙여넣으세요.
mdl-err-key-refused = 키가 거부되었습니다
mdl-err-provider-refused = 공급자가 요청을 거부했습니다: 키와 모델을 확인하세요
mdl-err-not-found = 모델 또는 주소를 찾을 수 없습니다
mdl-err-limit = 사용 한도에 도달했습니다
mdl-err-no-answer = 서버가 응답하지 않았습니다
mdl-err-timeout = 서버 응답 시간이 초과되었습니다
mdl-prov-desc-openai = GPT 모델
mdl-prov-desc-xai = Grok 모델
mdl-prov-desc-kimi = Kimi 모델
mdl-prov-desc-zhipu = GLM 모델
mdl-prov-desc-hunyuan = Hunyuan 모델
mdl-prov-desc-minimax = MiniMax 모델
mdl-prov-desc-anthropic = Claude Opus, Sonnet 및 Haiku
mdl-prov-desc-gemini = Google AI Studio를 통한 Gemini
mdl-prov-desc-meta = Meta API를 통한 Llama
mdl-prov-desc-mistral = Mistral Large 및 Small(유럽)
mdl-prov-desc-deepseek = DeepSeek Chat 및 Reasoner
mdl-prov-desc-qwen = Model Studio를 통한 Qwen
mdl-prov-desc-openrouter = 하나의 키로 수백 개의 모델
mdl-prov-desc-groq = 매우 빠른 응답의 오픈 모델
mdl-km-title = 이 키의 모델
mdl-km-fetch = 모델 가져오기
mdl-km-hint = 이 키로 사용할 수 있는 모델을 가져와 채팅 메뉴에 표시할 모델을 켜세요.
mdl-km-unavailable = 이 서버에서는 모델 검색을 사용할 수 없습니다.
mdl-km-no-match = 해당 이름의 모델이 없습니다.
mdl-km-filter = 모델 필터
mdl-km-count = %t개 중 %n개 켜짐
mdl-km-save = 모델 저장
mdl-km-fetch-fail = 모델을 가져오지 못했습니다(%e).
mdl-km-empty = 공급자가 모델을 반환하지 않았습니다.
mdl-km-fetching = 모델을 가져오는 중…
mdl-km-saving = 저장 중…
mdl-km-saved = 모델을 저장했습니다. 켜진 모델은 채팅 메뉴에 표시됩니다.
mdl-km-save-fail = 저장하지 못했습니다(%e).
mdl-km-stored = 키 입력란이 비어 있으면 검색에 저장된 키를 사용합니다.

# Settings → Instructions, Shortcuts, Text size (#2568)
instr-title = 사용자 지정 지침
instr-subtitle = 어시스턴트에게 자신과 응답 방식을 알려주세요.
instr-enabled = 사용자 지정 지침 활성화
instr-enabled-desc = 끄면 어시스턴트가 이 지침 없이 응답합니다.
instr-about = 어시스턴트가 알아야 할 내용
instr-about-placeholder = 역할, 언어, 상황, 선호도…
instr-response = 어시스턴트의 응답 방식
instr-response-placeholder = 어조, 상세 수준, 형식…
instr-save = 저장
instr-saving = 저장 중…
instr-saved = 저장되었습니다.
instr-save-failed = 저장하지 못했습니다: %e
instr-loading = 불러오는 중…
instr-load-failed = 불러오지 못했습니다: %e
instr-unavailable = 이 서버는 사용자 지정 지침을 제공하지 않습니다.

# Settings → Persona identity + memory master switch (#3261)
# Same payload as the assistant shell: name, icon, photo, about, response, enabled.
persona-title = 어시스턴트 아이덴티티
persona-subtitle = 새 대화마다 어시스턴트가 대화 헤더에 표시하는 이름과 얼굴입니다.
persona-name = 어시스턴트 이름
persona-name-placeholder = 예: 부서 어시스턴트
persona-icon-label = 아이콘 또는 사진
persona-icon-robot = 로봇
persona-icon-spark = 반짝임
persona-icon-building = 공공 건물
persona-icon-book = 책
persona-icon-shield = 방패
persona-icon-feather = 깃털
persona-icon-leaf = 나뭇잎
persona-icon-compass = 나침반
persona-photo-hint = PNG, JPEG 또는 WebP 이미지, 최대 10MB. 사진은 정사각형으로 잘려 프로필에 저장됩니다.
persona-photo-upload = 사진 업로드
persona-photo-change = 사진 변경
persona-photo-invalid = 최대 10MB의 PNG, JPEG 또는 WebP 이미지를 선택하세요.
persona-styles = 스타일로 시작하기
persona-style-professional = 전문적
persona-style-friendly = 친근함
persona-style-direct = 간결함
persona-style-teaching = 설명형
persona-style-technical = 기술적
persona-style-professional-text = 격식 있고 객관적인 한국어로 답하고, 도움이 될 때는 글머리 기호를 사용하세요. 문서를 사용하면 출처를 밝히세요.
persona-style-friendly-text = 대화하듯 긍정적인 어조로 친근하게 답하되 유용함을 잃지 마세요.
persona-style-direct-text = 핵심만 답하세요. 짧게, 군더더기 없이, 질문을 반복하지 마세요.
persona-style-teaching-text = 주제를 배우는 사람에게 설명하듯 간단한 예와 함께 단계적으로 설명하세요.
persona-style-technical-text = 기술 용어를 정확히 사용하고, 계산이나 규정에 근거한 답변에서는 근거를 보여 주세요.
memory-master-title = 메모리 사용
memory-master-desc = 끄면 어시스턴트가 메모리를 읽지도 저장하지도 않습니다.
memory-master-off-note = 메모리가 꺼져 있습니다. 새 대화는 기억된 사실 없이 시작되고 새로운 내용은 저장되지 않습니다. 아무것도 삭제되지 않았습니다. 아래 사실은 그대로 저장되어 있으며 메모리를 다시 켜면 돌아옵니다.
memory-master-saving = 저장 중…
memory-master-saved-on = 메모리가 켜졌습니다. 어시스턴트가 다시 메모리를 읽고 저장합니다.
memory-master-saved-off = 메모리가 꺼졌습니다. 아무것도 읽거나 저장하지 않으며 저장된 사실은 유지됩니다.
memory-master-failed = 메모리 설정을 변경하지 못했습니다. 다시 시도하세요.
memory-syncing = 동기화 중…
memory-synced = 동기화됨
memory-sync-signed-out = 로그인하지 않음
memory-empty = 아직 기억된 내용이 없습니다. 대화하면서 어시스턴트가 사실을 추가합니다. 위에서 검색하거나 필터링하세요.
memory-edit = 편집
memory-forget = 잊기
memory-edit-value-aria = 메모리 값 편집
memory-scope-aria = 메모리 범위
memory-clear-confirm = 기억된 모든 사실을 서버와 이 브라우저에서 잊을까요?
sc-subtitle = 스위트 어디서나 Shift + ? 를 눌러 이 목록을 여세요.
sc-group-general = 일반
sc-group-drive = 드라이브
sc-note = 필드에 입력하는 동안에는 단축키가 무시되어 메시지나 양식을 방해하지 않습니다.
ts-title = 글자 크기
ts-desc = 스위트 전체의 글자 크기를 선택하세요
ts-small = 작게
ts-default = 기본
ts-large = 크게
ts-xlarge = 아주 크게
# Settings → Appearance: chat background pattern
chatbg-title = 채팅 배경
chatbg-desc = 대화 뒤의 패턴을 선택하세요
chatbg-none = 없음
chatbg-image = 종이
chatbg-dots = 점
chatbg-microdots = 마이크로 점
chatbg-grid = 격자
chatbg-blueprint = 청사진
chatbg-weave = 직조
chatbg-mosaic = 모자이크

# semantic i18n key (#2542)
settings-network-participation-desc = 이 설치가 피어 네트워크에 참여할지 제어합니다

# semantic i18n key (#2542)
settings-p2p-network = P2P 네트워크

# semantic i18n key (#2542)
settings-network-mode-label = 네트워크 모드

# semantic i18n key (#2542)
settings-network-mode-p2p = P2P(권장)
settings-network-p2p-description = 오프라인 모드는 모든 연결을 <code>127.0.0.1</code>로 유지하며 공유 링크는 로컬 네트워크에서만 작동합니다.<br />P2P는 공유 링크 무료 릴레이 및 피어 검색과 같은 향후 기능을 활성화합니다. 명시적으로 공유하기 전까지 이 기기에서 데이터가 외부로 전송되지 않습니다.
settings-network-p2p-restart-hint = 이 설정은 로컬에 저장되며 앱을 다시 시작한 후 적용됩니다. 릴레이 엔드포인트는 고정되어 있습니다(<code id="network-relay-host">peer.generalbots.org</code>). 피어 및 홈 사이트 확인에는 항상 이 엔드포인트가 사용되므로 수동 구성이 필요하지 않습니다.

# semantic i18n key (#2542)
settings-role-viewer = 뷰어

# semantic i18n key (#2542)
settings-register-dns-hostname = DNS 호스트 이름 등록

# semantic i18n key (#2542)
settings-dns-aaaa-ipv6 = AAAA (IPv6)

# semantic i18n key (#2542)
settings-dns-cname = CNAME

# semantic i18n key (#2542)
settings-create-token = 토큰 만들기

# semantic i18n key (#2542)
settings-system-preview-desc = 이 배포의 미리보기 모드 및 버전 정보

# semantic i18n key (#2542)
settings-system-preview-surface-desc = 설치된 항목이 아니라 표시되는 범위를 제어합니다.

# semantic i18n key (#2542)
settings-system-preview-toggle-desc = 미리보기 앱과 전체 설정 트리를 표시합니다. 끄면 이 에디션의 필수 설정만 유지됩니다.

# semantic i18n key (#2542)
settings-component-versions = 구성 요소 버전

# semantic i18n key (#2542)
settings-component-versions-desc = 이 설치의 BotServer, BotUI 및 서비스 버전

# semantic i18n key (#2542)
settings-open-versions = 버전 열기

# semantic i18n key (#2542)
settings-on-device-ai = 온디바이스 AI

# semantic i18n key (#2542)
settings-operating-system = 운영 체제

# semantic i18n key (#2542)
settings-ledger = 원장

# semantic i18n key (#2542)
settings-updates = 업데이트

# semantic i18n key (#2542)
settings-this-workspace = 이 작업 공간

# semantic i18n key (#2542)
settings-loading-identity = ID 불러오는 중…

# semantic i18n key (#2542)
settings-plan-placeholder = 플랜: —

# semantic i18n key (#2542)
settings-preview-placeholder = 미리보기: —

# semantic i18n key (#2542)
settings-oda-subtitle = 이 컴퓨터에서 실행되는 모델입니다. 하드웨어에 맞는 모델을 다운로드해 활성화하면 로컬 엔진이 즉시 불러옵니다. API 키는 사용하지 않습니다.

# semantic i18n key (#2542)
settings-oda-detecting-hardware = 하드웨어 감지 중…

# semantic i18n key (#2542)
settings-oda-recommended-for-machine = 이 기기에 권장

# semantic i18n key (#2542)
settings-oda-activate = 활성화

# semantic i18n key (#2542)
settings-oda-models = 모델

# semantic i18n key (#2542)
settings-oda-model = 모델

# semantic i18n key (#2542)
settings-oda-params = 파라미터

# semantic i18n key (#2542)
settings-oda-quant = 양자화

# semantic i18n key (#2542)
settings-oda-min-vram = 최소 VRAM

# semantic i18n key (#2542)
settings-oda-loading-models = 모델 불러오는 중…

# semantic i18n key (#2542)
settings-date-format-mm-dd-yyyy-us = MM/DD/YYYY(미국)

# semantic i18n key (#2542)
settings-date-format-dd-mm-yyyy-eu-br = DD/MM/YYYY(EU/브라질)

# semantic i18n key (#2542)
settings-date-format-yyyy-mm-dd-iso = YYYY-MM-DD(ISO)

# semantic i18n key (#2542)
settings-timezone-america-new-york = 뉴욕(GMT-5)

# semantic i18n key (#2542)
settings-timezone-america-los-angeles = 로스앤젤레스(GMT-8)

# semantic i18n key (#2542)
settings-timezone-europe-london = 런던(GMT+0)

# semantic i18n key (#2542)
settings-timezone-europe-paris = 파리(GMT+1)

# semantic i18n key (#2542)
settings-timezone-asia-tokyo = 도쿄(GMT+9)

# semantic i18n key (#2542)
settings-desktop-wallpaper = 바탕 화면 배경

# semantic i18n key (#2542)
settings-desktop-wallpaper-desc = 바탕 화면에 표시할 배경을 선택하세요

# semantic i18n key (#2542)
settings-organizations-bots = 조직 및 봇

# semantic i18n key (#2542)
settings-organizations-bots-desc = 조직 및 봇 계층 구조를 관리하세요

# semantic i18n key (#2542)
settings-current-organization = 현재 조직

# semantic i18n key (#2542)
settings-current-organization-desc = 관리할 조직을 선택하세요

# semantic i18n key (#2542)
settings-loading-organizations = 조직 불러오는 중...

# semantic i18n key (#2542)
settings-bot-tree = 봇 트리

# semantic i18n key (#2542)
settings-bot-tree-desc = 선택한 조직에 속한 봇

# semantic i18n key (#2542)
settings-loading-bots = 봇 불러오는 중...

# semantic i18n key (#2542)
settings-storage-sync-desc = 저장 공간 및 동기화 설정을 관리하세요

# semantic i18n key (#2542)
settings-knowledge = 지식

# semantic i18n key (#2542)
settings-drive-files-as-context = 모든 드라이브 파일을 지식 컨텍스트로 사용

# semantic i18n key (#2542)
settings-drive-files-as-context-desc = 활성화(기본값)하면 최근 드라이브 파일 이름이 각 채팅 턴에 포함되어 어시스턴트가 컨텍스트로 사용할 수 있습니다. 프롬프트에서 드라이브를 제외하려면 끄세요.

# semantic i18n key (#2542)
settings-loading-storage-information = 저장 공간 정보 불러오는 중...

# semantic i18n key (#2542)
settings-connected-cloud-storage = 연결된 클라우드 저장소

# semantic i18n key (#2542)
settings-loading-storage-connections = 저장소 연결 불러오는 중...

# semantic i18n key (#2542)
settings-os-subtitle = 이 셸 설치를 위한 저수준 호스트 설정 및 도구

# semantic i18n key (#2542)
settings-os-host-identity-desc = 호스트 ID, 커널 및 시간대

# semantic i18n key (#2542)
settings-os-kernel = 커널

# semantic i18n key (#2542)
settings-os-architecture = 아키텍처

# semantic i18n key (#2542)
settings-os-host-readonly-hint = 이 단계에서는 호스트 이름과 시간대가 읽기 전용입니다. 변경하려면 터미널 앱 또는 키오스크 이미지의 호스트 도구를 사용하세요.

# semantic i18n key (#2542)
settings-os-services-desc = 호스트 서비스 시작, 중지 및 다시 시작

# semantic i18n key (#2542)
settings-os-load-services-hint = 패널을 열어 서비스를 불러오세요.

# semantic i18n key (#2542)
settings-os-disk-usage-desc = 마운트된 파일 시스템의 디스크 사용량

# semantic i18n key (#2542)
settings-os-load-storage-hint = 패널을 열어 저장소를 불러오세요.

# semantic i18n key (#2542)
settings-os-log-files = 로그 파일

# semantic i18n key (#2542)
settings-os-log-files-desc = 이 설치에서 기록하는 파일(위치 및 크기 포함)

# semantic i18n key (#2542)
settings-os-load-log-files-hint = 패널을 열어 로그 파일을 불러오세요.

# semantic i18n key (#2542)
settings-os-tail-log-desc = 서비스 로그의 마지막 200줄 표시

# semantic i18n key (#2542)
settings-os-reload = 다시 불러오기

# semantic i18n key (#2542)
settings-os-restart-service-title = 서비스 다시 시작

# semantic i18n key (#2542)
settings-os-the-service = 서비스

# semantic i18n key (#2542)
settings-os-service-name = 서비스 이름

# semantic i18n key (#2542)
settings-os-restart-action = 다시 시작

# semantic i18n key (#2542)
settings-os-restart-confirm-message = <strong id="os-restart-service-name" data-i18n="settings-os-the-service">서비스</strong>를 다시 시작하시겠습니까? 확인을 위해 서비스 이름을 입력하세요. 다시 시작은 감사 로그에 기록됩니다.

# semantic i18n key (#2542)
settings-profile-directory-managed = Zitadel 디렉터리에서 관리됨

# semantic i18n key (#2542)
settings-profile-open-directory-profile = 디렉터리 프로필 열기

# semantic i18n key (#2542)
settings-profile-public-title = 공개 프로필

# semantic i18n key (#2542)
settings-profile-public-desc = General Bots 홈 페이지에 표시되는 방식

# semantic i18n key (#2542)
settings-profile-public-display-name = 공개 표시 이름

# semantic i18n key (#2542)
settings-profile-public-url-label = 프로필 URL은 다음과 같습니다

# semantic i18n key (#2542)
settings-profile-coming-soon = 곧 제공 예정

# semantic i18n key (#2542)
settings-profile-public-bio = 공개 소개

# semantic i18n key (#2542)
settings-profile-public-url-placeholder = your-name.generalbots.org

# semantic i18n key (#2542)
settings-profile-language-region = 언어 및 지역

# semantic i18n key (#2542)
settings-profile-public-url-hint-html = General Bots 홈 사이트 릴레이가 배포되면(#1867) 페이지가 <strong><span id="public-profile-url-hint" data-i18n="settings-profile-public-url-placeholder">your-name.generalbots.org</span></strong>에서 제공됩니다.

# semantic i18n key (#2542)
settings-security-directory-note = ID, 세션 및 2FA는 Zitadel 디렉터리에 있습니다

# semantic i18n key (#2542)
settings-security-open-directory-security = 디렉터리 보안 열기

# semantic i18n key (#2542)
settings-security-connected-devices = 연결된 기기

# semantic i18n key (#2542)
settings-security-connected-devices-desc = 계정에 액세스한 기기

# semantic i18n key (#2542)
settings-security-local-data = 로컬 데이터

# semantic i18n key (#2542)
settings-security-local-data-desc = 이 설치는 모든 데이터를 이 기기에 보관합니다.

# semantic i18n key (#2542)
settings-security-export-local-data = 로컬 데이터 내보내기

# semantic i18n key (#2542)
settings-security-export-local-data-desc = 이 기기에 저장된 데이터 다운로드

# semantic i18n key (#2542)
settings-security-clear-local-cache = 로컬 캐시 지우기

# semantic i18n key (#2542)
settings-security-clear-local-cache-desc = 이 브라우저 프로필에 저장된 캐시된 설정 및 임시 보관함을 제거합니다

# semantic i18n key (#2542)
settings-security-clear-cache-action = 캐시 지우기

# semantic i18n key (#2542)
settings-shared-links-subtitle = 공개 파일 링크가 수신자에게 전달되는 방식을 선택하세요

# semantic i18n key (#2542)
settings-shared-links-loopback-warning-title = 현재 이 기기에서만 접근할 수 있습니다.

# semantic i18n key (#2542)
settings-shared-links-loopback-warning-body-html = 복사한 루프백 링크(<code>127.0.0.1</code>)는 내 컴퓨터가 아니라 받는 사람의 컴퓨터에서 열립니다. 이 기기 외부에서 링크를 공유하기 전에 LAN 주소를 사용하거나, 도메인을 설정하거나, 무료 General Bots 주소를 기다리세요.

# semantic i18n key (#2542)
settings-shared-links-lan-title = 이 네트워크

# semantic i18n key (#2542)
settings-shared-links-lan-desc = Wi-Fi 또는 유선 네트워크의 모든 사용자

# semantic i18n key (#2542)
settings-shared-links-on-this-computer = 이 컴퓨터에서

# semantic i18n key (#2542)
settings-shared-links-on-this-network = 이 네트워크에서

# semantic i18n key (#2542)
settings-shared-links-lan-detail = 같은 네트워크의 모든 사용자가 이용할 수 있습니다. 이 기기에서 데이터가 외부로 나가지 않습니다.

# semantic i18n key (#2542)
settings-shared-links-lan-config-title = 구성

# semantic i18n key (#2542)
settings-shared-links-lan-config-body-html = 이 계층은 기본적으로 켜져 있습니다. 로컬 서버가 모든 인터페이스에서 수신 대기합니다. 같은 네트워크의 다른 기기에서 네트워크 주소를 여세요. 기기 간 트래픽이 차단된 경우 이 컴퓨터에서 인바운드 TCP 포트 <code id="shared-links-port">8080</code>을 허용하세요.

# semantic i18n key (#2542)
settings-shared-links-lan-config-local-html = <code>.local</code> 이름이 확인되지 않으면 이 컴퓨터의 IPv4 주소를 대신 사용하세요(예: <code>http://192.168.1.20:8080</code>).

# semantic i18n key (#2542)
settings-shared-links-domain-title = 내 도메인

# semantic i18n key (#2542)
settings-shared-links-domain-desc = 직접 관리하며 인터넷에서 접근할 수 있는 이름

# semantic i18n key (#2542)
settings-shared-links-public-link = 공개 링크

# semantic i18n key (#2542)
settings-shared-links-domain-not-configured = 구성되지 않음 — 새 링크는 위의 로컬 주소로 대체됩니다.

# semantic i18n key (#2542)
settings-shared-links-domain-config-title = 구성 방법

# semantic i18n key (#2542)
settings-shared-links-domain-config-dns-html = DNS 레코드(예: <code>files.example.com</code>)를 이 컴퓨터의 공용 주소로 지정하세요.

# semantic i18n key (#2542)
settings-shared-links-domain-config-url-html = 이 설치의 공개 기본 URL을 설정하세요: <pre><code>PUBLIC_BASE_URL=https://files.example.com</code></pre> 또는 제품 파일에서: <pre><code>public_base_url=https://files.example.com</code></pre>

# semantic i18n key (#2542)
settings-shared-links-domain-config-restart = 새 공유 링크가 도메인으로 생성되도록 데스크톱 앱을 다시 시작하세요. 기존 링크는 토큰을 유지합니다.

# semantic i18n key (#2542)
settings-shared-links-domain-config-hint = 등록기관 토큰은 로컬 보관소에 보관되며 로그에 기록되지 않습니다. 자동 DNS 갱신 및 TLS 인증서는 이 이슈에서 추적 중인 도메인 공급자 작업의 일부입니다. 해당 기능이 제공될 때까지는 등록기관에서 레코드를 최신 상태로 유지하세요.

# semantic i18n key (#2542)
settings-shared-links-free-title = 무료 General Bots 주소

# semantic i18n key (#2542)
settings-shared-links-free-desc = General Bots에서 제공하는 이름, 도메인 필요 없음

# semantic i18n key (#2542)
settings-shared-links-free-unavailable-html = 아직 사용할 수 없습니다. 데스크톱은 오프라인으로 작동하므로 이 계층에는 무료 DNS 영역과 직접 연결할 수 없는 기기를 위한 릴레이가 필요합니다. #1864에서 추적 중인 <code>botpublic</code> 작업과 함께 비활성화된 상태로 제공됩니다.

# semantic i18n key (#2542)
settings-shared-links-free-what-title = 수행할 작업

# semantic i18n key (#2542)
settings-shared-links-free-what-body-html = 무료 계정은 파일이 아닌 이름만 보유합니다. 기기에 직접 연결할 수 없는 경우 관리형 릴레이(<code id="shared-links-relay-host">peer.generalbots.org</code>)는 공유 파일의 암호화된 복사본만 보관하며 해당 복사본은 만료됩니다. 수동 릴레이 구성은 필요하지 않습니다.

# semantic i18n key (#2542)
settings-shared-links-peer-title = 마스터 피어 스위치

# semantic i18n key (#2542)
settings-shared-links-peer-desc-html = 이 설치의 모든 P2P 트래픽을 중지합니다. 오프라인 모드는 모든 연결을 <code>127.0.0.1</code>에 유지합니다.

# semantic i18n key (#2542)
settings-shared-links-offline-default = 오프라인(기본값)

# semantic i18n key (#2542)
settings-shared-links-p2p-opt-in = P2P(선택)

# semantic i18n key (#2542)
settings-shared-links-relay-hint-html = 릴레이 엔드포인트는 고정되어 있습니다(<code>peer.generalbots.org</code>). 이 설정을 변경하면 완전히 적용하려면 앱을 다시 시작해야 할 수 있습니다.

# semantic i18n key (#2542)
settings-shared-links-check-again = 다시 확인

# semantic i18n key (#2542)
settings-admin-bots-loading = 봇 로드 중...

# semantic i18n key (#2542)
settings-admin-domain-configuration = 도메인 구성

# semantic i18n key (#2542)
settings-admin-audit-loading = 감사 로그 로드 중...

# semantic i18n key (#2542)
settings-updates-subtitle = 최신 GitHub 릴리스를 확인하고 공식 다운로드로 이동하세요

# semantic i18n key (#2542)
settings-updates-desktop-title = 데스크톱 업데이트

# semantic i18n key (#2542)
settings-updates-desktop-checks-html = 앱은 <code>github.com/generalbots/generalbots/releases/latest</code>를 확인합니다. 설치는 항상 선택 사항입니다.

# semantic i18n key (#2542)
settings-updates-check-startup = 시작 시 업데이트 확인

# semantic i18n key (#2542)
settings-updates-check-startup-desc = 하루에 최대 한 번 실행되며 알림만 표시합니다. 이 기능이 꺼져 있어도 “지금 확인”을 사용할 수 있습니다.

# semantic i18n key (#2542)
settings-updates-current-version = 현재 버전

# semantic i18n key (#2542)
settings-updates-never = 없음

# semantic i18n key (#2542)
settings-updates-check-now = 지금 확인

# semantic i18n key (#2542)
settings-updates-view-release-notes = 릴리스 정보 보기

# semantic i18n key (#2542)
settings-updates-not-checked-yet = 아직 확인하지 않았습니다.

# semantic i18n key (#2542)
settings-versions-subtitle = 구성 요소 버전 및 업데이트 가용성

# semantic i18n key (#2542)
settings-versions-loading = 버전 정보 로드 중...

# semantic i18n key (#2542)
settings-ledger-description = 모든 터미널 및 브라우저 작업과 동의 결정, 결과, 스크린샷 경로.

# semantic i18n key (#2542)
settings-ledger-actions-title = 작업 원장

# semantic i18n key (#2542)
settings-ledger-tab-terminal = 터미널

# semantic i18n key (#2542)
settings-ledger-tab-browser = 브라우저

# semantic i18n key (#2542)
settings-ledger-tab-budgets = 예산

# semantic i18n key (#2542)
settings-ledger-tab-ttft = TTFT

# semantic i18n key (#2542)
settings-integrations-subtitle = 외부 서비스를 연결하고 API 액세스를 관리합니다

# semantic i18n key (#2542)
settings-open-integrations = 통합 열기

# semantic i18n key (#2542)
settings-personal-access-tokens = 개인 액세스 토큰

# semantic i18n key (#2542)
settings-personal-tokens-desc = 본인으로 API를 호출하기 위해 발급하는 토큰(<code>gb_…</code>)입니다. 모델 제공자 키는 통합 앱에 있습니다.

# semantic i18n key (#2542)
settings-no-api-keys = 아직 생성된 API 키가 없습니다

# semantic i18n key (#2542)
settings-webhooks-title = 웹훅

# semantic i18n key (#2542)
settings-no-webhooks = 구성된 웹훅이 없습니다

# semantic i18n key (#2542)
settings-full-catalog = 전체 카탈로그

# semantic i18n key (#2542)
settings-loading-mcp-servers = MCP 서버 로드 중

# semantic i18n key (#2542)
settings-agent-skills = 에이전트 스킬

# semantic i18n key (#2542)
settings-import-skill = 스킬 가져오기

# semantic i18n key (#2542)
settings-loading-skills = 스킬 로드 중

# semantic i18n key (#2542)
settings-ai-accounts-subtitle = Claude Code 및 ChatGPT 요금제 구독은 사용자별입니다. 자격 증명은 에이전트 VM 또는 로컬 볼트에 유지되며, 여기에는 상태 및 표시 메타데이터만 저장됩니다.

# semantic i18n key (#2542)
settings-subscription-accounts = 구독 계정

# semantic i18n key (#2542)
settings-ai-accounts-desc = 계정을 연결한 다음 Vibe 에이전트 유형에 할당하세요

# semantic i18n key (#2542)
settings-loading-ai-accounts = AI 계정 로드 중…

# Per-agent model toggles and "use in chat" (#3260)
settings-ai-accounts-models-hint = 연결된 에이전트는 채팅 메뉴에 표시되는 모델을 나열합니다.
settings-ai-models-title = 채팅 메뉴의 모델
settings-ai-models-tip = 채팅 메뉴에 표시할 이 에이전트의 모델을 켜세요.
settings-ai-models-count = { $total } 중 { $on } 켜짐
settings-ai-models-agent-default = 에이전트 기본값
settings-ai-models-default-chip = 기본값
settings-ai-models-loading = 에이전트의 모델을 읽는 중…
settings-ai-models-empty = 에이전트가 모델을 보고하지 않았습니다.
settings-ai-models-read-failed = 에이전트의 모델을 읽을 수 없습니다:
settings-ai-models-saving = 저장 중…
settings-ai-models-saved = 저장했습니다.
settings-ai-models-save-failed = 저장할 수 없습니다:
settings-ai-models-not-linked = 이 에이전트에 아직 연결된 계정이 없습니다. 위에서 연결하면 해당 모델이 여기에 표시됩니다.
settings-ai-models-off-hint = 꺼진 모델은 채팅 메뉴에서 사라집니다. 아직 그 모델을 선택한 대화는 꺼짐으로 거부되며 이 패널을 안내합니다.
settings-ai-models-preview-title = 이 에이전트가 제공하는 모델
settings-ai-models-preview-tip = 위에서 계정을 연결하면 이 모델 중 어떤 것을 채팅 메뉴에 표시할지 선택할 수 있습니다.
settings-ai-models-preview-hint = 지금은 읽기 전용입니다. 채팅 메뉴에는 연결된 에이전트의 모델만 표시됩니다. 위에서 연결하면 여기 있는 모델을 선택할 수 있습니다.
settings-ai-use-chat = 채팅에서 사용
settings-ai-use-chat-done = 채팅에서 사용 중: 새 대화가 이 에이전트로 시작되며 에이전트 스위치가 켜집니다.
settings-ai-use-chat-failed = 채팅 모델을 설정할 수 없습니다:
settings-ai-use-for-vibe = Vibe에 사용
settings-ai-status-linked = 연결됨
settings-ai-status-connecting = 연결 중…
settings-ai-status-expired = 만료됨
settings-ai-status-error = 연결 실패
settings-ai-status-off = 연결 안 됨
settings-ai-no-providers = 이 빌드에는 사용 가능한 AI 계정 공급자가 없습니다.
settings-ai-unavailable = AI 계정을 사용할 수 없습니다:
settings-ai-none-connected = 아직 연결된 구독 계정이 없습니다.
settings-ai-connect-starting = 로그인을 시작하는 중…
settings-ai-code-message = 코드: { $code } — URL을 열고 브라우저에 이 코드를 입력하세요.
settings-ai-pair-code = 페어링 코드: { $code } — General Bots 브라우저 확장 → Free AI Router를 열고 입력하세요.
settings-ai-code-placeholder = 인증 코드 붙여넣기
settings-ai-submit-code = 코드 보내기
settings-ai-no-active-bot = 활성 봇이 없습니다. 먼저 봇을 여세요.
settings-ai-vibe-assigned = { $provider }이(가) Vibe 슬롯 { $agent }에 할당되었습니다 ({ $model }).
settings-ai-desc-claude = 에이전트 VM 내에서 Claude Code CLI를 실행합니다. 자격 증명은 외부로 나가지 않습니다.
settings-ai-desc-chatgpt = 로컬 OAuth 루프백을 통해 ChatGPT 플랜을 사용합니다. 토큰은 Vault에 있습니다.
settings-ai-desc-codex = Codex CLI 구독 흐름(설정 진행 중).
settings-ai-desc-antigravity = Antigravity 계정 흐름(설정 진행 중).
settings-ai-desc-free = General Bots 브라우저 확장을 통해 무료 AI 제공자를 사용합니다. 자격 증명은 브라우저에 남습니다.
settings-ai-desc-generic = AI 계정 구독.
settings-ai-vibe-reasoning = 추론
settings-ai-vibe-agentic = 에이전트
settings-ai-vibe-fast = 빠름

# semantic i18n key (#2542)
settings-vibe-subtitle = 각 Vibe 에이전트 유형에 LLM 공급자를 할당합니다. 공급자는 통합 → 모델 공급자(BYOK) 또는 클라우드 스토어에서 정의됩니다.

# semantic i18n key (#2542)
settings-agent-llm-providers = 에이전트 LLM 공급자

# semantic i18n key (#2542)
settings-agent-llm-providers-desc = 각 에이전트 유형은 이 브랜치에 대해 여기에서 선택한 공급자로 실행을 라우팅합니다

# semantic i18n key (#2542)
settings-loading-agent-providers = 에이전트 공급자 로드 중…

# semantic i18n key (#2542)
settings-privacy-subtitle = 데이터 및 개인정보 설정을 관리합니다

# semantic i18n key (#2542)
settings-privacy-preferences = 개인정보 기본 설정

# semantic i18n key (#2542)
settings-profile-visibility = 프로필 공개 범위

# semantic i18n key (#2542)
settings-profile-visibility-desc = 프로필을 볼 수 있는 사람

# semantic i18n key (#2542)
settings-contacts-only = 연락처만

# semantic i18n key (#2542)
settings-online-status = 온라인 상태

# semantic i18n key (#2542)
settings-online-status-desc = 온라인일 때 표시

# semantic i18n key (#2542)
settings-read-receipts = 읽음 확인

# semantic i18n key (#2542)
settings-read-receipts-desc = 메시지를 읽었을 때 다른 사람에게 알리기

# semantic i18n key (#2542)
settings-your-data = 내 데이터

# semantic i18n key (#2542)
settings-export-data = 데이터 내보내기

# semantic i18n key (#2542)
settings-export-data-desc = 모든 데이터를 이동 가능한 형식으로 다운로드

# semantic i18n key (#2542)
settings-delete-account-title = 계정 및 모든 관련 데이터를 영구적으로 삭제합니다

# semantic i18n key (#2542)
settings-delete-my-account = 내 계정 삭제

# semantic i18n key (#2542)
settings-memory-subtitle = 대화 전반에 걸쳐 어시스턴트가 기억하는 정보

# semantic i18n key (#2542)
settings-remembered-facts = 기억된 사실

# semantic i18n key (#2542)
settings-memory-facts-desc = 이 사실은 모든 메시지와 함께 전송되어 대화 간 답변의 일관성을 유지합니다. 어시스턴트가 더 이상 사용하지 않기를 원하는 항목은 제거하세요.

# semantic i18n key (#2542)
settings-memory-all-scopes = 모든 범위

# semantic i18n key (#2542)
settings-memory-global-all-bots = 전역(모든 봇)

# semantic i18n key (#2542)
settings-memory-bot-specific = 봇별

# semantic i18n key (#2542)
settings-default-scope = 기본값

# semantic i18n key (#2542)
settings-manage-memories = 기억 관리

# semantic i18n key (#2542)
settings-manage-memories-desc = 기억은 어시스턴트가 생성합니다. 여기에서 편집하거나 제거하세요.

# semantic i18n key (#2542)
settings-no-plan-info = 이 배포에서는 요금제 정보를 관리하지 않습니다.

# semantic i18n key (#2542)
settings-manage-plan-on-cloud = 클라우드에서 요금제 관리

# semantic i18n key (#2542)
settings-add-method = 방법 추가

# semantic i18n key (#2542)
settings-no-payment-method = 등록된 결제 수단이 없습니다.

# semantic i18n key (#2542)
settings-add-method-on-cloud = 클라우드에서 방법 추가

# semantic i18n key (#2542)
settings-no-invoices = 이 계정에 대한 청구서가 없습니다.

# semantic i18n key (#2542)
settings-view-invoices-on-cloud = 클라우드에서 청구서 보기

# semantic i18n key (#2542)
settings-skills-placeholder =
    SKILL.md 패키지 붙여넣기:
    ---
    name: deploy-check
    description: 배포를 알리기 전에 확인합니다
    ---
    1. …
settings-memory-search-placeholder = 기억 검색…
settings-notification-recipient-placeholder = you@example.com

# semantic i18n key (#2542)
settings-profile-placeholder-display-name = 홍길동
settings-profile-placeholder-username = hong
settings-profile-placeholder-email = hong@example.com
settings-profile-placeholder-public-display-name = 이름
settings-profile-placeholder-public-bio = 공개 프로필에 표시될 짧은 설명...
settings-profile-placeholder-phone = +82 10-0000-0000
settings-profile-placeholder-location = 도시, 국가
settings-profile-placeholder-website = https://example.com

# semantic i18n key (#2542)
settings-placeholder-dns-hostname = mybot.example.com
settings-placeholder-dns-target = 192.168.1.1 또는 target.domain.com
settings-placeholder-api-key-name = 프로덕션 키
settings-placeholder-api-key-scopes = user, admin
settings-placeholder-api-key-expiry = 90
settings-placeholder-webhook-url = https://example.com/hooks/gb
settings-placeholder-webhook-events = user.created, order.completed
os-update-channel = Channel
os-update-size = Download size
os-update-usb = Install from USB stick
os-update-slot = Active slot: {slot} · channel: {channel} · rollback: {rollback}
weba-title = Site Builder
weba-subtitle = Publish pages with forms to the XRM
weba-site-name = Site name
weba-slug = Slug
weba-create = Create site
weba-refresh = Refresh
weba-domain = Custom domain
weba-domain-save = Set domain
weba-campaign = Campaign link
weba-campaign-save = Create link
weba-publish = Publish
weba-unpublish = Unpublish
weba-preview = Preview
weba-domain-pending = Domain verification pending: 
weba-campaign-created = Campaign link: 
weba-created = Site created: 
weba-published = Site published.
weba-unpublished = Site unpublished.
weba-error = Could not load sites: 
weba-submissions-count = 제출: 
weba-submissions-campaign = 캠페인: 
theme-high-contrast = 고대비
theme-load-failed-title = 테마가 변경되지 않았습니다
theme-load-failed-body = "{ $theme }" 테마를 불러오지 못했습니다. 이전 테마를 유지합니다.
theme-updated = 테마가 업데이트되었습니다

# Shell switching (assistant / windowed suite)
settings-shell-assistant = 어시스턴트 모드
settings-shell-assistant-desc = 채팅 중심 어시스턴트로 돌아갑니다. 대화는 그대로 유지됩니다.
settings-shell-assistant-open = 어시스턴트 열기

# Settings → Usage & limits (.ftl keys added for the Settings port)
eng-short-local = 로컬
eng-short-free = 무료
eng-short-own-key = 자체 키
eng-short-acp = 구독
eng-group-local = 로컬 모델
eng-group-free = 무료 모델
eng-group-own-key = 자체 키
eng-group-acp = 구독
eng-detail-acp = 구독 에이전트
settings-limits = 사용량 및 제한
lim-title = 사용량 및 제한
lim-subtitle = 각 엔진이 사용할 수 있는 양.
lim-intro = 엔진 유형마다 제한이 다릅니다: 구독 할당량, 키 사용량, 무료 서비스 제한 또는 이 컴퓨터의 성능.
lim-engine-types = 엔진 유형
lim-refresh = 새로고침
lim-refresh-tip = 지금 제한 다시 읽기
lim-updated = 업데이트 시각
lim-refreshing = 새로고침 중…
lim-refresh-fail = 지금 새로고침할 수 없습니다.
lim-loading = 제한을 불러오는 중…
lim-unavailable = 이 서버는 사용량 제한을 제공하지 않습니다.
lim-load-fail = 제한을 불러올 수 없습니다: %e
lim-no-data = 이 엔진이 아직 제한을 보고하지 않았습니다.
lim-none-acp = 에이전트가 요금제 할당량을 보고하지 않았습니다. 에이전트 계정을 확인하세요.
lim-none-key = 공급자가 키 사용량을 보고하지 않습니다. 공급자 대시보드를 확인하세요.
lim-none-free = 무료 서비스는 허용량을 정하지만 보고하지 않습니다.
lim-none-local = 로컬 모델에는 사용 할당량이 없습니다. 제한은 이 컴퓨터의 성능입니다.
lim-local-capacity-live = 생성 슬롯: { $slots }; 활성: { $active }; 대기 중: 대화형 { $interactive }개, 백그라운드 { $agent }개; 평균 대기 시간: { $wait }ms.
lim-w-5h = 5시간 창
lim-w-weekly = 주간 제한
lim-w-daily = 일일 제한
lim-w-requests = 요청
lim-w-tokens = 토큰
lim-w-input = 입력 토큰
lim-w-output = 출력 토큰
lim-w-plan = 요금제 할당량
lim-within = 제한 내
lim-close = 제한에 근접
lim-full = 할당량 소진
lim-left = %n / %t 남음
lim-remaining = %n 남음
lim-limit = 제한 %n
lim-renew = 갱신 %s
lim-renews-midnight = 자정에 갱신
lim-renews-today = %s 에 갱신

# #3099 — learned skills (agent-authored badge, review, accept)
settings-skills-unavailable = 스킬을 사용할 수 없습니다
settings-skills-unavailable-hint = 소스 서비스가 응답하지 않았습니다.
settings-skills-load-failed = 스킬을 불러올 수 없습니다: { $error }
settings-skills-empty = 설치된 스킬이 없습니다
settings-skills-empty-hint = 위에 SKILL.md 패키지를 붙여 넣으면 이 봇에 재사용 가능한 절차를 가르칠 수 있습니다.
settings-skills-count = 설치된 스킬 { $installed }개, 실행에서 학습한 스킬 { $learned }개
settings-skills-paste-first = 먼저 SKILL.md 문서를 붙여 넣으세요
settings-skills-importing = 가져오는 중…
settings-skills-imported = { $name }을(를) 가져왔습니다
settings-skills-import-failed = 가져오기 실패: { $error }
settings-skill-agent-authored = 에이전트가 작성
settings-skill-run = 실행 { $run }에서 학습
settings-skill-version = 버전 { $version }
settings-skill-review = 검토
settings-skill-review-title = 학습한 스킬 검토
settings-skill-draft = 학습한 스킬 문서
settings-skill-diff-summary = 추가 { $added }줄, 삭제 { $removed }줄
settings-skill-diff-truncated = … { $count }줄 더
settings-skill-accept = 변경 수락
settings-skill-accepted = { $name }을(를) 버전 { $version }으로 수락했습니다
settings-skill-accept-failed = 검토를 수락할 수 없습니다: { $error }
settings-skill-enabled = 사용
settings-skill-disabled = 사용 안 함
settings-skill-enable = 사용하기
settings-skill-disable = 사용 안 함으로 전환
settings-skill-remove = 제거
settings-skill-delete = 삭제
settings-skill-remove-confirm = 스킬 { $name }을(를) 삭제할까요? 되돌릴 수 없습니다.
settings-skill-confirm-title = 확인
settings-skill-removed = 스킬 { $name }을(를) 제거했습니다
settings-skill-remove-failed = 스킬 제거에 실패했습니다: { $error }
settings-skill-update-failed = 스킬 업데이트에 실패했습니다: { $error }
settings-skill-close = 닫기

# Local inference engine card (#3087) — install, verify and reinstall the
# engine that runs on-device models, ported from the gblite shell.
settings-engine-title = 로컬 엔진
settings-engine-checking = 확인 중…
settings-engine-loading = 로컬 엔진을 확인하는 중…
settings-engine-state-not-installed = 설치되지 않음
settings-engine-state-installing = 설치 중
settings-engine-state-updating = 업데이트 중
settings-engine-state-running = 실행 중
settings-engine-state-stopped = 설치됨, 중지됨
settings-engine-state-damaged = 파일 변경됨
settings-engine-state-update = 업데이트 있음
settings-engine-state-stalled = 진행 멈춤
settings-engine-state-failed = 설치 실패
settings-engine-needed = 이 컴퓨터에서 모델을 실행하는 데 필요합니다. 약 { $size }를 { $host }에서 다운로드합니다.
settings-engine-install = 로컬 엔진 설치
settings-engine-reinstall = 로컬 엔진 다시 설치
settings-engine-update = 로컬 엔진 업데이트
settings-engine-verify = 파일 확인
settings-engine-verifying = 엔진 파일을 확인하는 중…
settings-engine-verified = 엔진 파일이 설치 내용과 일치합니다.
settings-engine-verified-recorded = 엔진 파일을 향후 검증을 위한 기준으로 기록했습니다.
settings-engine-build = 엔진 버전: { $build }
settings-engine-update-hint = 더 새로운 엔진 버전이 있습니다({ $build }). 최신 모델은 이 버전에서만 열립니다. 약 { $size }를 { $host }에서 다운로드합니다.
settings-engine-damaged-hint = 설치 후 엔진 파일이 변경되었습니다. 로컬 모델을 사용하려면 다시 설치하세요.
settings-engine-progress = { $stage } · { $elapsed }
settings-engine-stalled-hint = { $elapsed } 후에도 설치가 끝나지 않았습니다. 백그라운드에서 계속 진행 중일 수 있습니다. 페이지를 새로 고쳐 확인하세요.
settings-engine-started = 설치가 시작되었습니다. 이 페이지를 떠나도 계속됩니다.
settings-engine-blocked-running = 이미 설치가 진행 중입니다. 완료될 때까지 기다리세요.
settings-engine-blocked-disk = 디스크 공간이 부족합니다. 최소 500MB가 필요합니다.
settings-engine-blocked = 설치를 시작할 수 없습니다: { $reason }
settings-engine-start-failed = 설치를 시작할 수 없습니다({ $code }).
settings-engine-confirm = 약 { $size }를 { $host }에서 다운로드하여 로컬 엔진을 설치할까요? 이 컴퓨터의 모델은 엔진 없이는 실행되지 않습니다.
settings-engine-confirm-update = 약 { $size }를 { $host }에서 다운로드하여 로컬 엔진을 교체할까요? 사용 중인 모델은 교체 중에 중지됩니다. 새 엔진이 실패하면 이전 엔진이 복원됩니다.
settings-engine-confirm-title = 로컬 엔진
settings-engine-fail-in-use = 교체를 위해 사용 중인 엔진을 중지할 수 없습니다. 로컬 모델을 사용하는 다른 프로그램을 닫고 다시 시도하세요.
settings-engine-fail-download = 새 엔진 다운로드에 실패했습니다. 이전 엔진은 계속 설치되어 있습니다.
settings-engine-fail-new = 새 엔진이 사용 중인 모델을 시작하지 못했습니다. 이전 엔진이 복원되었습니다.
settings-engine-fail-install = 로컬 엔진을 설치할 수 없습니다. 인터넷 연결을 확인하고 다시 시도하세요.
settings-engine-fail-integrity = 설치 후 엔진 파일이 변경되어 시작하지 않았습니다. 로컬 엔진을 다시 설치하세요.
settings-engine-fail-generic = 엔진 설치에 실패했습니다.
settings-engine-fail-reason = 마지막 시도: { $reason }
settings-engine-fail-not-installed = 로컬 엔진이 아직 설치되지 않았습니다.
settings-engine-fail-already = 로컬 엔진이 이미 설치되어 있습니다.
settings-engine-load-failed = 로컬 엔진 상태를 읽을 수 없습니다: { $error }
settings-engine-stage-stopping = 사용 중인 엔진을 중지하는 중…
settings-engine-stage-downloading = 엔진을 다운로드하고 설치하는 중…
settings-engine-stage-starting = 새 엔진으로 모델을 시작하는 중…
settings-engine-stopped-hint = 설치됨. 이 컴퓨터에서 모델을 선택하면 시작됩니다.
settings-engine-running-hint = 엔진이 실행 중입니다.

# Starting the chosen local model from the engine card (#3087) — the
# failure sentence names the code a refused start answers with.
settings-engine-start = 로컬 모델 시작
settings-engine-start-again = 로컬 모델 다시 시작
settings-engine-starting = 로컬 모델을 시작하는 중…
settings-engine-start-ok = 로컬 모델이 실행 중입니다.
settings-engine-model-failed = 로컬 모델을 시작하지 못했습니다.
settings-engine-start-too-old = 엔진이 이 모델보다 오래되었습니다. 로컬 엔진을 업데이트한 뒤 다시 시작하세요.
settings-engine-start-memory = 이 모델에 필요한 여유 메모리가 부족합니다. 이 페이지에서 더 작은 모델을 선택하세요.
settings-engine-start-missing = 이 컴퓨터에 모델 파일이 없습니다. 다시 다운로드한 뒤 시작하세요.
settings-engine-start-no-model = 먼저 이 컴퓨터의 모델을 선택한 뒤 다시 시작하세요.
settings-engine-loaded = 로드된 모델: { $model }
settings-oda-activated = { $model }이(가) 이 컴퓨터의 모델이며 실행 중입니다.
settings-oda-activated-restart = { $model }이(가) 이 컴퓨터의 모델입니다. 사용하려면 앱을 다시 시작하세요.
settings-oda-activate-failed = 모델을 활성화하지 못했습니다. { $reason }
settings-oda-confirm-switch = 이 컴퓨터의 모델을 바꿀까요? 새 모델로 엔진이 다시 시작됩니다.
settings-sandbox-backends = 사용 가능한 명령 백엔드
settings-sandbox-saving = 세션 백엔드를 저장하는 중…

# #3246 — Vibe limits: the branch policy record (cap / run timeout / price)
# and the per-project run limits the Settings → Vibe panel edits.
settings-vibe-limits-title = Vibe 한도
settings-vibe-limits-desc = 브랜치가 보관하는 프로젝트 수, 한 번의 실행 시간, 가격표에 없는 모델의 가격입니다. 환경 변수가 아니라 브랜치 레코드에 저장됩니다.
settings-vibe-limits-cap = 유형별 프로젝트 수
settings-vibe-limits-cap-desc = 이 브랜치가 같은 유형으로 보관할 수 있는 프로젝트 수.
settings-vibe-limits-timeout = 실행 제한 시간(초)
settings-vibe-limits-timeout-desc = 에이전트 실행 한 번의 엄격한 상한.
settings-vibe-limits-price = 100만 토큰당 가격
settings-vibe-limits-price-desc = 가격표에 없는 모델에 사용됩니다.
settings-vibe-limits-range-cap = 1에서 100 사이
settings-vibe-limits-range-timeout = 30에서 86400초(24시간) 사이
settings-vibe-limits-range-price = 0 이상
settings-vibe-limits-ceiling = 허용 범위: { $range }
settings-vibe-limits-number = { $field }에 숫자를 입력하세요.
settings-vibe-limits-out-of-range = { $field }은(는) { $range }이어야 합니다.
settings-vibe-limits-save = 브랜치 한도 저장
settings-vibe-limits-saving = 저장 중…
settings-vibe-limits-saved = 브랜치 한도를 저장했습니다.
settings-vibe-limits-save-fail = 한도를 저장할 수 없습니다: { $error }
settings-vibe-limits-admin-only = 조직 관리자만 브랜치 한도를 변경할 수 있습니다.
settings-vibe-limits-forbidden = 이 한도를 보거나 변경할 권한이 없습니다.
settings-vibe-limits-loading = Vibe 한도를 불러오는 중…
settings-vibe-limits-load-fail = Vibe 한도를 불러올 수 없습니다: { $error }
settings-vibe-limits-no-branch = 아직 Vibe 프로젝트가 없어 브랜치 한도가 코드 기본값을 보여 줍니다. 프로젝트를 만들어 편집하세요.
settings-vibe-limits-project-title = 프로젝트 한도
settings-vibe-limits-project-desc = 프로젝트별 실행 시간과 가격 재정의. 프로젝트 수 한도는 브랜치에 속합니다.
settings-vibe-limits-project = 프로젝트
settings-vibe-limits-project-none = 아직 프로젝트 없음
settings-vibe-limits-project-save = 프로젝트 한도 저장
settings-vibe-limits-project-saved = 프로젝트 한도를 저장했습니다.

# Assistant › Account and password surface (#3293).
# The assistant settings pages paint Portuguese/English text; the shell maps
# the English value back to one of these keys (A.settingsKeyFor, in
# botui/ui/suite/assistant/modules/01_state.js) so the surface reads in all
# ten locales. Keep the English value identical to the string in
# 09d_settings_profile.js: the index matches by exact text.
settings-account-title = 계정
settings-account-subtitle = 어시스턴트를 사용하는 사람
settings-account-appearance = 채팅에서 표시되는 모습
settings-account-name-placeholder = 어떻게 불러 드릴까요
settings-account-avatar-colour = 아바타 색상
settings-account-preview = 미리보기
settings-account-preview-message = 이 편지를 세 가지 요점으로 요약해 주세요.
settings-account-name = 이름
settings-account-email = 이메일
settings-account-access = 액세스
settings-account-created = 이 컴퓨터의 첫 실행 시 생성됨
settings-account-save-fail = 프로필을 저장하지 못했습니다.
settings-account-role-user = 사용자
settings-account-swatch-graphite = 그라파이트
settings-account-swatch-accent = 강조 색
settings-password-change = 비밀번호 변경
settings-password-current = 현재 비밀번호
settings-password-new = 새 비밀번호
settings-password-confirm = 새 비밀번호 확인
settings-password-hint = 8자 이상, 대문자·소문자·숫자·기호를 포함해야 합니다. 다른 세션은 로그아웃됩니다.
settings-password-show = 비밀번호 표시
settings-password-changed = 비밀번호가 변경되었습니다. 다음 로그인 때 새 비밀번호를 사용하세요.
settings-password-changed-mailboxes = 로그인 및 메일함 { $count }개의 비밀번호를 업데이트했습니다.
settings-password-error-too-short = 새 비밀번호는 8자 이상이어야 합니다.
settings-password-error-too-long = 새 비밀번호는 최대 128자입니다.
settings-password-error-needs-lowercase = 새 비밀번호에는 소문자가 필요합니다.
settings-password-error-needs-uppercase = 새 비밀번호에는 대문자가 필요합니다.
settings-password-error-needs-digit = 새 비밀번호에는 숫자가 필요합니다.
settings-password-error-needs-symbol = 새 비밀번호에는 기호(예: ! 또는 #)가 필요합니다.
settings-password-error-unchanged = 새 비밀번호는 현재 비밀번호와 달라야 합니다.
settings-password-error-current-wrong = 현재 비밀번호가 올바르지 않습니다.
settings-password-error-refused = 디렉터리가 이 비밀번호를 거부했습니다. 다른 비밀번호를 선택하세요.
settings-password-error-directory-unavailable = 비밀번호 서비스를 지금 사용할 수 없습니다. 잠시 후 다시 시도하세요.
settings-password-error-not-saved = 새 비밀번호를 저장하지 못했습니다.
settings-password-error-mismatch = 새 비밀번호와 확인 입력이 일치하지 않습니다.
settings-password-error-generic = 비밀번호를 변경하지 못했습니다. 다시 시도하세요.

# #3363 — suite audit: explicit empty/denied/unavailable states and mobile recovery.
settings-profile-saved = 프로필이 업데이트되었습니다

# Hardcoded UI strings moved to the catalogue (#i18n gate)
settings-theme-default = default
error-save-failed = 변경 사항을 저장하지 못했습니다.
settings-ai-pair-qr-alt = 페어링 QR 코드
settings-ai-pair-open = 페어링 페이지 열기
settings-ai-pair-expires = 코드는 { $minutes }분 후에 만료됩니다.
settings-pair-device-title = 기기 페어링
settings-pair-device-desc = QR 코드 또는 짧은 코드를 생성해 비밀번호 입력 없이 다른 기기에서 로그인하세요.
settings-pair-device-action-title = 다른 기기에서 로그인
settings-pair-device-action-desc = 해당 기기에서 로그인 페이지를 열고 QR 코드를 스캔하거나 아래 코드를 입력하세요.
settings-pair-device-start = 코드 생성
settings-pair-device-regenerate = 새 코드 생성
settings-pair-device-code-label = 페어링 코드
settings-pair-device-open = 페어링 페이지 열기
settings-pair-device-expires = 코드는 { $minutes }분 후에 만료됩니다.
settings-pair-device-expired = 이 코드가 만료되었습니다. 새 코드를 생성하세요.
settings-pair-device-inactive = 이 코드는 더 이상 유효하지 않습니다. 다른 기기를 확인하세요.
settings-pair-device-claimed = 기기가 페어링되었습니다. 다른 기기가 이제 로그인되었습니다.
settings-pair-device-error = 페어링 코드를 생성하지 못했습니다: { $error }
settings-pair-device-unavailable = 지금은 페어링을 사용할 수 없습니다.
settings-pair-device-qr-alt = 기기를 페어링하는 QR 코드
settings-pair-device-cancel = 요청 취소
settings-pair-device-approved = 요청이 승인되었습니다. 다른 기기를 기다리는 중입니다.
settings-pair-device-denied = 페어링 요청이 거부되었습니다.
settings-pair-device-cancelled = 페어링 요청이 취소되었습니다.
settings-pair-device-request-device = 요청 기기: { $device }
settings-pair-device-purpose = 용도: { $purpose }

# Settings MVP: app permissions, directory policy, account preferences (#4773)
settings-app-permissions-title = 앱 권한
settings-app-permissions-subtitle = 어시스턴트가 다시 묻지 않고 작업할 수 있는 앱입니다. 권한을 취소하면 다음번에 승인이 필요합니다.
settings-app-permissions-list-title = 부여된 권한
settings-app-permissions-hint = 취소하면 저장된 권한이 제거되며 다음 작업에서 다시 동의를 요청합니다.
settings-app-permissions-loading = 앱 권한을 불러오는 중…
settings-app-permissions-scope-always = 항상
settings-app-permissions-scope-run = 이번 실행
settings-app-permissions-scope-workspace = 이 작업 공간
settings-app-permissions-scope-conversation = 이 대화
settings-app-permissions-revoked-status = 취소됨
settings-app-permissions-active = 활성
settings-app-permissions-expired = 만료됨
settings-app-permissions-no-expiry = 만료 없음
settings-app-permissions-expires = 만료 {date}
settings-app-permissions-empty = 계정에 저장된 앱 권한이 없습니다.
settings-app-permissions-scope = 범위
settings-app-permissions-revoke = 취소
settings-app-permissions-denied = 앱 권한을 볼 권한이 없습니다.
settings-app-permissions-sign-in = 앱 권한을 관리하려면 다시 로그인하세요.
settings-app-permissions-error = 앱 권한을 지금 사용할 수 없습니다. 다시 시도하세요.
settings-app-permissions-revoking = 권한을 취소하는 중…
settings-app-permissions-revoked = 권한을 취소했습니다. 다음 작업에서 다시 동의를 요청합니다.
settings-app-permissions-not-found = 이미 삭제된 권한입니다.
settings-app-permissions-revoke-failed = 권한을 취소하지 못했습니다. 다시 시도하세요.
settings-directory-policy-title = 디렉터리 정책
settings-directory-policy-subtitle = ID 디렉터리가 적용하는 비밀번호 규칙과 현재 MFA 정책입니다.
settings-directory-policy-open-directory = 디렉터리 콘솔 열기
settings-directory-policy-password-title = 비밀번호 정책
settings-directory-policy-password-desc = 저장하면 이 규칙이 ID 디렉터리에 전송되어 다음 비밀번호 설정 시 사용됩니다.
settings-directory-policy-min-length = 최소 길이
settings-directory-policy-max-length = 최대 길이
settings-directory-policy-require-lowercase = 소문자 필수
settings-directory-policy-require-uppercase = 대문자 필수
settings-directory-policy-require-digit = 숫자 필수
settings-directory-policy-require-symbol = 기호 필수
settings-directory-policy-max-length-note = 디렉터리에는 최대 길이 필드가 없으므로 비밀번호 설정 시 General Bots가 최대값을 적용합니다.
settings-directory-policy-save = 비밀번호 정책 저장
settings-directory-policy-mfa-title = 다중 인증
settings-directory-policy-mfa-desc = 디렉터리 로그인 정책에서 읽은 유효 MFA 정책입니다.
settings-directory-policy-loading = 디렉터리 정책을 불러오는 중…
settings-directory-policy-mfa-note = MFA는 여기서 의도적으로 읽기 전용입니다. 계정이 인증 요소를 등록하기 전에 강제하면 잠길 수 있습니다. 디렉터리 콘솔에서 변경하세요.
settings-directory-policy-unavailable = 디렉터리 MFA 정책을 사용할 수 없습니다.
settings-directory-policy-yes = 예
settings-directory-policy-no = 아니요
settings-directory-policy-unknown = 알 수 없음
settings-directory-policy-mfa-force = MFA 필수
settings-directory-policy-mfa-second = 2차 인증 요소
settings-directory-policy-mfa-multi = 다중 인증 요소
settings-directory-policy-source-directory = 디렉터리 정책
settings-directory-policy-source-local = 로컬 기본값(디렉터리 사용 불가)
settings-directory-policy-source-unavailable = 사용 불가
settings-directory-policy-denied = 디렉터리 정책에는 관리자 권한이 필요합니다.
settings-directory-policy-sign-in = 디렉터리 정책을 보려면 다시 로그인하세요.
settings-directory-policy-load-failed = 디렉터리 정책을 불러오지 못했습니다.
settings-directory-policy-invalid-min = 최소 길이는 8 이상이어야 합니다.
settings-directory-policy-invalid-max = 최대 길이는 최소 길이와 128 사이여야 합니다.
settings-directory-policy-invalid-classes = 적어도 하나의 문자 종류를 요구하세요.
settings-directory-policy-saving = 비밀번호 정책을 저장하는 중…
settings-directory-policy-saved = 비밀번호 정책을 저장했습니다.
settings-directory-policy-invalid = 디렉터리가 이 규칙을 거부했습니다. 값을 확인하고 다시 시도하세요.
settings-directory-policy-save-failed = 비밀번호 정책을 저장하지 못했습니다. 다시 시도하세요.
settings-preferences-saved = 계정에 저장했습니다.
settings-preferences-save-failed = 환경설정을 저장하지 못했습니다. 다시 시도하세요.
settings-preferences-load-failed = 저장된 환경설정을 불러오지 못했습니다. 이 브라우저의 선택이 유지됩니다.

# #4638 — paired device revocation in Settings → Security.
settings-pair-device-list-title = 페어링된 장치
settings-pair-device-list-empty = 페어링된 장치가 없습니다.
settings-pair-device-unknown = 알 수 없는 장치
settings-pair-device-purpose-login = 브라우저 로그인
settings-pair-device-purpose-free-ai = 무료 AI 라우터
settings-pair-device-last-seen = 마지막 확인: { $time }
settings-pair-device-revoke = 취소
settings-pair-device-revoked = 장치가 취소되었습니다.
settings-pair-device-load-failed = 페어링된 장치를 불러오지 못했습니다.
