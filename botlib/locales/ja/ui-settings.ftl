# =============================================================================
# General Bots — ja — Settings
#
# Split from ui.ftl (#2087). English is the source of truth: author keys in
# botlib/locales/en/ and never define the same key in two files.
# =============================================================================

# -----------------------------------------------------------------------------
# Settings
# -----------------------------------------------------------------------------
settings-title = 設定
settings-general = 一般
settings-account = アカウント
settings-notifications = 通知
settings-privacy = プライバシー
settings-security = セキュリティ設定

# -----------------------------------------------------------------------------
# Settings navigation of the assistant shell (#3293)
# -----------------------------------------------------------------------------
settings-persona = ペルソナ
settings-back-to-chat = 会話に戻る
settings-sign-out = サインアウト
settings-language = 言語
settings-theme = テーマ
settings-theme-light = ライト
settings-theme-dark = 暗い
settings-theme-system = システム
settings-save = 変更を保存
settings-saved = 設定が正常に保存されました
settings-create-api-key = APIキーの作成
settings-api-key-name = キー名
settings-api-key-scopes = スコープ (カンマ区切り)
settings-api-key-scopes-hint = デフォルトの「user」スコープの場合は空のままにします。
settings-api-key-expiry = 有効期限は (日) で切れます
settings-api-key-expiry-hint = 有効期限を設けない場合は空のままにします。
settings-add-webhook = Webhook の追加
settings-webhook-url = Webhook URL
settings-webhook-events = イベント (カンマ区切り)
settings-webhook-events-hint = すべてのイベントを受信するには、空のままにします。
settings-timezone = タイムゾーン
settings-date-format = 日付形式
settings-time-format = 時間の形式

# -----------------------------------------------------------------------------
# Settings - Language & Localization
# -----------------------------------------------------------------------------
settings-language-desc = 好みの言語を選択してください
settings-display-language = 表示言語
settings-language-affects = アプリケーション内のすべてのテキストに影響します
settings-date-format-desc = 日付の表示方法
settings-time-format-desc = 12 時間制または 24 時間制
settings-language-changed = 言語が正常に変更されました
settings-reload-required = 変更を適用するにはページのリロードが必要です

# Settings - Profile
settings-profile-desc = 個人情報と設定を管理する
settings-profile-photo = プロフィール写真
settings-profile-photo-desc = あなたのプロフィール写真は他のユーザーに表示されます
settings-upload-photo = 写真をアップロードする
settings-remove-photo = 削除する
settings-basic-info = 基本情報
settings-display-name = 表示名
settings-username = ユーザー名
settings-email-address = メールアドレス
settings-bio = 略歴
settings-bio-placeholder = あなた自身について教えてください...
settings-contact-info = 連絡先情報
settings-phone-number = 電話番号
settings-location = 場所
settings-website = ウェブサイト

# Settings - Security
settings-security-desc = 強化されたセキュリティでアカウントを保護する
settings-change-password = パスワードの変更
settings-change-password-desc = セキュリティを強化するためにパスワードを定期的に更新してください
settings-current-password = 現在のパスワード
settings-new-password = 新しいパスワード
settings-confirm-password = 新しいパスワードを確認する
settings-update-password = パスワードを更新する
settings-2fa = 二要素認証
settings-2fa-desc = アカウントに追加のセキュリティ層を追加します
settings-authenticator-app = 認証アプリ
settings-authenticator-desc = 2FA コードの認証アプリを使用する
settings-enable-2fa = 2FA を有効にする
settings-disable-2fa = 2FA を無効にする
settings-active-sessions = アクティブなセッション
settings-active-sessions-desc = アクティブなログインセッションを管理する
settings-this-device = このデバイス
settings-terminate-session = 終了
settings-terminate-all = 他のすべてのセッションを終了する

# Settings - Appearance
settings-appearance = 外観
settings-appearance-desc = アプリケーションの外観をカスタマイズする
settings-theme-selection = テーマ
settings-theme-selection-desc = 好みのカラーテーマを選択してください
settings-theme-blue = ブルー
settings-theme-purple = 紫
settings-theme-green = 緑
settings-theme-orange = オレンジ
settings-layout-preferences = レイアウト設定
settings-compact-mode = コンパクトモード
settings-compact-mode-desc = より多くのコンテンツを表示するにはスペースを減らしてください
settings-show-sidebar = サイドバーを表示
settings-show-sidebar-desc = ナビゲーションサイドバーを常に表示する
settings-animations = アニメーション
settings-animations-desc = UI アニメーションとトランジションを有効にする

# Settings - Notifications
settings-notifications-title = 通知
settings-notifications-desc = 通知の受け取り方法を制御する
settings-email-notifications = 電子メール通知
settings-direct-messages = ダイレクトメッセージ
settings-direct-messages-desc = 新しいダイレクトメッセージのメールを受信する
settings-mentions = 言及
settings-mentions-desc = 誰かがあなたにメンションしたときにメールを受け取る
settings-weekly-digest = ウィークリーダイジェスト
settings-weekly-digest-desc = 毎週のアクティビティの概要を取得する
settings-marketing = マーケティング
settings-marketing-desc = ニュースや製品の最新情報を受け取る
settings-push-notifications = プッシュ通知
settings-enable-push = プッシュ通知を有効にする
settings-enable-push-desc = ブラウザのプッシュ通知を受信する
settings-notification-sound = サウンド
settings-notification-sound-desc = 通知音を鳴らす
settings-in-app-notifications = アプリ内通知

# Settings - Storage
settings-storage = ストレージ
settings-storage-desc = ストレージの使用状況を管理する
settings-storage-usage = ストレージの使用量
settings-storage-used = { $total }中{ $used }が使用されました
settings-storage-upgrade = ストレージのアップグレード

# Settings - Privacy
settings-privacy-title = プライバシー
settings-privacy-desc = プライバシー設定を管理する
settings-data-collection = データ収集
settings-analytics = 分析
settings-analytics-desc = 匿名の使用状況データを送信して改善にご協力ください
settings-crash-reports = クラッシュレポート
settings-crash-reports-desc = クラッシュレポートを自動的に送信する
settings-download-data = データをダウンロードする
settings-download-data-desc = すべてのデータのコピーを取得する
settings-delete-account = アカウントの削除
settings-delete-account-desc = アカウントとすべてのデータを完全に削除します
settings-delete-account-warning = この操作は元に戻せません

# Settings - Billing
settings-billing = 請求
settings-billing-desc = サブスクリプションと支払い方法を管理する
settings-current-plan = 現在の計画
settings-free-plan = 無料プラン
settings-pro-plan = プロプラン
settings-enterprise-plan = エンタープライズプラン
settings-upgrade-plan = アップグレードプラン
settings-payment-methods = 支払い方法
settings-add-payment = 支払い方法の追加
settings-billing-history = 請求履歴

# -----------------------------------------------------------------------------
# OAuth Account Linking (Settings)
# -----------------------------------------------------------------------------
oauth-connected-accounts = 接続されたアカウント
oauth-connect = 接続する
oauth-unlink = リンクを解除する
oauth-not-connected = 接続されていません
oauth-linked = リンク済み
oauth-no-accounts = まだアカウントがリンクされていません。
oauth-loading = リンクされたアカウントを読み込んでいます…

## Payment cards (Stripe SetupIntent)
cards-title = 支払いとカード
cards-saved = 保存されたカード
cards-hint = カードは当社の決済プロバイダーによって安全に保管されます。カード番号が当社のサーバーに届くことはありません。
cards-add = カードを追加
cards-add-first = 最初のカードを追加する
cards-none = まだカードが保存されていません
cards-empty-hint = カードを追加すると、自動請求と迅速なチェックアウトが可能になります。安全な支払いプロバイダーにリダイレクトされ、カードの詳細を入力します。
cards-default = デフォルト
cards-set-default = デフォルトを設定する
cards-default-btn = デフォルトカード
cards-remove = 削除する
cards-remove-confirm = このカードを削除しますか?
cards-expires = 有効期限が切れます
cards-load-error = 保存されたカードを読み込めませんでした。
cards-add-error = カードを追加できませんでした
cards-default-error = デフォルトを更新できませんでした
cards-remove-error = カードを取り出せませんでした
cards-default-updated = デフォルトカードが更新されました
cards-removed = カードが削除されました

# Settings → Model (#2568)
mdl-title = モデル
mdl-subtitle = アシスタントが考える場所です。このマシンで動くモデル、プロバイダーのエンドポイント、無料のホストモデル、またはサブスクリプションエージェントから選びます。
mdl-current = 現在のモデル
mdl-where = アシスタントが考える場所
mdl-local = このコンピューター
mdl-own = 組織のサーバーまたはプロバイダーキー
mdl-free = 無料のホストモデル
mdl-active = 使用中
mdl-endpoint = エンドポイントURL
mdl-model = モデル
mdl-key = APIキー
mdl-key-stored = キー保存済み
mdl-test = テスト
mdl-save = 保存
mdl-test-ok = 接続可能、レイテンシ %ms ms
mdl-test-fail = 失敗: %e
mdl-testing = テスト中…
mdl-saving = 保存中…
mdl-saved = 保存しました。次のメッセージから有効になります。
mdl-swapped = 準備完了。新しいモデルが有効です。
mdl-restart = 保存しました。新しいモデルを使うにはアプリを再起動してください。
mdl-admin-only = モデルを変更できるのは管理者のみです。
mdl-loading = 読み込み中…
mdl-local-active = 有効なローカルモデル: %m
mdl-local-hint = On-device AI ページでモデルを選ぶと、ここで使用できます。
mdl-local-open = On-device AI を開く
mdl-free-note = 入力・添付した内容は %h に送信されます。
mdl-inconsistent = モデル設定が矛盾しています。
mdl-restore-free = 無料モデルに戻す
mdl-confirm-external = 入力・添付した内容はこのコンピューターの外にある %h に送信されます。続行しますか？
mdl-scope-machine = このコンピューター
mdl-scope-network = 組織のサーバー (%h)
mdl-scope-external = 外部ホスト (%h)
mdl-unavailable = このサーバーはモデルAPIを公開していません。
mdl-acp = サブスクリプションエージェント
mdl-acp-hint = エージェントはシステムの他の部分とは別に、このコンピューターの隔離された仮想マシンで動作します。サブスクリプションはそのエージェント経由で応答し、チャットのエンジンメニューで選択します。
mdl-acp-none = サブスクリプションアカウントはまだ接続されていません。
mdl-acp-connect = アカウントを接続
mdl-acp-use = チャットで使用
mdl-acp-used = チャットは %a を使用します。

mdl-acp-scope = チャットで使用中。このコンピューターの隔離された空間で動作します。
mdl-acp-retry = 再試行
mdl-acp-store-fail = このブラウザーではページがチャットのエンジン選択を保存できません。
mdl-local-failed = ローカルモデル %m を起動できませんでした。%e
mdl-fail-too-old = 推論エンジンがこのモデルより古いです。On-device AI ページでローカルエンジンを更新して再試行してください。
mdl-fail-memory = このモデルに十分な空きメモリがありません。On-device AI ページでより小さいモデルを選んでください。
mdl-fail-integrity = インストール後にエンジンのファイルが変更されました。On-device AI ページでローカルエンジンを再インストールしてください。
mdl-fail-generic = モデルを起動できませんでした。
mdl-local-retry = ローカルで再試行
mdl-local-retrying = ローカルモデルを再起動しています…
mdl-local-retry-ok = ローカルモデルが再び動作しています。
mdl-local-use-free = 無料モデルを使用
# Settings → Model: sampling, response cache and the engine values (#3236)
mdl-cache-title = 応答キャッシュ
mdl-cache-subtitle = 同じ質問への応答を再利用し、二重に支払わないようにします。
mdl-cache-enabled = 応答をキャッシュする
mdl-cache-semantic = 同一のテキストだけでなく、似た質問も一致とみなす
mdl-cache-semantic-note = このコンピューターに埋め込みエンジンが必要です。
mdl-cache-threshold = 類似度のしきい値
mdl-cache-threshold-hint = 保存済みの質問にこれ以上似ていれば、その応答を再利用します。既定値: %v。
mdl-cache-ttl = 応答の保持時間（秒）
mdl-cache-save = キャッシュを保存
mdl-cache-saved = キャッシュを保存しました。次のメッセージから適用されます。
mdl-cache-invalid-threshold = しきい値は 0 より大きく、1 以下である必要があります。
mdl-cache-invalid-ttl = 保持時間は %min 秒から %max 秒の間である必要があります。
mdl-temp-title = 生成
mdl-temp-label = 温度
mdl-temp-hint = 0 は出典に近い応答に、2 はより多様な応答になります（既定値 %v）。パイプラインがこの値を読むまで、チャットのリクエストはプロバイダーの既定値を送信します。
mdl-temp-invalid = 温度は 0 から 2 の間である必要があります。
mdl-temp-save = 生成を保存
mdl-temp-saved = 生成を保存しました。
mdl-derived-title = 詳細: エンジンが決める値
mdl-derived-subtitle = これらは設定ではなく、インストールされたエンジンとこのコンピューターから決まります。ローカルモデルの診断用で、ここでは編集できません。
mdl-derived-source-engine = インストール済みエンジン
mdl-derived-source-host = このコンピューター
mdl-derived-source-model = モデルファイル
mdl-derived-source-limits = 実行上限
mdl-derived-source-stack = インストール構成
mdl-tuning-loading = 読み込み中…
mdl-tuning-unavailable = このサーバーはモデル設定 API を公開していません。
# Settings → Model — provider picker and per-key models (#2568)
mdl-prov-intro = プロバイダーを選択してください。アドレスは自動で入力されます。モデルを選び、キーを貼り付けるだけです。
mdl-prov-search = プロバイダーを検索
mdl-prov-connect = 接続
mdl-prov-none = その名前のプロバイダーはありません。
mdl-prov-org-title = 組織のサーバー
mdl-prov-org-desc = OpenAI API と互換性のあるサーバー（vLLM、Ollama、LM Studio、Azure…）
mdl-prov-add = 追加
mdl-prov-back = すべてのプロバイダー
mdl-prov-address = アドレス
mdl-prov-auto = 自動
mdl-prov-url-ph = https://server.example/v1/chat/completions
mdl-prov-model-list = モデル一覧
mdl-prov-other = 別のモデル…
mdl-prov-other-ph = 正確なモデル名
mdl-prov-get-key = 取得方法
mdl-prov-key-ph = ここにキーを貼り付け
mdl-prov-key-opt = サーバーがキーを必要としない場合は空欄のままにしてください。
mdl-prov-key-again = キーが保存されています。保存するにはキーをもう一度貼り付けてください。
mdl-prov-sent = 入力および添付した内容は、このコンピューターの外にある %h に送信されます。
mdl-prov-said = プロバイダーの応答:
mdl-prov-test = 接続テスト
mdl-prov-use = このプロバイダーを使う
mdl-prov-url-needed = サーバーのアドレスを入力してください。
mdl-prov-model-needed = モデルを選択してください。
mdl-prov-key-needed = API キーを貼り付けてください。
mdl-err-key-refused = キーが拒否されました
mdl-err-provider-refused = プロバイダーがリクエストを拒否しました: キーとモデルを確認してください
mdl-err-not-found = モデルまたはアドレスが見つかりません
mdl-err-limit = 利用制限に達しました
mdl-err-no-answer = サーバーが応答しませんでした
mdl-err-timeout = サーバーの応答がタイムアウトしました
mdl-prov-desc-openai = GPT モデル
mdl-prov-desc-xai = Grok モデル
mdl-prov-desc-kimi = Kimi モデル
mdl-prov-desc-zhipu = GLM モデル
mdl-prov-desc-hunyuan = Hunyuan モデル
mdl-prov-desc-minimax = MiniMax モデル
mdl-prov-desc-anthropic = Claude Opus、Sonnet、Haiku
mdl-prov-desc-gemini = Google AI Studio 経由の Gemini
mdl-prov-desc-meta = Meta API 経由の Llama
mdl-prov-desc-mistral = Mistral Large および Small（ヨーロッパ）
mdl-prov-desc-deepseek = DeepSeek Chat および Reasoner
mdl-prov-desc-qwen = Model Studio 経由の Qwen
mdl-prov-desc-openrouter = 1 つのキーで数百のモデル
mdl-prov-desc-groq = 非常に高速な応答のオープンモデル
mdl-km-title = このキーのモデル
mdl-km-fetch = モデルを取得
mdl-km-hint = このキーで利用できるモデルを取得し、チャットメニューに表示するモデルをオンにします。
mdl-km-unavailable = このサーバーではモデルの検出は利用できません。
mdl-km-no-match = その名前のモデルはありません。
mdl-km-filter = モデルを絞り込む
mdl-km-count = %t 件中 %n 件オン
mdl-km-save = モデルを保存
mdl-km-fetch-fail = モデルを取得できませんでした（%e）。
mdl-km-empty = プロバイダーがモデルを返しませんでした。
mdl-km-fetching = モデルを取得中…
mdl-km-saving = 保存中…
mdl-km-saved = モデルを保存しました。オンのモデルはチャットメニューに表示されます。
mdl-km-save-fail = 保存できませんでした（%e）。
mdl-km-stored = キー欄が空の場合、検索には保存済みのキーが使われます。

# Settings → Instructions, Shortcuts, Text size (#2568)
instr-title = カスタム指示
instr-subtitle = アシスタントにあなた自身と回答の希望を伝えます。
instr-enabled = カスタム指示を有効化
instr-enabled-desc = オフのとき、アシスタントはこの指示なしで回答します。
instr-about = アシスタントに知っておいてほしいこと
instr-about-placeholder = 役割、言語、状況、好み…
instr-response = アシスタントの回答方法
instr-response-placeholder = 口調、詳細度、形式…
instr-save = 保存
instr-saving = 保存中…
instr-saved = 保存しました。
instr-save-failed = 保存できませんでした: %e
instr-loading = 読み込み中…
instr-load-failed = 読み込めませんでした: %e
instr-unavailable = このサーバーはカスタム指示を提供していません。

# Settings → Persona identity + memory master switch (#3261)
# Same payload as the assistant shell: name, icon, photo, about, response, enabled.
persona-title = アシスタントのアイデンティティ
persona-subtitle = 新しい会話のたびに、アシスタントが会話ヘッダーに表示する名前とアイコンです。
persona-name = アシスタントの名前
persona-name-placeholder = 例: 部署のアシスタント
persona-icon-label = アイコンまたは写真
persona-icon-robot = ロボット
persona-icon-spark = きらめき
persona-icon-building = 公共の建物
persona-icon-book = 本
persona-icon-shield = 盾
persona-icon-feather = 羽根
persona-icon-leaf = 葉
persona-icon-compass = コンパス
persona-photo-hint = PNG、JPEG、WebP 形式で 10 MB まで。写真は正方形に切り抜かれ、プロフィールに保存されます。
persona-photo-upload = 写真をアップロード
persona-photo-change = 写真を変更
persona-photo-invalid = 10 MB までの PNG、JPEG、WebP 画像を選んでください。
persona-styles = スタイルから始める
persona-style-professional = プロフェッショナル
persona-style-friendly = フレンドリー
persona-style-direct = 簡潔
persona-style-teaching = わかりやすい説明
persona-style-technical = 技術的
persona-style-professional-text = 丁寧で客観的な日本語で、必要に応じて箇条書きを使って回答してください。資料を使った場合は出典を示してください。
persona-style-friendly-text = 会話的で前向きな口調で、親しみやすく、役立つ回答を心がけてください。
persona-style-direct-text = 要点だけを答えてください。短く、前置きや質問の繰り返しは不要です。
persona-style-teaching-text = テーマを学んでいる人に向けて、簡単な例を使いながら順を追って説明してください。
persona-style-technical-text = 技術用語を正確に使い、計算や規程に基づく回答では根拠を示してください。
memory-master-title = メモリを使用する
memory-master-desc = オフのとき、アシスタントはメモリを読み取らず、保存もしません。
memory-master-off-note = メモリはオフです。新しい会話は記憶された事実なしで始まり、新しい内容は保存されません。何も削除されていません。下の事実は保存されたままで、メモリを再びオンにすると戻ります。
memory-master-saving = 保存中…
memory-master-saved-on = メモリはオンです。アシスタントは再びメモリを読み取り、保存します。
memory-master-saved-off = メモリはオフです。何も読み取りも保存もされず、保存済みの事実は保持されます。
memory-master-failed = メモリ設定を変更できませんでした。もう一度お試しください。
memory-syncing = 同期中…
memory-synced = 同期済み
memory-sync-signed-out = サインインしていません
memory-empty = まだ何も記憶されていません。会話の中でアシスタントが事実を追加します。上で検索または絞り込みができます。
memory-edit = 編集
memory-forget = 忘れる
memory-edit-value-aria = メモリの値を編集
memory-scope-aria = メモリの範囲
memory-clear-confirm = 記憶されたすべての事実を、サーバーとこのブラウザから忘れますか？
sc-subtitle = スイート内のどこでも Shift + ? を押すとこの一覧が開きます。
sc-group-general = 一般
sc-group-drive = ドライブ
sc-note = 入力中はショートカットが無効になり、メッセージやフォームを中断しません。
ts-title = 文字サイズ
ts-desc = スイート全体の文字サイズを選択
ts-small = 小
ts-default = 標準
ts-large = 大
ts-xlarge = 特大
# Settings → Appearance: chat background pattern
chatbg-title = チャットの背景
chatbg-desc = 会話の背景パターンを選択
chatbg-none = なし
chatbg-image = 紙
chatbg-dots = ドット
chatbg-microdots = マイクロドット
chatbg-grid = グリッド
chatbg-blueprint = 設計図
chatbg-weave = 織り目
chatbg-mosaic = モザイク

# semantic i18n key (#2542)
settings-network-participation-desc = このインストールがピアネットワークに参加するかどうかを制御します

# semantic i18n key (#2542)
settings-p2p-network = P2Pネットワーク

# semantic i18n key (#2542)
settings-network-mode-label = ネットワークモード

# semantic i18n key (#2542)
settings-network-mode-p2p = P2P（推奨）
settings-network-p2p-description = オフラインモードではすべての接続が <code>127.0.0.1</code> に保たれ、共有リンクはローカルネットワーク内でのみ機能します。<br />P2P は、共有リンクの無料リレーやピア検出などの将来機能を有効にします。明示的に共有するまで、このマシンからデータが外部に送信されることはありません。
settings-network-p2p-restart-hint = この設定はローカルに保存され、アプリの再起動後に有効になります。リレーのエンドポイントは固定です (<code id="network-relay-host">peer.generalbots.org</code>)。ピアおよびホームサイトの解決には常にこれが使用されるため、手動設定は不要です。

# semantic i18n key (#2542)
settings-role-viewer = 閲覧者

# semantic i18n key (#2542)
settings-register-dns-hostname = DNSホスト名を登録

# semantic i18n key (#2542)
settings-dns-aaaa-ipv6 = AAAA (IPv6)

# semantic i18n key (#2542)
settings-dns-cname = CNAME

# semantic i18n key (#2542)
settings-create-token = トークンを作成

# semantic i18n key (#2542)
settings-system-preview-desc = このデプロイメントのプレビューモードとバージョン情報

# semantic i18n key (#2542)
settings-system-preview-surface-desc = インストール内容ではなく、表示される範囲を制御します。

# semantic i18n key (#2542)
settings-system-preview-toggle-desc = プレビュー中のアプリと設定ツリー全体を表示します。オフにするとこのエディションの基本設定のみ表示されます。

# semantic i18n key (#2542)
settings-component-versions = コンポーネントのバージョン

# semantic i18n key (#2542)
settings-component-versions-desc = このインストールの BotServer、BotUI、サービスのバージョン

# semantic i18n key (#2542)
settings-open-versions = バージョンを開く

# semantic i18n key (#2542)
settings-on-device-ai = デバイス上のAI

# semantic i18n key (#2542)
settings-operating-system = オペレーティングシステム

# semantic i18n key (#2542)
settings-ledger = 台帳

# semantic i18n key (#2542)
settings-updates = 更新

# semantic i18n key (#2542)
settings-this-workspace = このワークスペース

# semantic i18n key (#2542)
settings-loading-identity = IDを読み込み中…

# semantic i18n key (#2542)
settings-plan-placeholder = プラン: —

# semantic i18n key (#2542)
settings-preview-placeholder = プレビュー: —

# semantic i18n key (#2542)
settings-oda-subtitle = このコンピューターで動くモデルです。ハードウェアに合うモデルをダウンロードして有効にすると、ローカルエンジンがすぐに読み込みます。API キーは使いません。

# semantic i18n key (#2542)
settings-oda-detecting-hardware = ハードウェアを検出中…

# semantic i18n key (#2542)
settings-oda-recommended-for-machine = このマシンに推奨

# semantic i18n key (#2542)
settings-oda-activate = 有効化

# semantic i18n key (#2542)
settings-oda-models = モデル

# semantic i18n key (#2542)
settings-oda-model = モデル

# semantic i18n key (#2542)
settings-oda-params = パラメータ

# semantic i18n key (#2542)
settings-oda-quant = 量子化

# semantic i18n key (#2542)
settings-oda-min-vram = 最小VRAM

# semantic i18n key (#2542)
settings-oda-loading-models = モデルを読み込み中…

# semantic i18n key (#2542)
settings-date-format-mm-dd-yyyy-us = MM/DD/YYYY（米国）

# semantic i18n key (#2542)
settings-date-format-dd-mm-yyyy-eu-br = DD/MM/YYYY（EU/ブラジル）

# semantic i18n key (#2542)
settings-date-format-yyyy-mm-dd-iso = YYYY-MM-DD（ISO）

# semantic i18n key (#2542)
settings-timezone-america-new-york = ニューヨーク (GMT-5)

# semantic i18n key (#2542)
settings-timezone-america-los-angeles = ロサンゼルス (GMT-8)

# semantic i18n key (#2542)
settings-timezone-europe-london = ロンドン (GMT+0)

# semantic i18n key (#2542)
settings-timezone-europe-paris = パリ (GMT+1)

# semantic i18n key (#2542)
settings-timezone-asia-tokyo = 東京 (GMT+9)

# semantic i18n key (#2542)
settings-desktop-wallpaper = デスクトップの壁紙

# semantic i18n key (#2542)
settings-desktop-wallpaper-desc = デスクトップに表示する背景を選択します

# semantic i18n key (#2542)
settings-organizations-bots = 組織とボット

# semantic i18n key (#2542)
settings-organizations-bots-desc = 組織とボットの階層を管理します

# semantic i18n key (#2542)
settings-current-organization = 現在の組織

# semantic i18n key (#2542)
settings-current-organization-desc = 管理する組織を選択してください

# semantic i18n key (#2542)
settings-loading-organizations = 組織を読み込み中...

# semantic i18n key (#2542)
settings-bot-tree = ボットツリー

# semantic i18n key (#2542)
settings-bot-tree-desc = 選択した組織に属するボット

# semantic i18n key (#2542)
settings-loading-bots = ボットを読み込み中...

# semantic i18n key (#2542)
settings-storage-sync-desc = ストレージと同期の設定を管理します

# semantic i18n key (#2542)
settings-knowledge = ナレッジ

# semantic i18n key (#2542)
settings-drive-files-as-context = すべてのDriveファイルをナレッジコンテキストとして使用する

# semantic i18n key (#2542)
settings-drive-files-as-context-desc = 有効（デフォルト）の場合、最近のDriveファイル名が各チャットのやり取りに含まれ、アシスタントがコンテキストとして使用できます。Driveをプロンプトから除外するにはオフにしてください。

# semantic i18n key (#2542)
settings-loading-storage-information = ストレージ情報を読み込み中...

# semantic i18n key (#2542)
settings-connected-cloud-storage = 接続済みクラウドストレージ

# semantic i18n key (#2542)
settings-loading-storage-connections = ストレージ接続を読み込み中...

# semantic i18n key (#2542)
settings-os-subtitle = このシェルインストール用の低レベルなホスト設定とツール

# semantic i18n key (#2542)
settings-os-host-identity-desc = ホストの識別情報、カーネル、タイムゾーン

# semantic i18n key (#2542)
settings-os-kernel = カーネル

# semantic i18n key (#2542)
settings-os-architecture = アーキテクチャ

# semantic i18n key (#2542)
settings-os-host-readonly-hint = この段階ではホスト名とタイムゾーンは読み取り専用です。変更するには、ターミナルアプリまたはキオスクイメージのホストツールを使用してください。

# semantic i18n key (#2542)
settings-os-services-desc = ホストサービスの開始、停止、再起動

# semantic i18n key (#2542)
settings-os-load-services-hint = パネルを開いてサービスを読み込みます。

# semantic i18n key (#2542)
settings-os-disk-usage-desc = マウントされたファイルシステムのディスク使用量

# semantic i18n key (#2542)
settings-os-load-storage-hint = パネルを開いてストレージを読み込みます。

# semantic i18n key (#2542)
settings-os-log-files = ログファイル

# semantic i18n key (#2542)
settings-os-log-files-desc = このインストールが書き込むファイル（場所とサイズ付き）

# semantic i18n key (#2542)
settings-os-load-log-files-hint = パネルを開いてログファイルを読み込みます。

# semantic i18n key (#2542)
settings-os-tail-log-desc = サービスログの最後の200行を表示

# semantic i18n key (#2542)
settings-os-reload = 再読み込み

# semantic i18n key (#2542)
settings-os-restart-service-title = サービスを再起動

# semantic i18n key (#2542)
settings-os-the-service = サービス

# semantic i18n key (#2542)
settings-os-service-name = サービス名

# semantic i18n key (#2542)
settings-os-restart-action = 再起動

# semantic i18n key (#2542)
settings-os-restart-confirm-message = <strong id="os-restart-service-name" data-i18n="settings-os-the-service">サービス</strong>を再起動しますか？確認のためサービス名を入力してください。再起動は監査ログに記録されます。

# semantic i18n key (#2542)
settings-profile-directory-managed = Zitadel ディレクトリで管理

# semantic i18n key (#2542)
settings-profile-open-directory-profile = ディレクトリプロファイルを開く

# semantic i18n key (#2542)
settings-profile-public-title = 公開プロフィール

# semantic i18n key (#2542)
settings-profile-public-desc = General Bots ホームページでの表示方法

# semantic i18n key (#2542)
settings-profile-public-display-name = 公開表示名

# semantic i18n key (#2542)
settings-profile-public-url-label = プロフィール URL は次のようになります

# semantic i18n key (#2542)
settings-profile-coming-soon = 近日公開

# semantic i18n key (#2542)
settings-profile-public-bio = 公開プロフィール

# semantic i18n key (#2542)
settings-profile-public-url-placeholder = your-name.generalbots.org

# semantic i18n key (#2542)
settings-profile-language-region = 言語と地域

# semantic i18n key (#2542)
settings-profile-public-url-hint-html = General Bots ホームサイトリレーが提供されると（#1867）、ページは <strong><span id="public-profile-url-hint" data-i18n="settings-profile-public-url-placeholder">your-name.generalbots.org</span></strong> で公開されます。

# semantic i18n key (#2542)
settings-security-directory-note = ID、セッション、2FA は Zitadel ディレクトリで管理されます

# semantic i18n key (#2542)
settings-security-open-directory-security = ディレクトリのセキュリティを開く

# semantic i18n key (#2542)
settings-security-connected-devices = 接続済みデバイス

# semantic i18n key (#2542)
settings-security-connected-devices-desc = アカウントにアクセスしたデバイス

# semantic i18n key (#2542)
settings-security-local-data = ローカルデータ

# semantic i18n key (#2542)
settings-security-local-data-desc = このインストールでは、すべてがこのデバイスに保存されます。

# semantic i18n key (#2542)
settings-security-export-local-data = ローカルデータをエクスポート

# semantic i18n key (#2542)
settings-security-export-local-data-desc = このデバイスに保存されているデータをダウンロード

# semantic i18n key (#2542)
settings-security-clear-local-cache = ローカルキャッシュをクリア

# semantic i18n key (#2542)
settings-security-clear-local-cache-desc = このブラウザプロファイルに保存されたキャッシュ設定と下書きを削除します

# semantic i18n key (#2542)
settings-security-clear-cache-action = キャッシュをクリア

# semantic i18n key (#2542)
settings-shared-links-subtitle = 公開ファイルリンクを送信先の相手にどのように届けるかを選択します

# semantic i18n key (#2542)
settings-shared-links-loopback-warning-title = 現在、このマシンにしかアクセスできません。

# semantic i18n key (#2542)
settings-shared-links-loopback-warning-body-html = コピーしたループバックリンク（<code>127.0.0.1</code>）は、あなたのコンピューターではなく受信者自身のコンピューターで開きます。このマシン外でリンクを共有する前に、LANアドレスを使用するか、ドメインを設定するか、無料の General Bots アドレスを待ってください。

# semantic i18n key (#2542)
settings-shared-links-lan-title = このネットワーク

# semantic i18n key (#2542)
settings-shared-links-lan-desc = Wi-Fi または有線ネットワーク上の全員

# semantic i18n key (#2542)
settings-shared-links-on-this-computer = このコンピューター上

# semantic i18n key (#2542)
settings-shared-links-on-this-network = このネットワーク上

# semantic i18n key (#2542)
settings-shared-links-lan-detail = 同じネットワーク上の誰でも利用できます。このマシンからデータが外部に出ることはありません。

# semantic i18n key (#2542)
settings-shared-links-lan-config-title = 設定

# semantic i18n key (#2542)
settings-shared-links-lan-config-body-html = この階層は既定で有効です。ローカルサーバーはすべてのインターフェイスで待ち受けます。同じネットワーク上の別のデバイスからネットワークアドレスを開いてください。デバイス間の通信がブロックされている場合は、このコンピューターで受信 TCP ポート <code id="shared-links-port">8080</code> を許可してください。

# semantic i18n key (#2542)
settings-shared-links-lan-config-local-html = <code>.local</code> 名が解決されない場合は、このコンピューターの IPv4 アドレスを使用してください（例: <code>http://192.168.1.20:8080</code>）。

# semantic i18n key (#2542)
settings-shared-links-domain-title = 自分のドメイン

# semantic i18n key (#2542)
settings-shared-links-domain-desc = 自分で管理でき、インターネットからアクセス可能な名前

# semantic i18n key (#2542)
settings-shared-links-public-link = 公開リンク

# semantic i18n key (#2542)
settings-shared-links-domain-not-configured = 未設定 — 新しいリンクは上記のローカルアドレスにフォールバックします。

# semantic i18n key (#2542)
settings-shared-links-domain-config-title = 設定方法

# semantic i18n key (#2542)
settings-shared-links-domain-config-dns-html = DNS レコード（例: <code>files.example.com</code>）をこのコンピューターの公開アドレスに向けてください。

# semantic i18n key (#2542)
settings-shared-links-domain-config-url-html = このインストールの公開ベース URL を設定します: <pre><code>PUBLIC_BASE_URL=https://files.example.com</code></pre> または製品ファイルで: <pre><code>public_base_url=https://files.example.com</code></pre>

# semantic i18n key (#2542)
settings-shared-links-domain-config-restart = 新しい共有リンクがドメインで作成されるようにデスクトップアプリを再起動してください。既存のリンクはトークンを保持します。

# semantic i18n key (#2542)
settings-shared-links-domain-config-hint = レジストラトークンはローカルの保管庫に保存され、ログには書き込まれません。自動 DNS 更新と TLS 証明書はこの issue で追跡されているドメインプロバイダー作業の一部です。それが提供されるまでは、レジストラでレコードを最新の状態に保ってください。

# semantic i18n key (#2542)
settings-shared-links-free-title = 無料の General Bots アドレス

# semantic i18n key (#2542)
settings-shared-links-free-desc = General Bots が提供する名前。ドメインは不要です

# semantic i18n key (#2542)
settings-shared-links-free-unavailable-html = まだ利用できません。デスクトップはオフラインで動作するため、この階層には無料の DNS ゾーンと、直接到達できないマシン用のリレーが必要です。#1864 で追跡されている <code>botpublic</code> 作業とともに無効の状態で提供されます。

# semantic i18n key (#2542)
settings-shared-links-free-what-title = 実行される内容

# semantic i18n key (#2542)
settings-shared-links-free-what-body-html = 無料アカウントは名前を保持します。ファイルは保持しません。マシンに直接到達できない場合、管理されたリレー（<code id="shared-links-relay-host">peer.generalbots.org</code>）は共有ファイルの暗号化されたコピーのみを保持し、そのコピーは期限切れになります。手動でのリレー設定は不要です。

# semantic i18n key (#2542)
settings-shared-links-peer-title = マスターピアスイッチ

# semantic i18n key (#2542)
settings-shared-links-peer-desc-html = このインストールのすべての P2P トラフィックを停止します。オフラインモードでは、すべての接続が <code>127.0.0.1</code> に保たれます。

# semantic i18n key (#2542)
settings-shared-links-offline-default = オフライン（既定）

# semantic i18n key (#2542)
settings-shared-links-p2p-opt-in = P2P（オプトイン）

# semantic i18n key (#2542)
settings-shared-links-relay-hint-html = リレーエンドポイントは固定です（<code>peer.generalbots.org</code>）。この設定を変更すると、完全に反映するためにアプリの再起動が必要になる場合があります。

# semantic i18n key (#2542)
settings-shared-links-check-again = 再確認

# semantic i18n key (#2542)
settings-admin-bots-loading = ボットを読み込み中...

# semantic i18n key (#2542)
settings-admin-domain-configuration = ドメイン設定

# semantic i18n key (#2542)
settings-admin-audit-loading = 監査ログを読み込み中...

# semantic i18n key (#2542)
settings-updates-subtitle = 最新の GitHub リリースを確認し、公式ダウンロードへ移動します

# semantic i18n key (#2542)
settings-updates-desktop-title = デスクトップの更新

# semantic i18n key (#2542)
settings-updates-desktop-checks-html = アプリは <code>github.com/generalbots/generalbots/releases/latest</code> を確認します。インストールは常に任意です。

# semantic i18n key (#2542)
settings-updates-check-startup = 起動時に更新を確認する

# semantic i18n key (#2542)
settings-updates-check-startup-desc = 1日に最大1回実行され、通知のみを表示します。これがオフの場合でも「今すぐ確認」を使用できます。

# semantic i18n key (#2542)
settings-updates-current-version = 現在のバージョン

# semantic i18n key (#2542)
settings-updates-never = なし

# semantic i18n key (#2542)
settings-updates-check-now = 今すぐ確認

# semantic i18n key (#2542)
settings-updates-view-release-notes = リリースノートを表示

# semantic i18n key (#2542)
settings-updates-not-checked-yet = まだ確認されていません。

# semantic i18n key (#2542)
settings-versions-subtitle = コンポーネントのバージョンと更新の可用性

# semantic i18n key (#2542)
settings-versions-loading = バージョン情報を読み込み中...

# semantic i18n key (#2542)
settings-ledger-description = すべてのターミナルおよびブラウザー操作、同意の判断、結果、スクリーンショットのパス。

# semantic i18n key (#2542)
settings-ledger-actions-title = アクション台帳

# semantic i18n key (#2542)
settings-ledger-tab-terminal = ターミナル

# semantic i18n key (#2542)
settings-ledger-tab-browser = ブラウザー

# semantic i18n key (#2542)
settings-ledger-tab-budgets = 予算

# semantic i18n key (#2542)
settings-ledger-tab-ttft = TTFT

# semantic i18n key (#2542)
settings-integrations-subtitle = 外部サービスを接続し、API アクセスを管理します

# semantic i18n key (#2542)
settings-open-integrations = 統合を開く

# semantic i18n key (#2542)
settings-personal-access-tokens = 個人アクセストークン

# semantic i18n key (#2542)
settings-personal-tokens-desc = 自分として API を呼び出すために発行するトークン（<code>gb_…</code>）。モデルプロバイダーのキーは統合アプリにあります。

# semantic i18n key (#2542)
settings-no-api-keys = API キーはまだ作成されていません

# semantic i18n key (#2542)
settings-webhooks-title = Webhook

# semantic i18n key (#2542)
settings-no-webhooks = Webhook が設定されていません

# semantic i18n key (#2542)
settings-full-catalog = 全カタログ

# semantic i18n key (#2542)
settings-loading-mcp-servers = MCP サーバーを読み込み中

# semantic i18n key (#2542)
settings-agent-skills = エージェントスキル

# semantic i18n key (#2542)
settings-import-skill = スキルをインポート

# semantic i18n key (#2542)
settings-loading-skills = スキルを読み込み中

# semantic i18n key (#2542)
settings-ai-accounts-subtitle = Claude Code と ChatGPT のプラン契約はユーザーごとです。認証情報はエージェント VM またはローカルボールトに保持され、ここにはステータスと表示メタデータのみが保存されます。

# semantic i18n key (#2542)
settings-subscription-accounts = サブスクリプションアカウント

# semantic i18n key (#2542)
settings-ai-accounts-desc = アカウントを接続し、Vibe エージェントタイプに割り当てます

# semantic i18n key (#2542)
settings-loading-ai-accounts = AI アカウントを読み込み中…

# Per-agent model toggles and "use in chat" (#3260)
settings-ai-accounts-models-hint = 接続済みのエージェントには、チャットメニューに表示されるモデルが一覧表示されます。
settings-ai-models-title = チャットメニューのモデル
settings-ai-models-tip = チャットメニューに表示するこのエージェントのモデルをオンにします。
settings-ai-models-count = オン { $on } / { $total }
settings-ai-models-agent-default = エージェントの既定
settings-ai-models-default-chip = デフォルト
settings-ai-models-loading = エージェントのモデルを読み込み中…
settings-ai-models-empty = エージェントはモデルを報告しませんでした。
settings-ai-models-read-failed = エージェントのモデルを読み込めませんでした:
settings-ai-models-saving = 保存中…
settings-ai-models-saved = 保存しました。
settings-ai-models-save-failed = 保存できませんでした:
settings-ai-models-not-linked = このエージェントにはまだアカウントが接続されていません。上で接続すると、そのモデルがここに表示されます。
settings-ai-models-off-hint = オフにしたモデルはチャットメニューから外れます。そのモデルを選択したままの会話は「オフ」として拒否され、このパネルを示します。
settings-ai-models-preview-title = このエージェントが提供するモデル
settings-ai-models-preview-tip = 上のアカウントを接続すると、これらのモデルのうちどれをチャットメニューに出すか選べます。
settings-ai-models-preview-hint = 今は読み取り専用です。チャットメニューには接続済みエージェントのモデルだけが並びます。上で接続すると、ここにあるモデルが選べるようになります。
settings-ai-use-chat = チャットで使用
settings-ai-use-chat-done = チャットで使用中: 新しい会話はこのエージェントで始まり、エージェントスイッチがオンになります。
settings-ai-use-chat-failed = チャットモデルを設定できませんでした:
settings-ai-use-for-vibe = Vibe に使用
settings-ai-status-linked = 接続済み
settings-ai-status-connecting = 接続中…
settings-ai-status-expired = 期限切れ
settings-ai-status-error = 接続に失敗しました
settings-ai-status-off = 未接続
settings-ai-no-providers = このビルドで利用できる AI アカウントプロバイダーはありません。
settings-ai-unavailable = AI アカウントを利用できません:
settings-ai-none-connected = サブスクリプションアカウントはまだ接続されていません。
settings-ai-connect-starting = サインインを開始しています…
settings-ai-code-message = コード: { $code } — URL を開き、ブラウザでこのコードを入力してください。
settings-ai-pair-code = ペアリングコード: { $code } — General Bots ブラウザー拡張機能 → Free AI Router を開いて入力してください。
settings-ai-code-placeholder = 認証コードを貼り付け
settings-ai-submit-code = コードを送信
settings-ai-no-active-bot = アクティブなボットがありません。先にボットを開いてください。
settings-ai-vibe-assigned = { $provider } を Vibe スロット { $agent } に割り当てました ({ $model })。
settings-ai-desc-claude = エージェントの VM 内で Claude Code CLI を実行します。認証情報は外部に出ません。
settings-ai-desc-chatgpt = ローカル OAuth ループバック経由で ChatGPT プランを使用します。トークンは Vault に保存されます。
settings-ai-desc-codex = Codex CLI のサブスクリプションフロー (設定中)。
settings-ai-desc-antigravity = Antigravity アカウントフロー (設定中)。
settings-ai-desc-free = General Bots ブラウザー拡張機能を通じて無料の AI プロバイダーを使用します。認証情報はブラウザーに保持されます。
settings-ai-desc-generic = AI アカウントのサブスクリプション。
settings-ai-vibe-reasoning = 推論
settings-ai-vibe-agentic = エージェント
settings-ai-vibe-fast = 高速

# semantic i18n key (#2542)
settings-vibe-subtitle = 各 Vibe エージェントタイプに LLM プロバイダーを割り当てます。プロバイダーは統合 → モデルプロバイダー（BYOK）またはクラウドストアで定義されます。

# semantic i18n key (#2542)
settings-agent-llm-providers = エージェント LLM プロバイダー

# semantic i18n key (#2542)
settings-agent-llm-providers-desc = 各エージェントタイプは、このブランチでここに選択されたプロバイダーに実行をルーティングします

# semantic i18n key (#2542)
settings-loading-agent-providers = エージェントプロバイダーを読み込み中…

# semantic i18n key (#2542)
settings-privacy-subtitle = データとプライバシー設定を管理します

# semantic i18n key (#2542)
settings-privacy-preferences = プライバシー設定

# semantic i18n key (#2542)
settings-profile-visibility = プロフィールの公開範囲

# semantic i18n key (#2542)
settings-profile-visibility-desc = プロフィールを閲覧できるユーザー

# semantic i18n key (#2542)
settings-contacts-only = 連絡先のみ

# semantic i18n key (#2542)
settings-online-status = オンライン状態

# semantic i18n key (#2542)
settings-online-status-desc = オンライン時に表示する

# semantic i18n key (#2542)
settings-read-receipts = 既読通知

# semantic i18n key (#2542)
settings-read-receipts-desc = メッセージを読んだことを他のユーザーに知らせる

# semantic i18n key (#2542)
settings-your-data = あなたのデータ

# semantic i18n key (#2542)
settings-export-data = データをエクスポート

# semantic i18n key (#2542)
settings-export-data-desc = すべてのデータをポータブル形式でダウンロード

# semantic i18n key (#2542)
settings-delete-account-title = アカウントと関連するすべてのデータを完全に削除します

# semantic i18n key (#2542)
settings-delete-my-account = アカウントを削除

# semantic i18n key (#2542)
settings-memory-subtitle = 会話をまたいでアシスタントがあなたについて覚えていること

# semantic i18n key (#2542)
settings-remembered-facts = 記憶された事実

# semantic i18n key (#2542)
settings-memory-facts-desc = これらの事実は各メッセージとともに送信され、会話間で回答の一貫性が保たれます。アシスタントに使用してほしくないものは削除してください。

# semantic i18n key (#2542)
settings-memory-all-scopes = すべてのスコープ

# semantic i18n key (#2542)
settings-memory-global-all-bots = グローバル（すべてのボット）

# semantic i18n key (#2542)
settings-memory-bot-specific = ボット固有

# semantic i18n key (#2542)
settings-default-scope = デフォルト

# semantic i18n key (#2542)
settings-manage-memories = 記憶を管理

# semantic i18n key (#2542)
settings-manage-memories-desc = 記憶はアシスタントによって作成されます。ここで編集または削除できます。

# semantic i18n key (#2542)
settings-no-plan-info = このデプロイメントではプラン情報は管理されていません。

# semantic i18n key (#2542)
settings-manage-plan-on-cloud = クラウドでプランを管理

# semantic i18n key (#2542)
settings-add-method = 方法を追加

# semantic i18n key (#2542)
settings-no-payment-method = 登録されている支払い方法はありません。

# semantic i18n key (#2542)
settings-add-method-on-cloud = クラウドで方法を追加

# semantic i18n key (#2542)
settings-no-invoices = このアカウントの請求書はありません。

# semantic i18n key (#2542)
settings-view-invoices-on-cloud = クラウドで請求書を表示

# semantic i18n key (#2542)
settings-skills-placeholder =
    SKILL.md パッケージを貼り付け:
    ---
    name: deploy-check
    description: 公開前にデプロイを確認する
    ---
    1. …
settings-memory-search-placeholder = メモリを検索…
settings-notification-recipient-placeholder = you@example.com

# semantic i18n key (#2542)
settings-profile-placeholder-display-name = 山田 太郎
settings-profile-placeholder-username = yamada
settings-profile-placeholder-email = taro@example.com
settings-profile-placeholder-public-display-name = 表示名
settings-profile-placeholder-public-bio = 公開プロフィールに表示される短い説明...
settings-profile-placeholder-phone = +81 90-0000-0000
settings-profile-placeholder-location = 市区町村、国
settings-profile-placeholder-website = https://example.com

# semantic i18n key (#2542)
settings-placeholder-dns-hostname = mybot.example.com
settings-placeholder-dns-target = 192.168.1.1 または target.domain.com
settings-placeholder-api-key-name = 本番キー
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
weba-submissions-count = 送信: 
weba-submissions-campaign = キャンペーン: 
theme-high-contrast = ハイコントラスト
theme-load-failed-title = テーマは変更されていません
theme-load-failed-body = テーマ「{ $theme }」を読み込めませんでした。以前のテーマを維持しています。
theme-updated = テーマを更新しました

# Shell switching (assistant / windowed suite)
settings-shell-assistant = アシスタントモード
settings-shell-assistant-desc = チャット優先のアシスタントに戻ります。会話はそのままです。
settings-shell-assistant-open = アシスタントを開く

# Settings → Usage & limits (.ftl keys added for the Settings port)
eng-short-local = ローカル
eng-short-free = 無料
eng-short-own-key = 独自キー
eng-short-acp = サブスクリプション
eng-group-local = ローカルモデル
eng-group-free = 無料モデル
eng-group-own-key = 独自キー
eng-group-acp = サブスクリプション
eng-detail-acp = サブスクリプションエージェント
settings-limits = 使用量と制限
lim-title = 使用量と制限
lim-subtitle = 各エンジンが使用できる量。
lim-intro = エンジンの種類ごとに上限が異なります：サブスクリプションの割り当て、キーの使用料、無料サービスの上限、またはこのコンピューターの性能。
lim-engine-types = エンジンタイプ
lim-refresh = 更新
lim-refresh-tip = 今すぐ制限を再読み込み
lim-updated = 更新時刻
lim-refreshing = 更新中…
lim-refresh-fail = 現在更新できませんでした。
lim-loading = 制限を読み込み中…
lim-unavailable = このサーバーは使用量制限を提供しません。
lim-load-fail = 制限を読み込めませんでした：%e
lim-no-data = このエンジンはまだ制限を報告していません。
lim-none-acp = エージェントがプラン割り当てを報告していません。エージェントのアカウントを確認してください。
lim-none-key = プロバイダーはキーの使用料を報告しません。プロバイダーのダッシュボードを確認してください。
lim-none-free = 無料サービスは許可量を設定しますが、報告しません。
lim-none-local = ローカルモデルには使用割り当てがありません。上限はこのコンピューターの性能です。
lim-local-capacity-live = 生成スロット: { $slots }、稼働中: { $active }、待機中: 対話 { $interactive } 件・バックグラウンド { $agent } 件、平均待ち時間: { $wait } ms。
lim-w-5h = 5時間ウィンドウ
lim-w-weekly = 週間上限
lim-w-daily = 日次上限
lim-w-requests = リクエスト
lim-w-tokens = トークン
lim-w-input = 入力トークン
lim-w-output = 出力トークン
lim-w-plan = プラン割り当て
lim-within = 上限内
lim-close = 上限に接近
lim-full = 割り当てを使い切った
lim-left = 残り %n / %t
lim-remaining = 残り %n
lim-limit = 上限 %n
lim-renew = 更新 %s
lim-renews-midnight = 午前0時に更新
lim-renews-today = %s に更新

# #3099 — learned skills (agent-authored badge, review, accept)
settings-skills-unavailable = スキルを利用できません
settings-skills-unavailable-hint = ソースサービスが応答しませんでした。
settings-skills-load-failed = スキルを読み込めませんでした: { $error }
settings-skills-empty = スキルはインストールされていません
settings-skills-empty-hint = 上に SKILL.md パッケージを貼り付けると、このボットに再利用できる手順を教えられます。
settings-skills-count = インストール済みスキル { $installed } 件、実行から学習したスキル { $learned } 件
settings-skills-paste-first = まず SKILL.md ドキュメントを貼り付けてください
settings-skills-importing = インポート中…
settings-skills-imported = { $name } をインポートしました
settings-skills-import-failed = インポートに失敗しました: { $error }
settings-skill-agent-authored = エージェント作成
settings-skill-run = 実行 { $run } から学習
settings-skill-version = バージョン { $version }
settings-skill-review = レビュー
settings-skill-review-title = 学習したスキルのレビュー
settings-skill-draft = 学習したスキルのドキュメント
settings-skill-diff-summary = 追加 { $added } 行、削除 { $removed } 行
settings-skill-diff-truncated = … ほか { $count } 行
settings-skill-accept = 変更を承認
settings-skill-accepted = { $name } をバージョン { $version } として承認しました
settings-skill-accept-failed = レビューを承認できませんでした: { $error }
settings-skill-enabled = 有効
settings-skill-disabled = 無効
settings-skill-enable = 有効にする
settings-skill-disable = 無効にする
settings-skill-remove = 削除
settings-skill-delete = 削除
settings-skill-remove-confirm = スキル { $name } を削除しますか？元に戻せません。
settings-skill-confirm-title = 確認
settings-skill-removed = スキル { $name } を削除しました
settings-skill-remove-failed = スキルの削除に失敗しました: { $error }
settings-skill-update-failed = スキルの更新に失敗しました: { $error }
settings-skill-close = 閉じる

# Local inference engine card (#3087) — install, verify and reinstall the
# engine that runs on-device models, ported from the gblite shell.
settings-engine-title = ローカルエンジン
settings-engine-checking = 確認中…
settings-engine-loading = ローカルエンジンを確認しています…
settings-engine-state-not-installed = 未インストール
settings-engine-state-installing = インストール中
settings-engine-state-updating = 更新中
settings-engine-state-running = 実行中
settings-engine-state-stopped = インストール済み・停止中
settings-engine-state-damaged = ファイル変更あり
settings-engine-state-update = 更新あり
settings-engine-state-stalled = 進行停止
settings-engine-state-failed = インストール失敗
settings-engine-needed = このコンピューターでモデルを実行するために必要です。約 { $size } を { $host } からダウンロードします。
settings-engine-install = ローカルエンジンをインストール
settings-engine-reinstall = ローカルエンジンを再インストール
settings-engine-update = ローカルエンジンを更新
settings-engine-verify = ファイルを確認
settings-engine-verifying = エンジンのファイルを確認しています…
settings-engine-verified = エンジンのファイルはインストール時と一致しています。
settings-engine-verified-recorded = エンジンのファイルを今後の検証の基準として記録しました。
settings-engine-build = エンジンのバージョン: { $build }
settings-engine-update-hint = 新しいバージョンのエンジンがあります（{ $build }）。新しいモデルはこれでのみ開けます。約 { $size } を { $host } からダウンロードします。
settings-engine-damaged-hint = インストール後にエンジンのファイルが変更されました。ローカルモデルを使うには再インストールしてください。
settings-engine-progress = { $stage } · { $elapsed }
settings-engine-stalled-hint = { $elapsed } 経ってもインストールが終わりません。バックグラウンドで続いている可能性があります。ページを再読み込みして確認してください。
settings-engine-started = インストールを開始しました。このページを離れても続行されます。
settings-engine-blocked-running = インストールはすでに実行中です。完了までお待ちください。
settings-engine-blocked-disk = ディスクの空き容量が不足しています。少なくとも 500 MB 必要です。
settings-engine-blocked = インストールを開始できません: { $reason }
settings-engine-start-failed = インストールを開始できませんでした（{ $code }）。
settings-engine-confirm = 約 { $size } を { $host } からダウンロードしてローカルエンジンをインストールしますか？ このコンピューターのモデルはこれがないと動作しません。
settings-engine-confirm-update = 約 { $size } を { $host } からダウンロードしてローカルエンジンを置き換えますか？ 使用中のモデルは交換中に停止します。新しいエンジンが失敗した場合は、以前のものが復元されます。
settings-engine-confirm-title = ローカルエンジン
settings-engine-fail-in-use = 交換のために使用中のエンジンを停止できませんでした。ローカルモデルを使用している他のプログラムを閉じて、もう一度お試しください。
settings-engine-fail-download = 新しいエンジンのダウンロードに失敗しました。以前のエンジンはインストールされたままです。
settings-engine-fail-new = 新しいエンジンで使用中のモデルを開始できませんでした。以前のエンジンを復元しました。
settings-engine-fail-install = ローカルエンジンをインストールできませんでした。インターネット接続を確認して、もう一度お試しください。
settings-engine-fail-integrity = インストール後にエンジンのファイルが変更されたため、開始しませんでした。ローカルエンジンを再インストールしてください。
settings-engine-fail-generic = エンジンのインストールに失敗しました。
settings-engine-fail-reason = 最後の試行: { $reason }
settings-engine-fail-not-installed = ローカルエンジンはまだインストールされていません。
settings-engine-fail-already = ローカルエンジンはすでにインストールされています。
settings-engine-load-failed = ローカルエンジンの状態を読み取れません: { $error }
settings-engine-stage-stopping = 使用中のエンジンを停止しています…
settings-engine-stage-downloading = エンジンをダウンロードしてインストールしています…
settings-engine-stage-starting = 新しいエンジンでモデルを開始しています…
settings-engine-stopped-hint = インストール済み。このコンピューターでモデルを選ぶと起動します。
settings-engine-running-hint = エンジンは実行中です。

# Starting the chosen local model from the engine card (#3087) — the
# failure sentence names the code a refused start answers with.
settings-engine-start = ローカルモデルを起動
settings-engine-start-again = ローカルモデルを再起動
settings-engine-starting = ローカルモデルを起動しています…
settings-engine-start-ok = ローカルモデルは実行中です。
settings-engine-model-failed = ローカルモデルを起動できませんでした。
settings-engine-start-too-old = エンジンがこのモデルより古いため起動できません。ローカルエンジンを更新してから再起動してください。
settings-engine-start-memory = このモデルに必要な空きメモリが足りません。このページでより小さいモデルを選んでください。
settings-engine-start-missing = このコンピューターにモデルファイルがありません。もう一度ダウンロードしてから起動してください。
settings-engine-start-no-model = 先にこのコンピューターのモデルを選んでから、もう一度起動してください。
settings-engine-loaded = 読み込み済みモデル: { $model }
settings-oda-activated = { $model } はこのコンピューターのモデルで、実行中です。
settings-oda-activated-restart = { $model } はこのコンピューターのモデルです。使用するにはアプリを再起動してください。
settings-oda-activate-failed = モデルを有効にできませんでした。{ $reason }
settings-oda-confirm-switch = このコンピューターのモデルを切り替えますか？エンジンは新しいモデルで再起動します。
settings-sandbox-backends = 利用可能なコマンドバックエンド
settings-sandbox-saving = セッションのバックエンドを保存中…

# #3246 — Vibe limits: the branch policy record (cap / run timeout / price)
# and the per-project run limits the Settings → Vibe panel edits.
settings-vibe-limits-title = Vibe の上限
settings-vibe-limits-desc = ブランチが保持できるプロジェクト数、1 回の実行時間、価格表にないモデルの価格です。環境変数ではなくブランチのレコードに保存されます。
settings-vibe-limits-cap = 種類ごとのプロジェクト数
settings-vibe-limits-cap-desc = このブランチが同じ種類で保持できるプロジェクト数。
settings-vibe-limits-timeout = 実行タイムアウト（秒）
settings-vibe-limits-timeout-desc = 1 回のエージェント実行の厳格な上限。
settings-vibe-limits-price = 100 万トークンあたりの価格
settings-vibe-limits-price-desc = 価格表にないモデルに使われます。
settings-vibe-limits-range-cap = 1〜100
settings-vibe-limits-range-timeout = 30〜86400 秒（24 時間）
settings-vibe-limits-range-price = 0 以上
settings-vibe-limits-ceiling = 許可範囲: { $range }
settings-vibe-limits-number = { $field } に数値を入力してください。
settings-vibe-limits-out-of-range = { $field } は { $range } である必要があります。
settings-vibe-limits-save = ブランチの上限を保存
settings-vibe-limits-saving = 保存中…
settings-vibe-limits-saved = ブランチの上限を保存しました。
settings-vibe-limits-save-fail = 上限を保存できませんでした: { $error }
settings-vibe-limits-admin-only = ブランチの上限を変更できるのは組織の管理者だけです。
settings-vibe-limits-forbidden = この上限を表示または変更する権限がありません。
settings-vibe-limits-loading = Vibe の上限を読み込み中…
settings-vibe-limits-load-fail = Vibe の上限を読み込めませんでした: { $error }
settings-vibe-limits-no-branch = Vibe プロジェクトがまだないため、ブランチの上限はコードの既定値を表示しています。編集するにはプロジェクトを作成してください。
settings-vibe-limits-project-title = プロジェクトの上限
settings-vibe-limits-project-desc = プロジェクトごとの実行時間と価格の上書き。プロジェクト数の上限はブランチに属します。
settings-vibe-limits-project = プロジェクト
settings-vibe-limits-project-none = プロジェクトはまだありません
settings-vibe-limits-project-save = プロジェクトの上限を保存
settings-vibe-limits-project-saved = プロジェクトの上限を保存しました。

# Assistant › Account and password surface (#3293).
# The assistant settings pages paint Portuguese/English text; the shell maps
# the English value back to one of these keys (A.settingsKeyFor, in
# botui/ui/suite/assistant/modules/01_state.js) so the surface reads in all
# ten locales. Keep the English value identical to the string in
# 09d_settings_profile.js: the index matches by exact text.
settings-account-title = アカウント
settings-account-subtitle = アシスタントを使っているのは誰ですか。
settings-account-appearance = チャットでの表示
settings-account-name-placeholder = 何と呼ばれたいですか
settings-account-avatar-colour = アバターの色
settings-account-preview = プレビュー
settings-account-preview-message = この手紙を3つの要点にまとめてください。
settings-account-name = 名前
settings-account-email = メール
settings-account-access = アクセス
settings-account-created = このコンピューターの初回起動時に作成
settings-account-save-fail = プロフィールを保存できませんでした。
settings-account-role-user = ユーザー
settings-account-swatch-graphite = グラファイト
settings-account-swatch-accent = アクセント
settings-password-change = パスワードを変更
settings-password-current = 現在のパスワード
settings-password-new = 新しいパスワード
settings-password-confirm = 新しいパスワードを確認
settings-password-hint = 8文字以上で、大文字・小文字・数字・記号を含めてください。他のセッションはサインアウトされます。
settings-password-show = パスワードを表示
settings-password-changed = パスワードを変更しました。次回のサインインには新しいパスワードを使用してください。
settings-password-changed-mailboxes = ログインと { $count } 件のメールボックスのパスワードを更新しました。
settings-password-error-too-short = 新しいパスワードは8文字以上必要です。
settings-password-error-too-long = 新しいパスワードは最大128文字です。
settings-password-error-needs-lowercase = 新しいパスワードには小文字が必要です。
settings-password-error-needs-uppercase = 新しいパスワードには大文字が必要です。
settings-password-error-needs-digit = 新しいパスワードには数字が必要です。
settings-password-error-needs-symbol = 新しいパスワードには記号（! や # など）が必要です。
settings-password-error-unchanged = 新しいパスワードは現在のものと違う必要があります。
settings-password-error-current-wrong = 現在のパスワードが正しくありません。
settings-password-error-refused = ディレクトリがこのパスワードを拒否しました。別のものを選んでください。
settings-password-error-directory-unavailable = パスワードサービスが現在利用できません。しばらくしてから再度お試しください。
settings-password-error-not-saved = 新しいパスワードを保存できませんでした。
settings-password-error-mismatch = 新しいパスワードと確認用の入力が一致しません。
settings-password-error-generic = パスワードを変更できませんでした。もう一度お試しください。

# #3363 — suite audit: explicit empty/denied/unavailable states and mobile recovery.
settings-profile-saved = プロフィールを更新しました

# Hardcoded UI strings moved to the catalogue (#i18n gate)
settings-theme-default = default
error-save-failed = 変更を保存できませんでした。
settings-ai-pair-qr-alt = ペアリング QR コード
settings-ai-pair-open = ペアリングページを開く
settings-ai-pair-expires = コードの有効期限はあと { $minutes } 分です。
settings-pair-device-title = デバイスをペアリング
settings-pair-device-desc = QR コードまたは短いコードを生成して、パスワードを入力せずに別のデバイスへサインインします。
settings-pair-device-action-title = 別のデバイスでサインイン
settings-pair-device-action-desc = そのデバイスでログインページを開き、QR コードをスキャンするか下のコードを入力してください。
settings-pair-device-start = コードを生成
settings-pair-device-regenerate = 新しいコードを生成
settings-pair-device-code-label = ペアリングコード
settings-pair-device-open = ペアリングページを開く
settings-pair-device-expires = コードの有効期限はあと { $minutes } 分です。
settings-pair-device-expired = このコードは期限切れです。新しいコードを生成してください。
settings-pair-device-inactive = このコードは無効になりました。もう一方のデバイスを確認してください。
settings-pair-device-claimed = デバイスをペアリングしました。もう一方のデバイスはサインイン済みです。
settings-pair-device-error = ペアリングコードを生成できませんでした: { $error }
settings-pair-device-unavailable = 現在ペアリングを利用できません。
settings-pair-device-qr-alt = デバイスをペアリングする QR コード
settings-pair-device-cancel = 要求をキャンセル
settings-pair-device-approved = 要求が承認されました。もう一方のデバイスを待っています。
settings-pair-device-denied = ペアリング要求が拒否されました。
settings-pair-device-cancelled = ペアリング要求がキャンセルされました。
settings-pair-device-request-device = 要求元デバイス: { $device }
settings-pair-device-purpose = 目的: { $purpose }

# Settings MVP: app permissions, directory policy, account preferences (#4773)
settings-app-permissions-title = アプリの権限
settings-app-permissions-subtitle = アシスタントが再確認なしで操作できるアプリです。権限を取り消すと、次回は承認が必要になります。
settings-app-permissions-list-title = 付与された権限
settings-app-permissions-hint = 取り消すと保存済みの権限が削除され、次の操作で再び同意を求めます。
settings-app-permissions-loading = アプリの権限を読み込み中…
settings-app-permissions-scope-always = 常に
settings-app-permissions-scope-run = この実行
settings-app-permissions-scope-workspace = このワークスペース
settings-app-permissions-scope-conversation = この会話
settings-app-permissions-revoked-status = 取り消し済み
settings-app-permissions-active = 有効
settings-app-permissions-expired = 期限切れ
settings-app-permissions-no-expiry = 期限なし
settings-app-permissions-expires = 有効期限 {date}
settings-app-permissions-empty = アカウントに保存されたアプリの権限はありません。
settings-app-permissions-scope = 範囲
settings-app-permissions-revoke = 取り消す
settings-app-permissions-denied = アプリの権限を表示する権限がありません。
settings-app-permissions-sign-in = アプリの権限を管理するには再度サインインしてください。
settings-app-permissions-error = アプリの権限は現在利用できません。もう一度お試しください。
settings-app-permissions-revoking = 権限を取り消し中…
settings-app-permissions-revoked = 権限を取り消しました。次の操作で再び同意を求めます。
settings-app-permissions-not-found = その権限はすでに削除されています。
settings-app-permissions-revoke-failed = 権限を取り消せませんでした。もう一度お試しください。
settings-directory-policy-title = ディレクトリポリシー
settings-directory-policy-subtitle = ID ディレクトリが適用するパスワード規則と現在有効な MFA ポリシーです。
settings-directory-policy-open-directory = ディレクトリコンソールを開く
settings-directory-policy-password-title = パスワードポリシー
settings-directory-policy-password-desc = 保存するとこれらの規則が ID ディレクトリに送信され、次回パスワードを設定するときに使用されます。
settings-directory-policy-min-length = 最小文字数
settings-directory-policy-max-length = 最大文字数
settings-directory-policy-require-lowercase = 小文字を必須にする
settings-directory-policy-require-uppercase = 大文字を必須にする
settings-directory-policy-require-digit = 数字を必須にする
settings-directory-policy-require-symbol = 記号を必須にする
settings-directory-policy-max-length-note = ディレクトリには最大文字数の項目がないため、パスワード設定時に General Bots が最大値を適用します。
settings-directory-policy-save = パスワードポリシーを保存
settings-directory-policy-mfa-title = 多要素認証
settings-directory-policy-mfa-desc = ディレクトリのログインポリシーから読み取った有効な MFA ポリシーです。
settings-directory-policy-loading = ディレクトリポリシーを読み込み中…
settings-directory-policy-mfa-note = MFA は意図的にここでは読み取り専用です。アカウントが要素を登録する前に強制するとロックアウトされる可能性があります。ディレクトリコンソールで変更してください。
settings-directory-policy-unavailable = ディレクトリの MFA ポリシーは利用できません。
settings-directory-policy-yes = はい
settings-directory-policy-no = いいえ
settings-directory-policy-unknown = 不明
settings-directory-policy-mfa-force = MFA 必須
settings-directory-policy-mfa-second = 第2要素
settings-directory-policy-mfa-multi = 複数要素
settings-directory-policy-source-directory = ディレクトリポリシー
settings-directory-policy-source-local = ローカル既定値（ディレクトリ利用不可）
settings-directory-policy-source-unavailable = 利用不可
settings-directory-policy-denied = ディレクトリポリシーには管理者アクセスが必要です。
settings-directory-policy-sign-in = ディレクトリポリシーを表示するには再度サインインしてください。
settings-directory-policy-load-failed = ディレクトリポリシーを読み込めませんでした。
settings-directory-policy-invalid-min = 最小文字数は 8 以上にしてください。
settings-directory-policy-invalid-max = 最大文字数は最小文字数以上 128 以下にしてください。
settings-directory-policy-invalid-classes = 少なくとも 1 つの文字種を必須にしてください。
settings-directory-policy-saving = パスワードポリシーを保存中…
settings-directory-policy-saved = パスワードポリシーを保存しました。
settings-directory-policy-invalid = ディレクトリがこれらの規則を拒否しました。値を確認して再試行してください。
settings-directory-policy-save-failed = パスワードポリシーを保存できませんでした。もう一度お試しください。
settings-preferences-saved = アカウントに保存しました。
settings-preferences-save-failed = 設定を保存できませんでした。もう一度お試しください。
settings-preferences-load-failed = 保存済みの設定を読み込めませんでした。このブラウザの選択が保持されます。

# #4638 — paired device revocation in Settings → Security.
settings-pair-device-list-title = ペアリング済みデバイス
settings-pair-device-list-empty = ペアリング済みデバイスはありません。
settings-pair-device-unknown = 不明なデバイス
settings-pair-device-purpose-login = ブラウザーでのサインイン
settings-pair-device-purpose-free-ai = 無料 AI ルーター
settings-pair-device-last-seen = 最終確認: { $time }
settings-pair-device-revoke = 取り消す
settings-pair-device-revoked = デバイスを取り消しました。
settings-pair-device-load-failed = ペアリング済みデバイスを読み込めませんでした。
