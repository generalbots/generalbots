# Transactional email text (#2094). Subject and body only; MIME and envelope stay untouched.

email-greeting = { $name } 様
email-signoff = どうぞよろしくお願いいたします。
email-team = General Bots チーム
email-welcome-subject = General Bots Cloud へようこそ — { $plan } プラン
email-welcome-body = General Bots Cloud へようこそ!{ $plan } プランが有効になりました。{ $url } でボットの作成とワークスペースの管理を開始できます。
email-invoice-subject = 請求書 #{ $invoice } — General Bots Cloud
email-invoice-body = 新しい請求書が作成されました。請求書: { $invoice }。金額: { $amount } { $currency }。詳細は { $url } でご確認ください。
email-payment-success-subject = お支払いが確認されました — General Bots Cloud
email-payment-success-body = { $amount } { $currency } のお支払いが確認されました。プラン: { $plan }。ご登録ありがとうございます。
email-subscription-activated-subject = サブスクリプションが有効になりました — General Bots Cloud
email-subscription-activated-body = { $plan } のサブスクリプションが有効になりました。{ $url } で管理できます。
email-recurring-charge-subject = 定期請求 — 請求書 #{ $invoice }
email-recurring-charge-body = 定期サブスクリプションの請求が行われました。請求書: { $invoice }。金額: { $amount } { $currency }。詳細は { $url } でご確認ください。
email-payment-failed-subject = お支払いに失敗しました — 対応が必要です
email-payment-failed-body = { $amount } { $currency } のお支払いに失敗しました。請求書: { $invoice }。{ $url } でお支払い方法を更新してください。
email-subscription-cancelled-subject = サブスクリプションが解約されました — General Bots Cloud
email-subscription-cancelled-body = { $plan } のサブスクリプションが解約されました。再開する場合は { $url } にアクセスしてください。
email-grace-warning-subject = お支払いの遅延 — サービス停止の予告
email-grace-warning-body = お支払いが遅延しています。{ $days } 日後にサービスが停止されます。至急 { $url } でお支払い方法を更新してください。
email-invitation-subject = { $org } への招待
email-invitation-body = { $org } への参加に招待されました。{ $url } で招待を承認してください。この招待は { $expires } に失効します。
email-quota-limit-reached = { $metric } のクォータ上限に達しました。
email-quota-threshold = { $metric } のクォータの { $current }% を使用しました(しきい値: { $threshold }%)。
email-metric-messages = メッセージ
email-metric-storage = ストレージ
email-metric-api-calls = API 呼び出し
email-metric-bots = ボット
email-metric-users = ユーザー
email-metric-kb-documents = ナレッジベースのドキュメント
email-metric-apps = アプリ
email-metric-emails-per-day = 1 日あたりのメール
email-metric-builds-per-day = 1 日あたりのビルド
email-metric-uploads-per-hour = 1 時間あたりのアップロード

# Sharing and mention notifications (#2094)
email-share-subject = { $sender } が「{ $file }」をあなたと共有しました
email-share-download = { $file } をダウンロード
email-share-link-expires = このリンクは { $date } に失効します。いつでも無効にできます。
email-share-link-no-expiry = このリンクは失効しません。いつでも無効にできます。
email-mention-subject = { $author } がコメントであなたをメンションしました
email-mention-body = { $author } が { $resource_type } ({ $resource_id }) であなたをメンションしました。「{ $preview }」アプリを開いて確認し、返信してください。

# semantic i18n key (#2542)
mail-new-message = 新規メッセージ

# semantic i18n key (#2542)
mail-cc-bcc = Cc/Bcc

# semantic i18n key (#2542)
mail-subject-label = 件名:

# semantic i18n key (#2542)
mail-track-opens = 開封を追跡

# semantic i18n key (#2542)
mail-request-read-receipt = 開封確認を要求

# semantic i18n key (#2542)
mail-priority-normal = 通常の優先度

# semantic i18n key (#2542)
mail-priority-high = 高優先度

# semantic i18n key (#2542)
mail-priority-low = 低優先度

# semantic i18n key (#2542)
mail-dialog-templates-title = メールテンプレート

# semantic i18n key (#2542)
mail-dialog-new-template = + 新しいテンプレート

# semantic i18n key (#2542)
mail-dialog-signatures-title = メール署名

# semantic i18n key (#2542)
mail-dialog-new-signature = + 新しい署名

# semantic i18n key (#2542)
mail-dialog-rules-title = メールルール

# semantic i18n key (#2542)
mail-dialog-new-rule = + 新しいルール

# semantic i18n key (#2542)
mail-dialog-automatic-replies-title = 自動返信

# semantic i18n key (#2542)
mail-dialog-send-automatic-replies = 自動返信を送信する

# semantic i18n key (#2542)
mail-dialog-start-date = 開始日

# semantic i18n key (#2542)
mail-dialog-end-date = 終了日

# semantic i18n key (#2542)
mail-autoreply-error-date-invalid = 有効な開始日時と終了日時を入力してください。

# semantic i18n key (#2542)
mail-autoreply-error-end-before-start = 終了日時は開始日時より後にしてください。

# semantic i18n key (#2542)
mail-autoreply-error-body = 受信者に届く返信を入力してください。

# semantic i18n key (#2542)
mail-autoreply-saving = 保存中…

# semantic i18n key (#2542)
mail-autoreply-saved = 自動返信の設定を保存しました。

# semantic i18n key (#2542)
mail-autoreply-save-failed = 自動返信を保存できませんでした。もう一度お試しください。

# semantic i18n key (#2542)
mail-dialog-reply-only-org = 組織内のユーザーにのみ送信する

# semantic i18n key (#2542)
mail-dialog-add-account-title = メールアカウントを追加

# semantic i18n key (#2542)
mail-dialog-account-name = アカウント名

# semantic i18n key (#2542)
mail-dialog-imap-server = IMAP サーバー

# semantic i18n key (#2542)
mail-dialog-imap-port = IMAP ポート

# semantic i18n key (#2542)
mail-dialog-smtp-server = SMTP サーバー

# semantic i18n key (#2542)
mail-dialog-smtp-port = SMTP ポート

# semantic i18n key (#2542)
mail-dialog-use-ssl-tls = SSL/TLS を使用する

# semantic i18n key (#2542)
mail-dialog-add-account-action = アカウントを追加

# semantic i18n key (#2542)
mail-dialog-schedule-send-title = 送信を予約

# semantic i18n key (#2542)
mail-dialog-schedule-action = 予約

# semantic i18n key (#2542)
mail-manage-labels-title = ラベルを管理

# semantic i18n key (#2542)
mail-label-name = ラベル名

# semantic i18n key (#2542)
mail-label-color = 色

# semantic i18n key (#2542)
mail-new-signature-title = 新しいメール署名

# semantic i18n key (#2542)
mail-signature-name = 署名名

# semantic i18n key (#2542)
mail-html-content = HTML コンテンツ

# semantic i18n key (#2542)
mail-new-rule-title = 新しいメールルール

# semantic i18n key (#2542)
mail-rule-name = ルール名

# semantic i18n key (#2542)
mail-condition-sender-contains = 条件（送信者に含む）

# semantic i18n key (#2542)
mail-action-star = スターを付ける

# semantic i18n key (#2542)
mail-new-template-title = 新しいメールテンプレート

# semantic i18n key (#2542)
mail-template-name = テンプレート名

# semantic i18n key (#2542)
mail-body-html = 本文 HTML

# semantic i18n key (#2542)
mail-placeholder-label-name = 例: 仕事
mail-placeholder-signature-name = 例: ビジネス署名
mail-placeholder-signature-content = よろしくお願いいたします。<br><b>お名前</b>

# semantic i18n key (#2542)
mail-placeholder-rule-name = 例: ニュースレターをアーカイブ
mail-placeholder-rule-condition = 例: newsletter
mail-placeholder-template-name = 例: ウェルカムメール
mail-placeholder-template-subject = 標準のウェルカム件名
mail-placeholder-template-body = こんにちは {{name}} さん、プラットフォームへようこそ！
mail-placeholder-autoreply-subject = 返信件名
mail-placeholder-autoreply-message = 自動返信メッセージ...

# semantic i18n key (#2542)
mail-placeholder-search-emails = メールを検索...
mail-placeholder-recipients = 宛先
mail-placeholder-carbon-copy = CC
mail-placeholder-blind-carbon-copy = BCC
mail-placeholder-subject = 件名
mail-placeholder-compose-message = メッセージを入力...
mail-placeholder-account-name = 仕事、個人など

# semantic i18n key (#2542)
mail-placeholder-imap-server = imap.example.com
mail-placeholder-smtp-server = smtp.example.com
mail-placeholder-username-or-email = ユーザー名またはメールアドレス
mail-placeholder-password = ••••••••

# -----------------------------------------------------------------------------
# #2328 — loading / empty / error state copy
# -----------------------------------------------------------------------------
mail-state-empty-title = このフォルダは空です
mail-state-empty-desc = 新しいメッセージはここに届きます。会話を始めたいときは自分で書くこともできます。
mail-state-empty-action = メッセージを書く
mail-state-loading = メールを読み込み中…
mail-templates-empty-title = まだテンプレートがありません
mail-templates-empty-desc = テンプレートはよく送る件名と本文を保存し、入力し直す手間をなくします。
mail-templates-empty-action = テンプレートを作成
mail-signatures-empty-title = まだ署名がありません
mail-signatures-empty-desc = 署名は送信するメッセージに付きます。名前、役職、連絡先を一度だけ登録してください。
mail-signatures-empty-action = 署名を作成
mail-rules-empty-title = まだルールがありません
mail-rules-empty-desc = ルールは受信メールを自動で整理・スター付け・削除します。たとえば特定の差出人すべてです。
mail-rules-empty-action = ルールを作成
mail-rules-error-title = ルールを読み込めませんでした
mail-rules-error-desc = ルール一覧を読み込めませんでした。接続を確認して、もう一度お試しください。
mail-rule-updating = 更新中…
mail-rule-enabled = ルールを有効にしました
mail-rule-disabled = ルールを無効にしました
mail-rule-update-failed = ルールを更新できませんでした。もう一度お試しください。

mail-rule-name-required = ルールに名前を付けてください。
mail-rule-sender-required = 送信者アドレスの一部を入力してください（例: @company.com）。
mail-rule-scope-hint = 新しく届くメールのみを確認します。受信箱に既にあるメールは変更されません。
mail-rule-effect = 一致する新着メールは次のように処理されます: { $action }。
mail-rule-created = ルール「{ $name }」を作成しました
mail-rule-create-failed = ルールを作成できませんでした。もう一度お試しください。

mail-recipient-suggestions = Recipient suggestions

# Compose attachment action (#3100)
mail-remove-attachment = 添付ファイルを削除

# Message list marker for a message that carries parts (#3075)
mail-has-attachment = 添付ファイルあり

# Chat SEND MAIL configuration and delivery notices (#3083)
mail-send-not-configured = メール送信が設定されていません: { $keys } が不足しています。設定 › メールでメールボックスの設定を追加してください。
mail-send-no-mailbox = メールアカウントが接続されていません: 設定 › メールでご自身のアカウントを追加すると、共有ボットリレーではなくご自身のアドレスから送信されます。
mail-send-mailbox-credential = メールボックス { $account } には使用できる認証情報がありません: 設定 › メールで再接続してください。
mail-send-delivery-failed = メールを配信できませんでした: メールサーバーが受け付けませんでした。管理者がサーバーログを確認できます。
mail-send-disabled = このビルドではメール送信を利用できません（メール機能が有効になっていません）。

# Mailbox sync failure banner in the message list (#3206)
mail-sync-banner-title = メールボックスを同期できませんでした
mail-sync-banner-last-sync = 最後に同期できた日時:
mail-sync-banner-never = なし
mail-sync-banner-retry = 再試行
mail-sync-banner-stale = 最後にダウンロードしたメッセージを表示しています。

# Plain reason shown instead of the server's raw error text (#3230)
# The raw text stays in user_email_accounts.last_error and the log.
mail-sync-reason-auth = メールサーバーがユーザー名またはパスワードを拒否しました。
mail-sync-reason-connect = メールサーバーに接続できませんでした。
mail-sync-reason-unknown = メールボックスを同期できませんでした。アカウント設定を確認してください。
mail-sync-badge-error = 同期エラー

mail-send-sent = メールを送信しました: { $id }

# Conversation view (#3232): one row per thread.
mail-thread-message-count = { $count } 件のメッセージ
mail-thread-unread-count = 未読 { $count } 件
mail-thread-senders-more = 他 { $count } 人
mail-thread-show-quoted = 引用テキストを表示
mail-thread-empty = このスレッドにメッセージはありません
mail-thread-mark-read = 既読にする
mail-thread-mark-unread = 未読にする
mail-thread-star = スターを付ける
mail-thread-unstar = スターを外す
mail-thread-starred = スター付き
mail-thread-archive = アーカイブ
mail-thread-actions = スレッドの操作
mail-thread-signin-required = このスレッドを変更するにはサインインしてください
mail-thread-action-failed = スレッドを更新できませんでした
mail-conversation-empty = スレッドはまだありません
mail-list-error-title = メールを読み込めませんでした
mail-list-error-desc = エラーが発生しました。後でもう一度お試しください。
mail-thread-refresh = スレッドを更新

# #3298 — 待機中のメッセージは待ち時間と次回の再試行を示します。
mail-queue-title = 送信トレイ — 送信待ち
mail-queue-to = { $recipients } 宛
mail-queue-waiting = 待機 { $age } · 次回 { $wait } 後
mail-queue-waiting-due = 待機 { $age } · まもなく再試行
mail-queue-attempts-none = まだ試行していません
mail-queue-attempts-one = 1 回失敗
mail-queue-attempts-many = { $count } 回失敗
mail-queue-dead = 未送信 — ログを確認してください
mail-queue-dead-count = { $count } 件が未送信です — ログを確認してください
mail-queue-duration-seconds = { $count } 秒
mail-queue-duration-minutes = { $count } 分
mail-queue-duration-hours = { $count } 時間
mail-queue-duration-days = { $count } 日

# #3370/#3371 share notifications
email-share-invite-subject = { $sender } がアイテムをあなたと共有しました
email-share-invite-body = { $sender } が General Bots の共有アイテムへの { $role } アクセスを付与しました。
email-share-invite-open = General Bots で開く

# #3487 — shared Send email action: Mail compose draft from an app record
mail-record-subject = { $label } について
mail-record-context = { $label } に関して
mail-record-draft-ready = Mail に下書きを用意しました。確認してから送信してください。まだ送信されていません。
mail-record-draft-waiting = 別の下書きが開いています。完了または破棄してから、もう一度「メールを送信」を選んでください。
mail-record-draft-denied = メールを送信する権限がありません。
mail-record-no-recipient = このレコードにはメールアドレスがありません。

# #3483 / #3484 — recipient chips, drafts and the signature designer
mail-recipient-source-xrm = 連絡先
mail-recipient-source-recent = 最近
mail-recipient-source-directory = ディレクトリ
mail-recipient-scope = { $account } の候補
mail-recipient-invalid = { $address } は有効なメールアドレスではありません。
mail-recipient-domain-unknown = { $address } は完全なメールアドレスではなく、組織のドメインが設定されていません。
mail-recipient-duplicate = { $address } はすでに宛先です。
mail-recipient-count = { $count } 件の宛先を選択中
mail-recipient-added = { $count } 件のアドレスを追加しました
mail-recipient-pasted = { $count } 件のアドレスを貼り付けました
mail-recipient-removed = { $address } を削除しました
mail-recipient-moved = { $address } を { $field } に移動しました。
mail-recipient-move = 宛先を移動
mail-recipient-move-to = 移動先
mail-recipient-move-heading = { $address } の移動先…
mail-recipient-remove = { $address } を削除
mail-recipient-required = 宛先を1件以上追加してください。
mail-recipient-fix-invalid = 送信前に強調されたアドレスを修正してください: { $address }
mail-compose-minimize = 最小化
mail-attachment-inline = 本文内
mail-attachment-unreadable = { $name } を読み取れませんでした。メッセージは送信されていません。この添付ファイルを削除するか、ファイルを選び直してください。
mail-attachment-unreadable-generic = 添付ファイルを読み取れませんでした。メッセージは送信されていません。添付ファイルを削除するか、ファイルを選び直してください。
mail-schedule-date-required = 日時を選択してください
mail-schedule-datetime-invalid = 有効な日時を選択してください
mail-schedule-future-required = 未来の日時を選択してください
mail-schedule-unavailable = 予約送信は利用できません。メッセージは下書きに残ります。
mail-schedule-created = { $when } に予約しました
mail-draft-kept = 下書きをこの端末に保存しました
mail-draft-restored = 下書きを復元しました

mail-compose-discard-title = この下書きを破棄しますか？
mail-compose-discard-message = 編集画面を閉じ、未送信の宛先、件名、本文、添付ファイルを削除します。この端末に保存されたコピーも削除されます。
mail-compose-discard-confirm = 下書きを破棄
mail-compose-discard-cancel = 編集を続ける
mail-draft-unsent = 未送信の下書きがあります。
mail-draft-restore-action = 下書きを復元
mail-draft-replace-title = 作成中の返信を置き換えますか？
mail-draft-replace-message = 「{ $subject }」を復元しますか？この画面の宛先、件名、本文が置き換わります。書き続けると返信は保持されます。
mail-draft-replace-confirm = 下書きで置き換える
mail-draft-replace-cancel = 返信の作成を続ける
mail-draft-attachment-missing = { $name } を再添付してください: 大きすぎて保存できませんでした。
mail-draft-local-failed = 下書きはこのウィンドウにのみ残ります: ブラウザの保存領域がいっぱいです。
mail-signature-editor-title = 署名デザイナー
mail-signature-content = 内容
mail-signature-layout = レイアウト
mail-signature-layout-stacked = 縦並び
mail-signature-layout-inline = 横並び
mail-signature-display-name = 表示名
mail-signature-role = 役職
mail-signature-email = メール
mail-signature-phone = 電話
mail-signature-links = リンク
mail-signature-add-link = リンクを追加
mail-signature-link-label = リンク名
mail-signature-link-url = リンク先
mail-signature-link-placeholder = https://
mail-signature-remove-link = リンクを削除
mail-signature-logo = ロゴ (SVG)
mail-signature-logo-alt = ロゴの説明
mail-signature-remove-logo = ロゴを削除
mail-signature-scope = 使用と外観
mail-signature-accent = アクセント色
mail-signature-background = 背景色
mail-signature-accounts = 使用するアカウント
mail-signature-use-new = 新規メッセージ
mail-signature-use-replies = 返信
mail-signature-preview-desktop = デスクトップ
mail-signature-preview-narrow = 狭幅
mail-signature-preview-plain = プレーンテキスト
mail-signature-preview-dark = ダークモード
mail-signature-preview-placeholder = プレビューはサンプル値を使用します。プレースホルダーは保存されません。
mail-signature-saved = 署名を保存しました
mail-signature-name-required = 署名に名前を付けてください。
mail-signature-load-failed = 署名を読み込めませんでした。
mail-signature-none = 既定の署名が設定されていません。署名で既定の署名を選択してから、もう一度挿入してください。
mail-signature-insert = 署名を挿入
mail-signature-default = 既定
mail-signature-preview = 署名プレビュー
mail-signature-rendering = 画像を生成しています…
mail-signature-logo-ready = ロゴを確認しました。
mail-signature-save-failed = 署名を保存できませんでした。
signature-source-empty = ロゴが空です。
signature-source-too-large = ロゴが大きすぎます。
signature-source-active-content = ロゴにアクティブな内容があるため拒否しました。
signature-source-external-resource = 外部リソースを読み込もうとしたため拒否しました。
signature-source-dimensions = ロゴの寸法が大きすぎます。
signature-source-not-svg = SVG ロゴを選択してください。
signature-design-invalid = 署名デザインが無効です。
signature-design-invalid-link = リンクは https://、mailto:、tel: で始めてください。
signature-design-too-long = 署名の行が長すぎます。
signature-design-required = 署名の内容を追加してください。
signature-image-invalid = 署名画像が無効です。
signature-image-missing = 署名画像がありません。
signature-image-too-large = 署名画像が大きすぎます。
signature-image-not-jpeg = 署名画像は JPEG である必要があります。
signature-image-dimensions = 署名画像の寸法が範囲外です。
signature-image-encode-failed = 署名画像をエンコードできませんでした。
signature-image-content-id = 署名画像の参照が無効です。

# #3485 tone review, #3486 thread context, #3468/#3469 tracking privacy

mail-tone-label = トーン
mail-tone-neutral = 中立
mail-tone-warm = 温かみ
mail-tone-concise = 簡潔
mail-tone-formal = フォーマル
mail-tone-firm = 断固
mail-tone-review = 書き換えを確認
mail-tone-hint = 適用するまで何も変わりません。
mail-tone-review-title = 書き換えを確認
mail-tone-review-note = 引用、リンク、アドレス、数値、署名はそのまま残ります。
mail-tone-before = 変更前
mail-tone-after = 変更後
mail-tone-protected = 保護され変更されていません。
mail-tone-discard = 破棄
mail-tone-undo = 前回の適用を元に戻す
mail-tone-apply = 適用
mail-tone-sensitive-confirm = この下書きには機密情報が含まれる可能性があります。この書き換えのために AI プロバイダーへ送信することに同意します。
mail-tone-continue = 続行
mail-tone-working = 比較を準備しています…
mail-tone-sensitive = この下書きには機密情報が含まれる可能性があります。AI プロバイダーへ送信する前に確認してください。
mail-tone-sensitive-required = 続行するには確認にチェックを入れてください。
mail-tone-disabled = この組織ではトーン編集が無効です。
mail-tone-offline = 書き換えを準備できませんでした。下書きは変更されていません。もう一度お試しください。
mail-tone-empty = 書き換える内容がありませんでした。
mail-tone-protected-list = 変更なし: 
mail-tone-protected-none = この下書きで保護が必要な箇所はありません。
mail-tone-source-ai = AI アシスタントによる文章です — 適用前に確認してください。
mail-tone-source-offline = AI プロバイダーなしで入力テキストから作成しました。
mail-tone-unchanged = 書き換えは下書きと同じです。
mail-tone-changed = 準備中に下書きが変わりました。新しいテキストを保持しています — もう一度比較してください。
mail-tone-compare-again = 再比較
mail-tone-applied = 書き換えを適用しました。まだ元に戻せます。
mail-tone-undone = 前のテキストを復元しました。
mail-tone-discarded = 書き換えを破棄しました。下書きは変更されていません。
mail-track-opens-optional = 開封の可能性を追跡（任意）
mail-tracking-disclosure = 画像の読み込みは推定にすぎず、ブロックされる場合があることを理解しています。
mail-notify-opens = 開封の可能性を通知する
mail-possible-open-title = 開封の可能性
mail-possible-open-body = 送信したメッセージが開封された可能性があります。Sent を開いて確認してください。
mail-tracking-empty-title = 追跡中のメッセージはありません
mail-tracking-empty-desc = 開封追跡は任意で既定ではオフです。推定が必要なメッセージで作成画面から有効にしてください。
mail-tracking-disclaimer = 画像の読み込みは人が読んだ証明ではありません。これは推定値です。
mail-tracking-none = 活動なし
mail-tracking-one = 開封の可能性
mail-tracking-many = { $count } 件の開封の可能性
mail-tracking-unknown = 活動 — 不明
mail-tracking-uncertain = 不確実
mail-tracking-estimated = 推定
mail-tracking-revoked = 失効
mail-tracking-last = 最終活動: { $date }
mail-tracking-estimated-opens = 開封の可能性（推定）
mail-tracking-unknown-short = 不明
mail-tracking-no-eligible = 人に紐付けられるリクエストはありませんでした。
mail-tracking-revoke = 追跡を失効
mail-tracking-revoked-note = 追跡は失効しました。以後のリクエストは無視されます。
mail-tracking-detail-meta = このメッセージの送信活動
mail-tracking-sent = 送信
mail-tracking-to = 宛先
mail-tracking-expires = トークン有効期限
mail-tracking-breakdown = 生の画像読み込み: { $raw } · 紐付け不可: { $unknown }
mail-tracking-delete = 追跡データを削除
mail-tracking-back = Sent に戻る
mail-sent-summary-possible = { $count } 件の開封の可能性（推定）
mail-sent-summary-unknown = { $count } 件は紐付けできない活動
mail-sent-summary-details = Sent の活動を見る
mail-tracking-deleted = 追跡データを削除しました
mail-tracking-deleted-desc = このメッセージは開封を報告しなくなりました。
mail-tracking-revoke-failed = 追跡を失効できませんでした。
mail-tracking-delete-failed = 追跡データを削除できませんでした。
mail-assist-title = このスレッドについて質問
mail-assist-scope-note = チェックしたメッセージのみ読み取ります。Bcc と追跡は除外されます。
mail-assist-intent = 意図
mail-assist-intent-placeholder = 何を知りたい、または下書きしたいですか？
mail-assist-reference = 参照
mail-assist-scope = 対象メッセージ
mail-assist-mode-ask = スレッドについて質問
mail-assist-mode-summarize = 要約
mail-assist-mode-commitments = 約束を探す
mail-assist-mode-draft = 返信を下書き
mail-assist-ai = AI アシスタントによる文章です — 使用前に確認してください。
mail-assist-offline = 選択したテキストから AI プロバイダーなしで作成しました。
mail-assist-use-draft = 返信の下書きとして使用
mail-assist-disclaimer = AI の文章は誤ることがあります。送信前に事実、名前、日付、添付を確認してください。
mail-assist-failed = アシスタントが回答できませんでした。もう一度お試しください。
mail-smart-reply-title = スマート返信
mail-smart-reply-preparing = 候補を準備しています…
mail-smart-reply-unavailable = スマート返信を利用できません。返信を書くか、もう一度お試しください。
mail-smart-reply-templates = 返信テンプレート
mail-smart-reply-question-1 = はい、お手伝いできます。
mail-smart-reply-question-2 = 正確に答えるため、もう少し詳細が必要です。教えていただけますか？
mail-smart-reply-question-3 = 事実を確認して、正確な情報でお答えします。
mail-smart-reply-scheduling-1 = 提案された時間で問題ありません。
mail-smart-reply-scheduling-2 = その時間は都合がつきません。別の時間を選べますか？
mail-smart-reply-scheduling-3 = ご都合のよい時間をご確認ください。
mail-smart-reply-thanks-1 = どういたしまして。
mail-smart-reply-thanks-2 = お役に立ててうれしいです。
mail-smart-reply-thanks-3 = 更新ありがとうございます。
mail-smart-reply-data-1 = ご依頼の項目を送れます。
mail-smart-reply-data-2 = 手持ちの内容を確認して共有します。
mail-smart-reply-data-3 = どの項目が必要ですか？正しいものを送りたいです。
mail-smart-reply-stale = メッセージが変わりました。もう一度返信を選択してください。
mail-smart-reply-ready = { $name } への返信を確認できます
mail-followup-title = このスレッドから作成
mail-followup-status = 準備済み — まだ作成されていません
mail-followup-destination = 作成先
mail-followup-permissions = 権限
mail-followup-time = 日時
mail-followup-attachments = 添付内容
mail-followup-open = 作成先を開く
mail-followup-no-attachments = 添付が選択されていません。
mail-followup-retry = このアクションは既に存在します。重複ではなく同じアクションを表示しています。
mail-followup-default-title = スレッドからのフォローアップ
mail-followup-failed = フォローアップを準備できませんでした。もう一度お試しください。
mail-followup-task = タスク
mail-followup-calendar = カレンダー招待
mail-followup-meet = Meet フォローアップ
mail-followup-drive = Drive コピー
mail-related-title = 関連レコード
mail-related-note = このスレッドが既に示す情報のみ — Bcc と追跡は非公開のままです。
mail-related-none = まだレコードがリンクされていません。下で検索してこのスレッドを関連付けます。
mail-related-unlink = リンク解除
mail-related-contact = 連絡先
mail-related-account = アカウント
mail-related-opportunity = 商談
mail-related-ticket = チケット
mail-related-search-placeholder = このワークスペースを検索
mail-related-hint = 種類を選んでワークスペースを検索します。
mail-related-no-match = このワークスペースに一致するレコードはありません。
mail-related-link = リンク
mail-related-audit = リンク履歴
mail-related-link-failed = レコードをリンクできませんでした。
mail-related-unlink-failed = レコードのリンクを解除できませんでした。
mail-related-search-failed = 検索を利用できません。

# Mail inbox, folders, triage and reading pane (#3466 / #3481 / #3482 / #3502)
mail-account-all = すべてのメールボックス
mail-account-label = メールボックス
mail-account-setup-hint = メールボックスのアドレスと、プロバイダーの受信・送信サーバー名を入力してください。接続を確認するまで保存されません。
mail-accounts = アカウント
mail-add-account = アカウントを追加

# First-run sender/setup failures (#3831) — no server field names here.
mail-setup-missing-sender = このメッセージを送信するにはメールアカウントを追加してください。何も送信されていません。
mail-setup-missing-sender-detail = メッセージは開いたままです。アカウントを設定したら内容を確認して「送信」を押してください。
mail-setup-auth-expired = メールのサインインが期限切れか拒否されました。何も送信されていません。
mail-setup-auth-expired-detail = アカウントに再度サインインしてから、もう一度送信してください。メッセージは開いたままです。
mail-setup-permission = このアカウントにはメール送信の権限がありません。何も送信されていません。
mail-setup-permission-detail = 別の送信者を使うか、管理者に権限を依頼してから再試行してください。
mail-setup-load-failed = メールアカウントを読み込めませんでした。何も送信されていません。
mail-setup-load-failed-detail = 接続を確認して再試行してください。
mail-setup-unreachable = メールサーバーに接続できませんでした。何も送信されていません。
mail-setup-unreachable-detail = 接続とアカウントのサーバー設定を確認してから再試行してください。
mail-setup-choose-account = このメッセージを送信するアカウントを選択してください。何も送信されていません。
mail-setup-choose-account-detail = メールアカウントのいずれかを選択して、もう一度「送信」を押してください。
mail-setup-choose-account-action = アカウントを選択
mail-setup-loading = メールアカウントを読み込んでいます…
mail-setup-unknown = メールサービスはこのメッセージを送信できませんでした。何も送信されていません。
mail-setup-unknown-detail = 再試行してください。解決しない場合はアカウント設定を確認してください。
mail-apply = 適用
mail-archive-denied = セッションが切れました。メールをアーカイブするには再度サインインしてください。
mail-archive-done = アーカイブしました。{ $count } 件のスレッドを移動しました。
mail-archive-error = アーカイブを完了できませんでした。メッセージは変更されていません。
mail-archive-none-selected = 先にスレッドを選択してください。
mail-archive-nothing = アーカイブされたものはありません。選択項目はこのメールボックスにありません。
mail-archive-offline = オフラインです。何もアーカイブされていません。
mail-archive-partial = { $total } 件中 { $done } 件をアーカイブしました。{ $failed } 件は利用できませんでした。
mail-archive-selection = 選択項目をアーカイブ
mail-archive-single = メッセージをアーカイブ
mail-archive-thread = スレッドをアーカイブ
mail-archive-undo = 元に戻す
mail-archive-undo-progress = 復元中…
mail-archive-undone = { $count } 件のメッセージを元のフォルダーに戻しました。
mail-categories = カテゴリ
mail-categories-empty = カテゴリはまだありません。移動せずにまとめるカテゴリを作成できます。
mail-categorize = カテゴリ…
mail-categorize-apply = 適用
mail-categorize-done = カテゴリを更新しました。
mail-categorize-none = 変更はありません。
mail-categorize-remove = 解除
mail-categorize-title = カテゴリを適用または解除
mail-category-active = カテゴリ絞り込み: { $names }
mail-category-clear = 絞り込みを解除
mail-category-create = 新しいカテゴリ
mail-category-empty-title = このカテゴリのメッセージはありません
mail-category-empty-desc = メッセージにカテゴリを適用するか、ナビゲーションで別のカテゴリを選んでください。
mail-chat-access-denied = このスレッドへのアクセス権がなくなりました。
mail-chat-ask = Chat に尋ねる
mail-chat-checking = アクセスを確認中…
mail-chat-context-prefix = コンテキスト: メール { $label }
mail-chat-default-question = このメッセージへの丁寧な返信を下書きしてください。
mail-chat-folder = フォルダー
mail-chat-from-line = { $sender } から · このスレッドに { $count } 件
mail-chat-includes = 追加される内容
mail-chat-insert = 返信の下書きに追加
mail-chat-inserted = 返信の下書きに追加しました。確認してから送信してください。
mail-chat-messages = スレッド内のメッセージ: { $count }
mail-chat-opening = 会話を開いています…
mail-chat-question = 質問
mail-chat-question-prefix = 質問: { $question }
mail-chat-question-required = 先に質問を入力してください。
mail-chat-reference = メッセージ: { $subject }
mail-chat-remove-context = コンテキストを削除
mail-chat-review = 内容を確認してから Chat の下書きに追加してください。
mail-chat-review-empty = 先に Chat で返信を準備し、ここで確認してください。
mail-chat-review-ready = 返信の準備ができました。下書きに追加する前に確認してください。
mail-chat-review-stale = 返信の準備中に下書きが変更されました。提案をもう一度確認してください。
mail-chat-sender = 差出人: { $sender }
mail-chat-type-mail = メール
mail-chat-unavailable = 現在 Chat を利用できません。Chat を開いて再試行してください。
mail-clear-selection = 選択を解除
mail-collapse-all = すべて折りたたむ
mail-conversation-timeline = スレッドの履歴
mail-count-messages = { $count } 件のスレッド
mail-count-one = 1 件のスレッド
mail-density-comfortable = ゆったり
mail-density-compact = コンパクト
mail-density-toggle = コンパクト表示
mail-draft-reply-chat = このメッセージへの返信を下書き
mail-reply-target-required = 返信するメッセージを選択してください。
mail-empty-setup-action = メールボックスを追加
mail-empty-setup-desc = メールを読むにはメールボックスが必要です。アドレスとプロバイダーのサーバー名を追加してください。保存前に接続を確認します。
mail-empty-setup-title = 最初のメールボックスを接続
mail-expand-all = すべて展開
mail-filter-attachment = 添付あり
mail-filter-date = 以降
mail-filter-from = 差出人
mail-filter-unread = 未読
mail-folder-actions = フォルダーの操作
mail-folder-created = このメールボックスにフォルダーを作成しました。
mail-folder-local-only = フォルダーはこのメールボックスのローカル設定です。プロバイダーは変更されません。
mail-folder-name = フォルダー名
mail-folder-name-required = フォルダー名を入力してください。
mail-folder-new = 新しいフォルダー
mail-folder-pin = フォルダーを固定
mail-folder-remove = フォルダーを削除
mail-folder-remove-confirm = 「{ $name }」を削除しますか？メッセージはゴミ箱に移動します。
mail-folder-removed = フォルダーを削除しました。メッセージはゴミ箱にあります。
mail-folder-rename = フォルダー名を変更
mail-folder-renamed = このメールボックスでフォルダー名を変更しました。
mail-folder-unpin = 固定を解除
mail-folder-unread-count = 未読 { $count } 件
mail-folders-aria = メールボックス
mail-folders-title = あなたのフォルダー
mail-list-empty-search-desc = 絞り込みを解除するか、別の差出人・日付・添付で試してください。
mail-list-empty-search-title = 一致するメッセージはありません
mail-move-done = { $count } 件のスレッドを { $folder } に移動しました。
mail-move-no-match = 一致するフォルダーはありません。
mail-move-none = 何も移動されていません。
mail-move-one-account = 一度に 1 つのメールボックスのメッセージを選択してください。
mail-move-search = フォルダーを検索
mail-move-title = フォルダーへ移動
mail-move-to = 移動…
mail-offline-desc = ダウンロード済みのメッセージを表示しています。送信と分類には接続が必要です。
mail-online-resumed = オンラインに戻りました。
mail-rail-collapse = メールボックスを折りたたむ
mail-rail-expand = メールボックスを展開
mail-rail-toggle = メールボックスの表示を切り替え
mail-reading-pane-hide = 閲覧ペインを隠す
mail-reading-pane-show = 閲覧ペインを表示
mail-refresh = 更新
mail-shortcut-archive = スレッドをアーカイブ
mail-forwarded-message = 転送されたメッセージ
mail-forward-from = 差出人: { $value }
mail-forward-date = 日付: { $value }
mail-forward-subject = 件名: { $value }
mail-forward-empty = 元のメッセージに本文がありません。
mail-forward-attachments = 添付ファイル: { $value }
mail-forward-load-failed = 元のメッセージを読み込めなかったため、転送しませんでした。
mail-forward-attachments-unnamed = 添付ファイル: 含まれています（ファイル名は利用できません）
mail-shortcut-compose = 新規メッセージ
mail-shortcut-disabled-hint = 入力中はショートカットが一時停止します。
mail-shortcut-forward = 転送
mail-shortcut-help = このガイドを表示
mail-shortcut-next = 次のスレッド
mail-shortcut-open-conv = スレッドを開く
mail-shortcut-previous = 前のスレッド
mail-shortcut-reply = 返信
mail-shortcut-reply-all = 全員に返信
mail-shortcut-search = 検索
mail-shortcut-undo = アーカイブを元に戻す
mail-shortcuts-title = キーボードショートカット
mail-thread-forward = 転送
mail-thread-more = その他
mail-thread-select = { $subject } を選択
mail-undo-expired = 元に戻せる時間が過ぎました。
mail-tracking-prefs = 通知設定
mail-tracking-mute = 開封可能性の通知を24時間停止
mail-tracking-quiet = 静かな時間帯
mail-tracking-quiet-from = 開始
mail-tracking-quiet-to = 終了
mail-tracking-prefs-save = 通知設定を保存
mail-tracking-prefs-saved = 通知設定を保存しました。
mail-tracking-prefs-failed = 通知設定を保存できませんでした。
mail-count-selected = { $count } 件選択中
mail-search-results = 「{ $query }」の結果 { $count } 件
mail-search-load-more = さらに読み込む
mail-search-loaded = 「{ $query }」の { $count } 件を読み込み済み
mail-search-loaded-count = { $count } 件を読み込み済み

# #3675 — Mail compose toolbar commands (mail keeps its own namespace).
mail-command-attach = ファイルを添付
mail-command-bold = 太字
mail-command-italic = 斜体
mail-command-underline = 下線
mail-command-bulleted-list = 箇条書き
mail-command-numbered-list = 番号付きリスト
mail-command-insert-link = リンクを挿入
mail-command-insert-image = 画像を挿入
mail-command-insert-template = テンプレートを挿入
mail-command-insert-signature = 署名を挿入
mail-placeholder-email = you@example.com
mail-refresh-unavailable = メールを更新できませんでした。もう一度お試しください。

mail-followup-review = 作成前に確認
mail-followup-review-hint = メール会話「{title}」から準備しました。確認するまで何も作成されません。
mail-followup-prefill = 確認用に事前入力済み
mail-followup-thread = メール会話
mail-followup-opened = {app} で確認用に開きました — まだ作成されていません。
mail-followup-confirm-copy = コピーを確認
mail-followup-drive-saving = Drive にコピーを保存中...
mail-followup-drive-created = Drive にコピーを保存しました。
mail-followup-destination-task = タスク — 新規タスク
mail-followup-destination-calendar = カレンダー — 新規予定
mail-followup-destination-meet = Meet — 新規会議室
mail-followup-destination-drive = Drive — メールからコピー
mail-followup-permission-task = ワークスペースと担当者に表示されるタスクを作成します。
mail-followup-permission-calendar = カレンダーに予定を作成します。ゲストには招待が必要です。
mail-followup-permission-meet = このワークスペースに会議室を作成します。参加にはアカウントを使用します。
mail-followup-permission-drive = 選択した内容を Drive ワークスペースにコピーします。
mail-followup-prefill-task = タイトルと期限（指定時）に会話参照付き。タスク作成まで保存されません。
mail-followup-prefill-calendar = 予定タイトルと開始/終了時刻に会話参照付き。保存まで保存されません。
mail-followup-prefill-meet = 会議タイトルと説明に会話参照付き。作成して参加するまで作成されません。
mail-followup-prefill-drive = 会話参照と選択した添付ファイルを Drive にコピー。コピー確認まで保存されません。
mail-download-attachment = 添付ファイルをダウンロード
mail-sent-success = メールを送信しました
mail-sent-local-demo = ローカルのデモメールボックスの送信済みに保存しました。外部には送信されていません。
mail-label-created = ラベルを作成しました
mail-template-saved = テンプレートを保存しました
mail-rule-delete-confirm = このルールを削除しますか？
mail-rule-deleted = ルールを削除しました
mail-rule-delete-failed = ルールを削除できませんでした。もう一度お試しください。

# #3680 work item / narrow / review strings
mail-followup-from-email = メールからのフォローアップ
mail-followup-participants = 参加者
mail-followup-participants-empty = 参加者が選択されていません。
mail-rail-resize-label = メールボックスバーのサイズ変更
mail-rail-resize-hint = ドラッグまたは矢印キーでメールボックスバーのサイズを変更します
mail-draft-minimized-label = 最小化した下書き: {subject}
