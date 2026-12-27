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

# -----------------------------------------------------------------------------
# KYC MVP flows: create case, review documents, signatures and certificates (#4749)
# -----------------------------------------------------------------------------
kyc-mvp-total = 总数
kyc-mvp-new-verification = 新建验证
kyc-mvp-create-verification-title = 新建验证请求
kyc-mvp-legal-name = 法定名称
kyc-mvp-tax-id = 税号
kyc-mvp-email = 邮箱
kyc-mvp-workflow-name = 流程名称
kyc-mvp-document-type = 证件类型
kyc-mvp-document-number = 证件号码
kyc-mvp-document-name = 文件名称
kyc-mvp-document-expiry = 到期日期
kyc-mvp-document-image = 证据路径
kyc-mvp-document-status = 证件状态
kyc-mvp-doc-none = 暂无证件
kyc-mvp-doc-passport = 护照
kyc-mvp-doc-national-id = 身份证
kyc-mvp-doc-drivers-license = 驾驶证
kyc-mvp-doc-proof-of-address = 地址证明
kyc-mvp-doc-selfie = 自拍
kyc-mvp-doc-business-registration = 企业注册文件
kyc-mvp-doc-tax-id = 税务文件
kyc-mvp-doc-other = 其他
kyc-mvp-doc-contract = 合同
kyc-mvp-doc-status-pending = 待处理
kyc-mvp-doc-status-verified = 已验证
kyc-mvp-doc-status-missing = 缺失
kyc-mvp-doc-status-expired = 已过期
kyc-mvp-create = 创建
kyc-mvp-legal-name-required = 法定名称为必填项。
kyc-mvp-required-fields = 附加证件时，法定名称和证件号码为必填项。
kyc-mvp-created = 验证请求已创建。
kyc-mvp-create-failed = 无法创建验证请求。
kyc-mvp-add-document = 添加证件
kyc-mvp-add-document-title = 添加验证证件
kyc-mvp-document-number-required = 证件号码为必填项。
kyc-mvp-document-added = 证件已添加。
kyc-mvp-document-failed = 无法添加证件。
kyc-mvp-flag = 标记
kyc-mvp-flag-prompt = 标记此个案的原因：
kyc-mvp-flag-reason-required = 标记需要填写原因。
kyc-mvp-flagged = 个案已标记待审核。
kyc-mvp-flag-failed = 无法标记该个案。
kyc-mvp-flagged-badge = 已标记
kyc-mvp-flag-reason = 标记原因
kyc-mvp-liveness-score = 活体评分
kyc-mvp-no-documents = 没有已登记证件
kyc-mvp-expires = 到期
kyc-mvp-open-evidence = 打开证据
kyc-mvp-new-signature = 新建签署请求
kyc-mvp-create-signature-title = 新建签署请求
kyc-mvp-signer-name = 签署人姓名
kyc-mvp-signer-email = 签署人邮箱
kyc-mvp-signer-required = 签署人姓名为必填项。
kyc-mvp-signature-created = 签署请求已创建。
kyc-mvp-signature-create-failed = 无法创建签署请求。
kyc-mvp-sign = 签署
kyc-mvp-status-pending = 待处理
kyc-mvp-status-signed = 已签署
kyc-mvp-status-declined = 已拒绝
kyc-mvp-status-valid = 有效
kyc-mvp-status-revoked = 已吊销
kyc-mvp-status-expired = 已过期
kyc-mvp-status-rejected = 已驳回
kyc-mvp-status-failed = 失败
kyc-mvp-status-active = 有效
kyc-mvp-issue-certificate = 签发证书
kyc-mvp-issue-certificate-title = 签发证书
kyc-mvp-subject = 主体
kyc-mvp-issuer = 签发者
kyc-mvp-serial = 序列号
kyc-mvp-issued = 签发日期
kyc-mvp-valid-until = 有效期至
kyc-mvp-validity-days = 有效期（天）
kyc-mvp-days-30 = 30 天
kyc-mvp-days-90 = 90 天
kyc-mvp-days-180 = 180 天
kyc-mvp-days-365 = 365 天
kyc-mvp-subject-required = 主体为必填项。
kyc-mvp-certificate-issued = 证书已签发。
kyc-mvp-certificate-failed = 无法签发证书。
kyc-mvp-verify = 验证
kyc-mvp-verify-valid = 证书有效。
kyc-mvp-verify-invalid = 证书无效：{reason}
kyc-mvp-verify-failed = 无法验证证书。
kyc-mvp-revoke = 吊销
kyc-mvp-revoke-confirm = 吊销此证书？吊销后将无法再验证为有效。
kyc-mvp-revoked = 证书已吊销。
kyc-mvp-revoke-failed = 无法吊销证书。
kyc-mvp-certificate-renewed = 证书已续期。
kyc-mvp-certificate-renew-failed = 无法续期证书。
kyc-mvp-reason-expired = 已过期
kyc-mvp-reason-revoked = 已吊销
kyc-mvp-reason-invalid = 无效
