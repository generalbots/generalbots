# =============================================================================
# General Bots — ja — KYC & compliance review (#3080)
#
# One catalogue for the CRM contact KYC panel and the KYC app decision gate:
# risk score and its reasons, the reviewable documents, the explicit
# confirmation a decision needs, and the score column of Compliance Checks.
# =============================================================================

# -----------------------------------------------------------------------------
# Risk score and reasons
# -----------------------------------------------------------------------------

crm-kyc-heading = KYC とコンプライアンス
crm-kyc-risk-score = リスクスコア
crm-kyc-risk-low = 低
crm-kyc-risk-medium = 中
crm-kyc-risk-high = 高
crm-kyc-reasons = 理由
crm-kyc-no-reasons = リスクの兆候はありません
crm-kyc-reason-missing-legal-name = 正式名称がありません
crm-kyc-reason-missing-tax-id = 納税者番号がありません
crm-kyc-reason-no-documents = 本人確認書類が登録されていません
crm-kyc-reason-pending-documents = 書類の確認待ちです
crm-kyc-reason-under-review = ケースは審査中です
crm-kyc-reason-previous-rejection = 以前のケースが却下されました
crm-kyc-reason-stored-score = 保存された評価によりスコアが上がりました
crm-kyc-reason-unknown = リスクの兆候

# -----------------------------------------------------------------------------
# Customer facts and documents
# -----------------------------------------------------------------------------
crm-kyc-legal-name = 正式名称
crm-kyc-tax-id = 納税者番号
crm-kyc-documents = 書類
crm-kyc-no-documents = 本人確認書類が登録されていません
crm-kyc-cases = 確認
crm-kyc-empty = この連絡先の KYC ケースはまだありません
crm-kyc-request = 本人確認を依頼
crm-kyc-request-document = 書類の参照（任意）
crm-kyc-attach-image = 本人確認書類の画像を添付
crm-kyc-upload-hint = 画像はボットのDriveに保存され、この連絡先にリンクされます。
crm-kyc-open-document = ファイルを開く
crm-kyc-open-failed = ファイルを開けませんでした。
crm-kyc-upload-failed = 画像をアップロードできませんでした。
crm-kyc-reviewer-unknown = 確認者

# -----------------------------------------------------------------------------
# Decision and confirmation gate
# -----------------------------------------------------------------------------
crm-kyc-approve = 承認
crm-kyc-reject = 却下
crm-kyc-decided-by = 決定者
crm-kyc-decision-history = 決定履歴
crm-kyc-confirmation-note = 決定には明示的な確認が必要で、監査ログに記録されます。
crm-kyc-confirm-approve = この KYC ケースを承認しますか？決定は顧客のタイムラインに記録されます。
crm-kyc-reason-prompt = この KYC ケースを却下する理由:
crm-kyc-reason-required = 却下には理由が必要です。
crm-kyc-approved = ユーザーを承認しました
crm-kyc-rejected = ユーザーを却下しました
crm-kyc-request-failed = 確認を依頼できませんでした。
crm-kyc-decision-failed = 決定を記録できませんでした。
crm-kyc-loading = KYC データを読み込み中…
crm-kyc-unavailable = KYC データを利用できません

# -----------------------------------------------------------------------------
# Compliance Checks score column
# -----------------------------------------------------------------------------
compliance-col-score = スコア
