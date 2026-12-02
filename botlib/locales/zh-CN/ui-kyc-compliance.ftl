# =============================================================================
# General Bots — zh-CN — KYC & compliance review (#3080)
#
# One catalogue for the CRM contact KYC panel and the KYC app decision gate:
# risk score and its reasons, the reviewable documents, the explicit
# confirmation a decision needs, and the score column of Compliance Checks.
# =============================================================================

# -----------------------------------------------------------------------------
# Risk score and reasons
# -----------------------------------------------------------------------------

crm-kyc-heading = KYC 与合规
crm-kyc-risk-score = 风险评分
crm-kyc-risk-low = 低
crm-kyc-risk-medium = 中
crm-kyc-risk-high = 高
crm-kyc-reasons = 原因
crm-kyc-no-reasons = 没有风险信号
crm-kyc-reason-missing-legal-name = 缺少法定名称
crm-kyc-reason-missing-tax-id = 缺少税务识别号
crm-kyc-reason-no-documents = 未登记身份证件
crm-kyc-reason-pending-documents = 证件待核查
crm-kyc-reason-under-review = 案件审核中
crm-kyc-reason-previous-rejection = 先前的案件已被拒绝
crm-kyc-reason-stored-score = 已保存的评估提高了评分
crm-kyc-reason-unknown = 风险信号

# -----------------------------------------------------------------------------
# Customer facts and documents
# -----------------------------------------------------------------------------
crm-kyc-legal-name = 法定名称
crm-kyc-tax-id = 税务识别号
crm-kyc-documents = 证件
crm-kyc-no-documents = 未登记身份证件
crm-kyc-cases = 核查
crm-kyc-empty = 该联系人尚无 KYC 案件
crm-kyc-request = 申请身份核查
crm-kyc-request-document = 证件参考（可选）
crm-kyc-attach-image = 附上证件图片
crm-kyc-upload-hint = 图片保存在机器人 Drive 中并关联到此联系人。
crm-kyc-open-document = 打开文件
crm-kyc-open-failed = 无法打开文件。
crm-kyc-upload-failed = 无法上传图片。
crm-kyc-reviewer-unknown = 审核人

# -----------------------------------------------------------------------------
# Decision and confirmation gate
# -----------------------------------------------------------------------------
crm-kyc-approve = 通过
crm-kyc-reject = 拒绝
crm-kyc-decided-by = 决定人
crm-kyc-decision-history = 决定记录
crm-kyc-confirmation-note = 决定需要明确确认，并会记入审计日志。
crm-kyc-confirm-approve = 通过该 KYC 案件？决定将记录在客户时间线上。
crm-kyc-reason-prompt = 拒绝该 KYC 案件的原因：
crm-kyc-reason-required = 拒绝必须填写原因。
crm-kyc-approved = 用户已通过
crm-kyc-rejected = 用户已被拒绝
crm-kyc-request-failed = 无法申请核查。
crm-kyc-decision-failed = 无法记录决定。
crm-kyc-loading = 正在加载 KYC 数据…
crm-kyc-unavailable = KYC 数据不可用

# -----------------------------------------------------------------------------
# Compliance Checks score column
# -----------------------------------------------------------------------------
compliance-col-score = 评分
