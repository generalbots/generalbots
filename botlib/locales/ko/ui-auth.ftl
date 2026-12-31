# =============================================================================
# General Bots — ko — Authentication screens
#
# Split from ui.ftl (#2087). English is the source of truth: author keys in
# botlib/locales/en/ and never define the same key in two files.
# =============================================================================

# -----------------------------------------------------------------------------
# Auth / Login
# -----------------------------------------------------------------------------
auth-forgot-password = 비밀번호를 잊으셨나요?
auth-reset-password = 비밀번호 재설정
auth-email = 이메일
auth-password = 비밀번호
auth-confirm-password = 비밀번호 확인
auth-remember-me = 나를 기억해
auth-login-success = 성공적으로 로그인되었습니다
auth-logout-success = 성공적으로 로그아웃되었습니다
auth-invalid-credentials = 잘못된 이메일 또는 비밀번호

# -----------------------------------------------------------------------------
# All Applications
# -----------------------------------------------------------------------------
# =============================================================================
# AUTH SCREENS - Complete translations for login, register, forgot/reset password
# =============================================================================
# -----------------------------------------------------------------------------
# Login Screen
# -----------------------------------------------------------------------------
auth-sign-in-to-account = 일반 봇 계정에 로그인하세요
auth-email-address = 이메일 주소
auth-email-placeholder = you@example.com
auth-password-placeholder = ••••••••
auth-sign-in = 로그인
auth-or-continue-with = 아니면 계속해서
auth-dont-have-account = 계정이 없나요?
auth-create-account = 계정 만들기
auth-google = 구글
auth-microsoft = 마이크로소프트
auth-github = GitHub
auth-apple = 사과

# -----------------------------------------------------------------------------
# Two-Factor Authentication
# -----------------------------------------------------------------------------
auth-2fa-title = 2단계 인증
auth-2fa-subtitle = 인증 앱의 6자리 코드를 입력하세요.
auth-2fa-verify = 코드 확인
auth-2fa-didnt-receive = 코드를 받지 못하셨나요?
auth-2fa-resend = 코드 재전송
auth-2fa-back-to-login = 로그인으로 돌아가기
auth-2fa-trust-device = 이 기기를 신뢰하세요
auth-2fa-trust-desc = 30일 동안 이 기기에서 2FA를 요청하지 마세요.

# -----------------------------------------------------------------------------
# Register Screen
# -----------------------------------------------------------------------------
auth-create-your-account = 계정 만들기
auth-join-general-bots = 일반 봇에 가입하고 구축을 시작하세요
auth-first-name = 이름
auth-last-name = 성
auth-create-password = 비밀번호 생성
auth-confirm-your-password = 비밀번호 확인
auth-password-strength = 비밀번호 강도
auth-password-weak = 약함
auth-password-fair = 박람회
auth-password-good = 좋음
auth-password-strong = 강한
auth-password-req-length = 8자 이상
auth-password-req-uppercase = 대문자 1개
auth-password-req-lowercase = 소문자 1개
auth-password-req-number = 하나의 숫자
auth-password-req-special = 특수 문자 1개
auth-passwords-match = 비밀번호가 일치합니다.
auth-passwords-dont-match = 비밀번호가 일치하지 않습니다.
auth-agree-terms = 나는 다음에 동의한다.
auth-terms-of-service = 서비스 약관
auth-and = 그리고
auth-privacy-policy = 개인 정보 보호 정책
auth-sign-up = 가입
auth-already-have-account = 이미 계정이 있나요?
auth-sign-in-link = 로그인
auth-registration-success = 계정이 성공적으로 생성되었습니다!
auth-check-email = 계정을 확인하려면 이메일을 확인하세요.
auth-email-sent-to = 다음 주소로 확인 링크를 보냈습니다.
auth-resend-verification = 확인 이메일 다시 보내기
auth-go-to-login = 로그인으로 이동

# -----------------------------------------------------------------------------
# Forgot Password Screen
# -----------------------------------------------------------------------------
auth-forgot-password-title = 비밀번호를 잊으셨나요?
auth-forgot-password-subtitle = 걱정 마세요! 이메일을 입력하시면 재설정 지침을 보내드립니다.
auth-send-reset-link = 재설정 링크 보내기
auth-back-to-login = 로그인으로 돌아가기
auth-reset-email-sent = 재설정 이메일이 전송되었습니다!
auth-reset-instructions = 비밀번호 재설정 지침을 다음 주소로 보냈습니다.
auth-check-inbox = 받은 편지함을 확인하세요
auth-check-spam = 스팸폴더가 안보이면 확인해 보세요
auth-link-expires = 링크는 1시간 후에 만료됩니다.
auth-resend-email = 이메일 재전송
auth-didnt-receive-email = 이메일을 받지 못하셨나요?

# -----------------------------------------------------------------------------
# Reset Password Screen
# -----------------------------------------------------------------------------
auth-reset-password-title = 비밀번호 재설정
auth-reset-password-subtitle = 귀하의 계정에 대한 새로운 보안 비밀번호를 만드세요
auth-new-password = 새 비밀번호
auth-confirm-new-password = 새 비밀번호 확인
auth-reset-password-btn = 비밀번호 재설정
auth-password-reset-success = 비밀번호 재설정이 성공했습니다!
auth-password-updated = 귀하의 비밀번호가 업데이트되었습니다. 이제 새 비밀번호로 로그인할 수 있습니다.
auth-invalid-token = 유효하지 않거나 만료된 링크
auth-invalid-token-desc = 이 비밀번호 재설정 링크는 유효하지 않거나 만료되었습니다. 새로운 것을 요청하세요.
auth-request-new-link = 새 링크 요청
auth-session-expired = Your session has expired. Please log in again.
auth-logout-confirm = 이 세션에서 로그아웃할까요?

# Signup resume flow
signup-resume-title = 계정 설정
signup-resume-pending = 워크스페이스를 설정하고 있습니다.
signup-resume-ready = 워크스페이스가 준비되었습니다. 계속하려면 로그인하세요.
signup-resume-paused = 설정이 일시 중지되었습니다. 다시 시도하기 전에 상태를 확인하세요.
signup-resume-status = 상태 확인
signup-resume-retry = 설정 다시 시도
signup-resume-reset = 처음부터 다시 시작
signup-resume-reference = 지원 참조 번호
signup-resume-bot = 첫 번째 봇
signup-resume-error = 설정 상태를 확인할 수 없습니다. 다시 시도하세요.
signup-resume-expired = 이 설정 세션이 종료되었습니다.
signup-resume-template = 기본 템플릿 사용
signup-resume-confirm = 이 설정을 취소하고 처음부터 다시 시작할까요?
signup-resume-quote = 프라이빗 클라우드 요청이 접수되었습니다. 지원 참조 번호를 사용해 진행 상황을 확인하세요.
