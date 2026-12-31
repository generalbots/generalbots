# =============================================================================
# General Bots — ja — Authentication screens
#
# Split from ui.ftl (#2087). English is the source of truth: author keys in
# botlib/locales/en/ and never define the same key in two files.
# =============================================================================

# -----------------------------------------------------------------------------
# Auth / Login
# -----------------------------------------------------------------------------
auth-forgot-password = パスワードをお忘れですか?
auth-reset-password = パスワードのリセット
auth-email = 電子メール
auth-password = パスワード
auth-confirm-password = パスワードの確認
auth-remember-me = 私を覚えていてください
auth-login-success = 正常にログインしました
auth-logout-success = 正常にログアウトされました
auth-invalid-credentials = 無効な電子メールまたはパスワード

# -----------------------------------------------------------------------------
# All Applications
# -----------------------------------------------------------------------------
# =============================================================================
# AUTH SCREENS - Complete translations for login, register, forgot/reset password
# =============================================================================
# -----------------------------------------------------------------------------
# Login Screen
# -----------------------------------------------------------------------------
auth-sign-in-to-account = General Bots アカウントにサインインします
auth-email-address = メールアドレス
auth-email-placeholder = you@example.com
auth-password-placeholder = ••••••••
auth-sign-in = サインイン
auth-or-continue-with = または続行してください
auth-dont-have-account = アカウントをお持ちでない場合は、
auth-create-account = アカウントを作成する
auth-google = Google
auth-microsoft = マイクロソフト
auth-github = GitHub
auth-apple = アップル

# -----------------------------------------------------------------------------
# Two-Factor Authentication
# -----------------------------------------------------------------------------
auth-2fa-title = 二要素認証
auth-2fa-subtitle = 認証アプリから 6 桁のコードを入力してください
auth-2fa-verify = コードの検証
auth-2fa-didnt-receive = コードを受け取っていませんか?
auth-2fa-resend = コードを再送信する
auth-2fa-back-to-login = ログインに戻る
auth-2fa-trust-device = このデバイスを信頼します
auth-2fa-trust-desc = このデバイスでは 30 日間 2FA を要求しないでください

# -----------------------------------------------------------------------------
# Register Screen
# -----------------------------------------------------------------------------
auth-create-your-account = アカウントを作成する
auth-join-general-bots = 一般的なボットに参加して構築を始めましょう
auth-first-name = 名
auth-last-name = 姓
auth-create-password = パスワードの作成
auth-confirm-your-password = パスワードの確認
auth-password-strength = パスワードの強度
auth-password-weak = 弱い
auth-password-fair = フェア
auth-password-good = 良い
auth-password-strong = 強い
auth-password-req-length = 少なくとも 8 文字
auth-password-req-uppercase = 大文字 1 文字
auth-password-req-lowercase = 小文字 1 文字
auth-password-req-number = 1 つの数字
auth-password-req-special = 特殊文字 1 文字
auth-passwords-match = パスワードが一致する
auth-passwords-dont-match = パスワードが一致しません
auth-agree-terms = に同意します
auth-terms-of-service = 利用規約
auth-and = そして
auth-privacy-policy = プライバシーポリシー
auth-sign-up = サインアップ
auth-already-have-account = すでにアカウントをお持ちですか?
auth-sign-in-link = サインイン
auth-registration-success = アカウントが正常に作成されました。
auth-check-email = メールをチェックしてアカウントを確認してください
auth-email-sent-to = 確認リンクを送信しました
auth-resend-verification = 確認メールを再送信する
auth-go-to-login = ログインに移動

# -----------------------------------------------------------------------------
# Forgot Password Screen
# -----------------------------------------------------------------------------
auth-forgot-password-title = パスワードをお忘れですか?
auth-forgot-password-subtitle = 心配ない！メールアドレスを入力してください。リセット手順をお送りします。
auth-send-reset-link = リセットリンクを送信する
auth-back-to-login = ログインに戻る
auth-reset-email-sent = リセットメールを送信しました!
auth-reset-instructions = パスワードのリセット手順を送信しました
auth-check-inbox = 受信箱を確認してください
auth-check-spam = 迷惑メールフォルダが見つからない場合は確認してください
auth-link-expires = リンクの有効期限は 1 時間です
auth-resend-email = メールを再送信する
auth-didnt-receive-email = メールを受信しませんでしたか?

# -----------------------------------------------------------------------------
# Reset Password Screen
# -----------------------------------------------------------------------------
auth-reset-password-title = パスワードのリセット
auth-reset-password-subtitle = アカウント用に新しい安全なパスワードを作成します
auth-new-password = 新しいパスワード
auth-confirm-new-password = 新しいパスワードを確認する
auth-reset-password-btn = パスワードのリセット
auth-password-reset-success = パスワードが正常にリセットされました!
auth-password-updated = パスワードが更新されました。新しいパスワードを使用してサインインできるようになりました。
auth-invalid-token = リンクが無効または期限切れです
auth-invalid-token-desc = このパスワード リセット リンクは無効であるか、有効期限が切れています。新しいものをリクエストしてください。
auth-request-new-link = 新しいリンクをリクエスト
auth-session-expired = Your session has expired. Please log in again.
auth-logout-confirm = このセッションからサインアウトしますか?

# Signup resume flow
signup-resume-title = アカウントの設定
signup-resume-pending = ワークスペースを設定しています。
signup-resume-ready = ワークスペースの準備ができました。続行するにはサインインしてください。
signup-resume-paused = 設定は一時停止中です。再試行する前に状態を確認してください。
signup-resume-status = 状態を確認
signup-resume-retry = 設定を再試行
signup-resume-reset = 最初からやり直す
signup-resume-reference = サポート参照番号
signup-resume-bot = 最初のボット
signup-resume-error = 設定の状態を確認できませんでした。もう一度お試しください。
signup-resume-expired = この設定セッションは終了しました。
signup-resume-template = デフォルトのテンプレートを使用
signup-resume-confirm = この設定をキャンセルして最初からやり直しますか？
signup-resume-quote = プライベートクラウドのリクエストを受け付けました。サポート参照番号を使って進捗を確認してください。
