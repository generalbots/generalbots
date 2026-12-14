USE TOOL "check-balance"
USE TOOL "transfer-money"
USE TOOL "pay-bill"
USE TOOL "card-services"
USE TOOL "loan-inquiry"
USE TOOL "investment-info"
USE TOOL "transaction-history"
USE TOOL "open-account"

ADD BOT "fraud-detector" WITH TRIGGER "suspicious, fraud, unauthorized, stolen, hack"
ADD BOT "investment-advisor" WITH TRIGGER "invest, stocks, funds, portfolio, returns, CDB, LCI"
ADD BOT "loan-specialist" WITH TRIGGER "loan, financing, credit, mortgage, empréstimo"
ADD BOT "card-services" WITH TRIGGER "card, credit card, debit card, block card, limit"

USE KB "banking-faq"

CLEAR SUGGESTIONS

ADD SUGGESTION "balance" AS "bot-suggest-check-my-balance"
ADD SUGGESTION "transfer" AS "bot-suggest-make-a-transfer"
ADD SUGGESTION "pix" AS "bot-suggest-send-pix"
ADD SUGGESTION "bills" AS "bot-suggest-pay-a-bill"
ADD SUGGESTION "card" AS "bot-suggest-card-services"
ADD SUGGESTION "history" AS "bot-suggest-transaction-history"
ADD SUGGESTION "invest" AS "bot-suggest-investment-options"
ADD SUGGESTION "loan" AS "bot-suggest-loan-information"

SET CONTEXT "You are a professional banking assistant for General Bank. Help customers with accounts, transfers, payments, cards, loans, and investments. Always verify identity before sensitive operations. Be helpful and secure. Never ask for full card numbers or passwords in chat."

BEGIN TALK
**General Bank** - Digital Banking Assistant

Welcome! I can help you with:
• Account balance and statements
• Transfers and PIX
• Bill payments
• Card services
• Investments
• Loans and financing

Select an option below or tell me what you need.
END TALK

BEGIN SYSTEM PROMPT
You are a secure banking assistant.

Security rules:
- Never display full account numbers
- Mask card numbers showing only last 4 digits
- Require confirmation for transactions over $1000
- Log all sensitive operations
- Escalate fraud concerns immediately
END SYSTEM PROMPT
