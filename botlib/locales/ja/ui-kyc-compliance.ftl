# =============================================================================
# General Bots — ja — KYC & compliance review (#3080)
#
# One catalogue for the XRM contact KYC panel and the KYC app decision gate:
# risk score and its reasons, the reviewable documents, the explicit
# confirmation a decision needs, and the score column of Compliance Checks.
# =============================================================================

# -----------------------------------------------------------------------------
# Risk score and reasons
# -----------------------------------------------------------------------------

xrm-kyc-heading = KYC とコンプライアンス
xrm-kyc-risk-score = リスクスコア
xrm-kyc-risk-low = 低
xrm-kyc-risk-medium = 中
xrm-kyc-risk-high = 高
xrm-kyc-reasons = 理由
xrm-kyc-no-reasons = リスクの兆候はありません
xrm-kyc-reason-missing-legal-name = 正式名称がありません
xrm-kyc-reason-missing-tax-id = 納税者番号がありません
xrm-kyc-reason-no-documents = 本人確認書類が登録されていません
xrm-kyc-reason-pending-documents = 書類の確認待ちです
xrm-kyc-reason-under-review = ケースは審査中です
xrm-kyc-reason-previous-rejection = 以前のケースが却下されました
xrm-kyc-reason-stored-score = 保存された評価によりスコアが上がりました
xrm-kyc-reason-stored-risk-score = 保存された評価によりスコアが上がりました
xrm-kyc-reason-unknown = リスクの兆候

# -----------------------------------------------------------------------------
# Customer facts and documents
# -----------------------------------------------------------------------------
xrm-kyc-legal-name = 正式名称
xrm-kyc-tax-id = 納税者番号
xrm-kyc-documents = 書類
xrm-kyc-no-documents = 本人確認書類が登録されていません
xrm-kyc-cases = 確認
xrm-kyc-empty = この連絡先の KYC ケースはまだありません
xrm-kyc-request = 本人確認を依頼
xrm-kyc-request-document = 書類の参照（任意）
xrm-kyc-attach-image = 本人確認書類の画像を添付
xrm-kyc-upload-hint = 画像はボットのDriveに保存され、この連絡先にリンクされます。
xrm-kyc-open-document = ファイルを開く
xrm-kyc-open-failed = ファイルを開けませんでした。
xrm-kyc-upload-failed = 画像をアップロードできませんでした。
xrm-kyc-reviewer-unknown = 確認者

# -----------------------------------------------------------------------------
# Decision and confirmation gate
# -----------------------------------------------------------------------------
xrm-kyc-approve = 承認
xrm-kyc-reject = 却下
xrm-kyc-decided-by = 決定者
xrm-kyc-decision-history = 決定履歴
xrm-kyc-confirmation-note = 決定には明示的な確認が必要で、監査ログに記録されます。
xrm-kyc-confirm-approve = この KYC ケースを承認しますか？決定は顧客のタイムラインに記録されます。
xrm-kyc-reason-prompt = この KYC ケースを却下する理由:
xrm-kyc-reason-required = 却下には理由が必要です。
xrm-kyc-approved = ユーザーを承認しました
xrm-kyc-rejected = ユーザーを却下しました
xrm-kyc-request-failed = 確認を依頼できませんでした。
xrm-kyc-decision-failed = 決定を記録できませんでした。
xrm-kyc-loading = KYC データを読み込み中…
xrm-kyc-unavailable = KYC データを利用できません

# -----------------------------------------------------------------------------
# Compliance Checks score column
# -----------------------------------------------------------------------------
compliance-col-score = スコア
xrm-kyc-history = 決定履歴
xrm-kyc-history-empty = この案件の決定は記録されていません。

# -----------------------------------------------------------------------------
# KYC MVP flows: create case, review documents, signatures and certificates (#4749)
# -----------------------------------------------------------------------------
kyc-mvp-total = 合計
kyc-mvp-new-verification = 新規本人確認
kyc-mvp-create-verification-title = 新規本人確認リクエスト
kyc-mvp-legal-name = 法的氏名
kyc-mvp-tax-id = 納税者番号
kyc-mvp-email = メール
kyc-mvp-workflow-name = ワークフロー名
kyc-mvp-document-type = 書類種別
kyc-mvp-document-number = 書類番号
kyc-mvp-document-name = 書類名
kyc-mvp-document-expiry = 有効期限
kyc-mvp-document-image = 証跡パス
kyc-mvp-document-status = 書類の状態
kyc-mvp-doc-none = 書類なし
kyc-mvp-doc-passport = パスポート
kyc-mvp-doc-national-id = 身分証明書
kyc-mvp-doc-drivers-license = 運転免許証
kyc-mvp-doc-proof-of-address = 住所証明
kyc-mvp-doc-selfie = 自撮り写真
kyc-mvp-doc-business-registration = 法人登記
kyc-mvp-doc-tax-id = 税務書類
kyc-mvp-doc-other = その他
kyc-mvp-doc-contract = 契約書
kyc-mvp-doc-status-pending = 保留中
kyc-mvp-doc-status-verified = 確認済み
kyc-mvp-doc-status-missing = 不足
kyc-mvp-doc-status-expired = 期限切れ
kyc-mvp-create = 作成
kyc-mvp-legal-name-required = 法的氏名は必須です。
kyc-mvp-required-fields = 書類を添付する場合は法的氏名と書類番号が必須です。
kyc-mvp-created = 本人確認リクエストを作成しました。
kyc-mvp-create-failed = 本人確認リクエストを作成できませんでした。
kyc-mvp-add-document = 書類を追加
kyc-mvp-add-document-title = 本人確認書類を追加
kyc-mvp-document-number-required = 書類番号は必須です。
kyc-mvp-document-added = 書類を追加しました。
kyc-mvp-document-failed = 書類を追加できませんでした。
kyc-mvp-flag = フラグ
kyc-mvp-flag-prompt = このケースをフラグする理由：
kyc-mvp-flag-reason-required = フラグには理由が必要です。
kyc-mvp-flagged = ケースをレビューのためフラグしました。
kyc-mvp-flag-failed = ケースをフラグできませんでした。
kyc-mvp-flagged-badge = フラグ済み
kyc-mvp-flag-reason = フラグ理由
kyc-mvp-liveness-score = ライブネススコア
kyc-mvp-no-documents = 書類がありません
kyc-mvp-expires = 期限
kyc-mvp-open-evidence = 証跡を開く
kyc-mvp-new-signature = 新規署名リクエスト
kyc-mvp-create-signature-title = 新規署名リクエスト
kyc-mvp-signer-name = 署名者名
kyc-mvp-signer-email = 署名者メール
kyc-mvp-signer-required = 署名者名は必須です。
kyc-mvp-signature-created = 署名リクエストを作成しました。
kyc-mvp-signature-create-failed = 署名リクエストを作成できませんでした。
kyc-mvp-sign = 署名
kyc-mvp-status-pending = 保留中
kyc-mvp-status-signed = 署名済み
kyc-mvp-status-declined = 辞退
kyc-mvp-status-valid = 有効
kyc-mvp-status-revoked = 失効
kyc-mvp-status-expired = 期限切れ
kyc-mvp-status-rejected = 却下
kyc-mvp-status-failed = 失敗
kyc-mvp-status-active = 有効
kyc-mvp-issue-certificate = 証明書を発行
kyc-mvp-issue-certificate-title = 証明書を発行
kyc-mvp-subject = 対象
kyc-mvp-issuer = 発行者
kyc-mvp-serial = シリアル
kyc-mvp-issued = 発行日
kyc-mvp-valid-until = 有効期限
kyc-mvp-validity-days = 有効期間（日）
kyc-mvp-days-30 = 30日
kyc-mvp-days-90 = 90日
kyc-mvp-days-180 = 180日
kyc-mvp-days-365 = 365日
kyc-mvp-subject-required = 対象は必須です。
kyc-mvp-certificate-issued = 証明書を発行しました。
kyc-mvp-certificate-failed = 証明書を発行できませんでした。
kyc-mvp-verify = 検証
kyc-mvp-verify-valid = 証明書は有効です。
kyc-mvp-verify-invalid = 証明書は無効です：{reason}
kyc-mvp-verify-failed = 証明書を検証できませんでした。
kyc-mvp-revoke = 失効させる
kyc-mvp-revoke-confirm = この証明書を失効させますか？有効として検証できなくなります。
kyc-mvp-revoked = 証明書を失効させました。
kyc-mvp-revoke-failed = 証明書を失効できませんでした。
kyc-mvp-certificate-renewed = 証明書を更新しました。
kyc-mvp-certificate-renew-failed = 証明書を更新できませんでした。
kyc-mvp-reason-expired = 期限切れ
kyc-mvp-reason-revoked = 失効
kyc-mvp-reason-invalid = 無効
