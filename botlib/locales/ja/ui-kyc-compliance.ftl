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
