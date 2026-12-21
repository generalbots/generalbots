# =============================================================================
# General Bots — zh-CN — KYC & compliance review (#3080)
#
# One catalogue for the XRM contact KYC panel and the KYC app decision gate:
# risk score and its reasons, the reviewable documents, the explicit
# confirmation a decision needs, and the score column of Compliance Checks.
# =============================================================================

# -----------------------------------------------------------------------------
# Risk score and reasons
# -----------------------------------------------------------------------------

xrm-kyc-heading = KYC 与合规
xrm-kyc-risk-score = 风险评分
xrm-kyc-risk-low = 低
xrm-kyc-risk-medium = 中
xrm-kyc-risk-high = 高
xrm-kyc-reasons = 原因
xrm-kyc-no-reasons = 没有风险信号
xrm-kyc-reason-missing-legal-name = 缺少法定名称
xrm-kyc-reason-missing-tax-id = 缺少税务识别号
xrm-kyc-reason-no-documents = 未登记身份证件
xrm-kyc-reason-pending-documents = 证件待核查
xrm-kyc-reason-under-review = 案件审核中
xrm-kyc-reason-previous-rejection = 先前的案件已被拒绝
xrm-kyc-reason-stored-score = 已保存的评估提高了评分
xrm-kyc-reason-stored-risk-score = 已保存的评估提高了评分
xrm-kyc-reason-unknown = 风险信号

# -----------------------------------------------------------------------------
# Customer facts and documents
# -----------------------------------------------------------------------------
xrm-kyc-legal-name = 法定名称
xrm-kyc-tax-id = 税务识别号
xrm-kyc-documents = 证件
xrm-kyc-no-documents = 未登记身份证件
xrm-kyc-cases = 核查
xrm-kyc-empty = 该联系人尚无 KYC 案件
xrm-kyc-request = 申请身份核查
xrm-kyc-request-document = 证件参考（可选）
xrm-kyc-attach-image = 附上证件图片
xrm-kyc-upload-hint = 图片保存在机器人 Drive 中并关联到此联系人。
xrm-kyc-open-document = 打开文件
xrm-kyc-open-failed = 无法打开文件。
xrm-kyc-upload-failed = 无法上传图片。
xrm-kyc-reviewer-unknown = 审核人

# -----------------------------------------------------------------------------
# Decision and confirmation gate
# -----------------------------------------------------------------------------
xrm-kyc-approve = 通过
xrm-kyc-reject = 拒绝
xrm-kyc-decided-by = 决定人
xrm-kyc-decision-history = 决定记录
xrm-kyc-confirmation-note = 决定需要明确确认，并会记入审计日志。
xrm-kyc-confirm-approve = 通过该 KYC 案件？决定将记录在客户时间线上。
xrm-kyc-reason-prompt = 拒绝该 KYC 案件的原因：
xrm-kyc-reason-required = 拒绝必须填写原因。
xrm-kyc-approved = 用户已通过
xrm-kyc-rejected = 用户已被拒绝
xrm-kyc-request-failed = 无法申请核查。
xrm-kyc-decision-failed = 无法记录决定。
xrm-kyc-loading = 正在加载 KYC 数据…
xrm-kyc-unavailable = KYC 数据不可用

# -----------------------------------------------------------------------------
# Compliance Checks score column
# -----------------------------------------------------------------------------
compliance-col-score = 评分
xrm-kyc-history = 决定历史
xrm-kyc-history-empty = 此案件没有记录任何决定。
