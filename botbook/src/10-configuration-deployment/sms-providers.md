# SMS Provider Configuration 🟡 BETA

This guide covers configuration for SMS messaging in General Bots, supporting multiple providers including Twilio, AWS SNS, Vonage, and MessageBird.

## Table of Contents

- [Overview](#overview)
- [Quick Start](#quick-start)
  - [Minimal Configuration (Twilio)](#minimal-configuration-twilio)
  - [Usage in BASIC](#usage-in-basic)
- [Supported Providers](#supported-providers)
- [Priority Levels](#priority-levels)
  - [Priority Behavior by Provider](#priority-behavior-by-provider)
  - [Default Priority Configuration](#default-priority-configuration)
- [Twilio Configuration](#twilio-configuration)
  - [Required Parameters](#required-parameters)
  - [Priority Handling](#priority-handling)
  - [Optional Parameters](#optional-parameters)
  - [Complete Example](#complete-example)
  - [Getting Twilio Credentials](#getting-twilio-credentials)
- [AWS SNS Configuration](#aws-sns-configuration)
  - [AWS IAM Policy](#aws-iam-policy)
  - [Getting AWS Credentials](#getting-aws-credentials)
- [Vonage (Nexmo) Configuration](#vonage-nexmo-configuration)
  - [Getting Vonage Credentials](#getting-vonage-credentials)
- [MessageBird Configuration](#messagebird-configuration)
  - [Getting MessageBird Credentials](#getting-messagebird-credentials)
- [Custom Provider Configuration](#custom-provider-configuration)
  - [Parameters](#parameters)
  - [Body Template](#body-template)
- [Using Multiple Providers](#using-multiple-providers)
- [BASIC Keyword Usage](#basic-keyword-usage)
  - [Basic SMS](#basic-sms)
  - [SMS with Priority](#sms-with-priority)
  - [SMS with Specific Provider](#sms-with-specific-provider)
  - [SMS with Error Handling](#sms-with-error-handling)
  - [Bulk SMS with Priority](#bulk-sms-with-priority)
  - [Priority-Based Routing Example](#priority-based-routing-example)
- [Phone Number Formats](#phone-number-formats)
  - [Formatting in BASIC](#formatting-in-basic)
- [Best Practices](#best-practices)
  - [1. Respect Opt-Out](#1-respect-opt-out)
  - [2. Message Length](#2-message-length)
  - [3. Rate Limiting](#3-rate-limiting)
  - [4. Secure Credentials](#4-secure-credentials)
- [Troubleshooting](#troubleshooting)
  - [Common Errors](#common-errors)
  - [Testing](#testing)
  - [Checking Delivery Status](#checking-delivery-status)
- [Summary](#summary)

## Overview

General Bots supports sending SMS messages through the `SEND SMS` keyword. The
provider is chosen per bot: the keyword reads `sms-provider` from the bot's
configuration row and falls back to `twilio` when it is unset; the third
argument of `SEND SMS` overrides it for one call. One provider is active at a
time — there is no fallback chain and no retry against a second provider.

Credentials are not CSV values: each provider's fields are rendered by the
Integrations app, saved through `PUT /api/bots/:id/integration-connections`, and
the secret-shaped fields are written to that connection's Vault entry
(`botintegrations/src/runtime_credentials.rs:76-125`). The `SEND SMS` keyword
still asks for the legacy key names and `runtime_credentials::read_legacy_key`
translates them, so a provider that is not connected fails with
"Twilio is not configured for this bot. Connect it in Integrations > Twilio."
(the name is the provider the call selected,
`botbasic_comms/src/keywords/sms/send_via_twilio.rs:7-20`).

The SMS system supports **priority levels** (`low`, `normal`, `high`, `urgent`)
that affect delivery routing and message handling based on the provider.

---

## Quick Start

### Minimal Configuration (Twilio)

1. Open **Integrations**, choose **Twilio**, and fill **Account SID**, **Auth
   Token** and **From Number** in the connect form.
2. Save with **Connect securely** — the Auth Token goes to the connection's Vault
   entry, the SID and the number to the connection row.
3. Leave `sms-provider` unset (it defaults to `twilio`) or set it to `twilio` in
   the bot's configuration row.

### Usage in BASIC

```basic
' Basic SMS (uses default priority)
SEND SMS "+15559876543", "Hello from General Bots!"

' SMS with priority
SEND SMS "+15559876543", "Urgent notification!", "urgent"

' SMS with provider and priority
SEND SMS "+15559876543", "Important message", "twilio", "high"
```

---

## Supported Providers

| Provider | Key | Best For | Priority Support |
|----------|-----|----------|------------------|
| Twilio | `twilio` | General purpose, global reach | Prefix tags |
| AWS SNS | `aws` or `aws_sns` | AWS ecosystem, high volume | SMSType routing |
| Vonage (Nexmo) | `vonage` or `nexmo` | Europe, competitive pricing | Flash messages |
| MessageBird | `messagebird` | Europe, omnichannel | Message class |

There is no `custom` provider value: an unrecognised name is treated as a webhook
name and reads `{name}-webhook-url` from the bot's configuration row, which no
form writes — see [Custom Provider Configuration](#custom-provider-configuration).

---

## Priority Levels

General Bots supports four priority levels for SMS messages:

| Priority | Description | Use Case |
|----------|-------------|----------|
| `low` | Non-urgent, promotional | Marketing, newsletters |
| `normal` | Standard delivery (default) | General notifications |
| `high` | Important, faster routing | Order confirmations, alerts |
| `urgent` | Critical, immediate delivery | Security codes, emergencies |

### Priority Behavior by Provider

| Provider | Low/Normal | High | Urgent |
|----------|------------|------|--------|
| **Twilio** | Standard delivery | `[HIGH]` prefix added | `[URGENT]` prefix added |
| **AWS SNS** | Promotional routing | Transactional routing | Transactional routing |
| **Vonage** | Standard delivery | Standard delivery | Flash message (class 0) |
| **MessageBird** | Standard delivery | Message class 1 | Flash message (class 0) |

### Default Priority Configuration

The default priority is `normal` when `sms-default-priority` is unset. Both routing
keys live in the bot's configuration row and are read by `SEND SMS`; no Settings
screen writes them yet
(`botbasic_comms/src/keywords/sms/register_send_sms_full_keyword.rs:196-220`).

---

## Twilio Configuration

Twilio is the default provider, offering reliable global SMS delivery.

### Required Parameters

| Integrations field | Description | Example |
|-----------|-------------|---------|
| **Account SID** (`account_sid`) | Your Twilio Account SID; stored on the connection row | `ACxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx` |
| **Auth Token** (`auth_token`) | Your Twilio Auth Token; stored in the connection's Vault entry | `your_auth_token` |
| **From Number** (`from_number`) | Your Twilio phone number; stored on the connection row | `+15551234567` |

`sms-provider` (`twilio`) is a separate key in the bot's configuration row, not a
connection field.

### Priority Handling

Twilio doesn't have native priority routing, so General Bots adds prefixes to high-priority messages:
- **High**: Message prefixed with `[HIGH]`
- **Urgent**: Message prefixed with `[URGENT]`

### Optional Parameters

None. The send posts `To`, `From` and `Body` to
`…/Accounts/{Account SID}/Messages.json`, so a Messaging Service SID and a status
callback URL are not read
(`botbasic_comms/src/keywords/sms/send_via_twilio.rs:38-68`).

### Complete Example

1. In **Integrations → Twilio**, fill `ACxxxxxxxx…` as the Account SID, the
   console Auth Token, and `+15551234567` as the From Number.
2. Save with **Connect securely**.
3. Set `sms-provider` to `twilio` and `sms-default-priority` to `normal` in the
   bot's configuration row.

### Getting Twilio Credentials

1. Sign up at [twilio.com](https://www.twilio.com)
2. Find your Account SID and Auth Token in the Console Dashboard
3. Purchase a phone number with SMS capabilities
4. Copy the phone number in E.164 format (+1XXXXXXXXXX)

---

## AWS SNS Configuration

Amazon SNS provides high-volume SMS delivery integrated with the AWS ecosystem.

### Required Parameters

| Integrations field | Description | Example |
|-----------|-------------|---------|
| **Access Key ID** (`access_key_id`) | AWS Access Key ID; stored in the connection's Vault entry | `AKIAIOSFODNN7EXAMPLE` |
| **Secret Access Key** (`secret_access_key`) | AWS Secret Access Key; stored in the connection's Vault entry | `wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY` |
| **Region** (`region`) | AWS Region; stored on the connection row | `us-east-1` |

`sms-provider` (`aws`, `aws_sns` or `sns`) is a separate key in the bot's
configuration row.

### Priority Handling

AWS SNS supports native priority routing via SMSType:
- **Low/Normal**: Uses `Promotional` SMSType (cost-optimized)
- **High/Urgent**: Uses `Transactional` SMSType (delivery-optimized)

Transactional messages have higher delivery rates and are prioritized by carriers.

### Optional Parameters

None. There is no sender-id key, and `aws-sns-message-type` is not read: the
`AWS.SNS.SMS.SMSType` attribute is derived from the priority — `high` and
`urgent` send `Transactional`, everything else `Promotional`
(`botbasic_comms/src/keywords/sms/send_via_twilio.rs:95-103`).

### Complete Example

1. In **Integrations → AWS**, fill the Access Key ID, Secret Access Key and
   `us-east-1`.
2. Save with **Connect securely**.
3. Set `sms-provider` to `aws` in the bot's configuration row.

### AWS IAM Policy

Ensure your IAM user has the following permissions:

```json
{
    "Version": "2012-10-17",
    "Statement": [
        {
            "Effect": "Allow",
            "Action": [
                "sns:Publish"
            ],
            "Resource": "*"
        }
    ]
}
```

### Getting AWS Credentials

1. Log into AWS Console
2. Go to IAM → Users → Create User
3. Attach the SNS publish policy
4. Create Access Key and save the credentials securely

---

## Vonage (Nexmo) Configuration

Vonage offers competitive pricing and strong European coverage.

### Required Parameters

| Integrations field | Description | Example |
|-----------|-------------|---------|
| **API Key** (`api_key`) | Vonage API Key; stored in the connection's Vault entry | `abcd1234` |
| **API Secret** (`api_secret`) | Vonage API Secret; stored in the connection's Vault entry | `AbCdEf123456` |
| **From Number** (`from_number`) | Sender number or name; stored on the connection row | `+15551234567` or `MyBot` |

`sms-provider` (`vonage` or `nexmo`) is a separate key in the bot's configuration
row.

### Priority Handling

Vonage supports message classes for priority:
- **Low/Normal/High**: Standard SMS delivery
- **Urgent**: Flash message (class 0) - displays immediately on screen without user interaction

### Optional Parameters

None. A delivery-receipt URL and a client reference are not configuration keys:
the send posts `api_key`, `api_secret`, `to`, `from` and `text` only
(`botbasic_comms/src/keywords/sms/send_via_twilio.rs:141-175`).

### Complete Example

1. In **Integrations → Vonage**, fill the API Key, API Secret and the sender
   number.
2. Save with **Connect securely**.
3. Set `sms-provider` to `vonage` in the bot's configuration row.

### Getting Vonage Credentials

1. Sign up at [vonage.com](https://www.vonage.com)
2. Find API Key and Secret in the Dashboard
3. Purchase a virtual number or use alphanumeric sender ID

---

## MessageBird Configuration

MessageBird provides omnichannel messaging with strong European presence.

### Required Parameters

| Integrations field | Description | Example |
|-----------|-------------|---------|
| **API Key** (`api_key`) | MessageBird Access Key; stored in the connection's Vault entry | `live_xxxxxxxxxxxxx` |
| **Originator** (`originator`) | Sender name or number; stored on the connection row | `+15551234567` |

`sms-provider` (`messagebird`) is a separate key in the bot's configuration row.

### Priority Handling

MessageBird supports message classes via typeDetails:
- **Low/Normal**: Standard SMS delivery
- **High**: Message class 1
- **Urgent**: Flash message (class 0) - displays immediately on screen

### Optional Parameters

None. A status-report URL, a validity and a gateway id are not configuration
keys: the send posts `originator`, `recipients` and `body`, plus
`typeDetails.class` for `high`/`urgent`
(`botbasic_comms/src/keywords/sms/send_via_twilio.rs:190-225`).

### Complete Example

1. In **Integrations → MessageBird**, fill the restricted Access Key and the
   originator.
2. Save with **Connect securely**.
3. Set `sms-provider` to `messagebird` in the bot's configuration row.

### Getting MessageBird Credentials

1. Sign up at [messagebird.com](https://www.messagebird.com)
2. Create an Access Key in the Developers section
3. Purchase a number or configure alphanumeric sender

---

## Custom Provider Configuration

An unrecognised `sms-provider` value is passed to `SmsProvider::Custom(name)`
(`botbasic_comms/src/keywords/sms/sms_priority.rs:23-33`), which posts the same
JSON payload to `{name}-webhook-url` and attaches `{name}-api-key` when present.
Both are read from the bot's configuration row by `ConfigManager`; no Settings
screen writes them, so this path is only usable by a deployment that seeds the
row itself. The URL must be HTTPS outside a development posture and is checked
against the SSRF guard before the request is built
(`send_via_twilio.rs:226-260`).

### Parameters

| Key | Description | Example |
|-----------|-------------|---------|
| `{webhook name}-webhook-url` | Destination of the POST | `https://sms.example.com/api/v1/send` |
| `{webhook name}-api-key` | Optional key, sent as `Authorization: Bearer <key>` | `abc123xyz` |

### Body Template

The payload is fixed; there is no body template setting:

| Field | Description |
|-------------|-------------|
| `to` | Recipient phone number |
| `message` | Message content |
| `provider` | The name given to `SEND SMS` |
| `priority` | Priority level (low, normal, high, urgent) |

### Complete Example

Name the webhook `custom` in the third argument of `SEND SMS` and seed
`custom-webhook-url` (and, when the receiver requires it, `custom-api-key`) in the
bot's configuration row.

The custom webhook receives a JSON payload:

```json
{
    "to": "+15551234567",
    "message": "Your message content",
    "provider": "custom",
    "priority": "high"
}
```

---

## Using Multiple Providers

There is no fan-out and no fallback: `SEND SMS` calls the provider that
`sms-provider` names (or the one in its third argument) and reports the failure
when that call fails. A second provider is reached only by calling `SEND SMS`
again with its name
(`botbasic_comms/src/keywords/sms/register_send_sms_full_keyword.rs:196-260`).

Credentials for every provider can be connected at the same time — each is a
separate Integrations connection — but only the selected one is called.

---

## BASIC Keyword Usage

### Basic SMS

```basic
' Send SMS using default provider and priority
SEND SMS "+15559876543", "Your order has shipped!"
```

### SMS with Priority

```basic
' Send urgent notification
SEND SMS "+15559876543", "Security alert: New login detected!", "urgent"

' Send low-priority promotional message
SEND SMS "+15559876543", "Check out our weekend sale!", "low"
```

### SMS with Specific Provider

```basic
' Use AWS for transactional messages with high priority
SEND SMS "+15559876543", "Your verification code is 123456", "aws", "high"
```

### SMS with Error Handling

```basic
result = SEND SMS customer_phone, "Your appointment is tomorrow at " + appointment_time, "high"

IF NOT result.success THEN
    PRINT "SMS failed: " + result.error
    ' Fallback to email
    SEND MAIL customer_email, "Appointment Reminder", 
        "Your appointment is tomorrow at " + appointment_time, []
ELSE
    TALK "Reminder sent! ID: " + result.message_id
END IF
```

### Bulk SMS with Priority

```basic
customers = FIND "customers.csv", "notify_sms = true"

sent = 0
failed = 0

FOR EACH customer IN customers
    ' Use low priority for promotional bulk messages
    result = SEND SMS customer.phone, "Flash sale! 20% off today only.", "low"
    
    IF result.success THEN
        sent = sent + 1
    ELSE
        PRINT "Failed to send to " + customer.phone + ": " + result.error
        failed = failed + 1
    END IF
    
    WAIT 0.5  ' Rate limiting
NEXT

TALK "Sent " + sent + " messages, " + failed + " failed"
```

### Priority-Based Routing Example

```basic
' Route based on message urgency
SUB send_with_priority(phone, message, urgency)
    SELECT CASE urgency
        CASE "critical"
            result = SEND SMS phone, message, "urgent"
        CASE "important"
            result = SEND SMS phone, message, "high"
        CASE "promotional"
            result = SEND SMS phone, message, "low"
        CASE ELSE
            result = SEND SMS phone, message, "normal"
    END SELECT
    
    RETURN result
END SUB

' Usage
send_with_priority(customer.phone, "Your 2FA code: 123456", "critical")
send_with_priority(customer.phone, "Check out our sale!", "promotional")
```

---

## Phone Number Formats

Always use E.164 format for phone numbers:

| Country | Format | Example |
|---------|--------|---------|
| USA/Canada | +1XXXXXXXXXX | +15551234567 |
| UK | +44XXXXXXXXXX | +447911123456 |
| Brazil | +55XXXXXXXXXXX | +5511987654321 |
| Germany | +49XXXXXXXXXXX | +491512345678 |
| India | +91XXXXXXXXXX | +919876543210 |

### Formatting in BASIC

```basic
' Clean and format phone number
phone = REPLACE(raw_phone, " ", "")
phone = REPLACE(phone, "-", "")
phone = REPLACE(phone, "(", "")
phone = REPLACE(phone, ")", "")

IF NOT phone LIKE "+*" THEN
    phone = "+1" + phone  ' Assume US if no country code
END IF

SEND SMS phone, message
```

---

## Best Practices

### 1. Respect Opt-Out

```basic
' Check opt-out status before sending
customer = FIND "customers", "phone = '" + phone + "'"

IF customer.sms_opt_out = true THEN
    PRINT "Customer has opted out of SMS"
    RETURN
END IF

SEND SMS phone, message
```

### 2. Message Length

- Standard SMS: 160 characters (GSM-7 encoding)
- Unicode SMS: 70 characters
- Longer messages are split and may incur additional charges

```basic
' Check message length
IF LEN(message) > 160 THEN
    PRINT "Warning: Message will be split into multiple SMS"
END IF
```

### 3. Rate Limiting

Most providers have rate limits. Implement delays for bulk sending:

```basic
FOR EACH recipient IN recipients
    SEND SMS recipient.phone, message
    WAIT 0.5  ' 2 messages per second max
NEXT
```

### 4. Secure Credentials

Never hardcode credentials. Connect the provider in **Integrations**: the Auth
Token, API Secret and AWS secret are written to that connection's Vault entry and
never returned to the browser again. A script reading a credential will not find
one.

---

## Troubleshooting

### Common Errors

| Error | Cause | Solution |
|-------|-------|----------|
| `INVALID_PHONE_NUMBER` | Wrong format | Use E.164 format (+1XXXXXXXXXX) |
| `AUTHENTICATION_ERROR` | Bad credentials | Re-connect the provider in Integrations so the secret is rewritten |
| `INSUFFICIENT_FUNDS` | Account balance low | Top up provider account |
| `RATE_LIMIT_EXCEEDED` | Too many requests | Add delays between messages |
| `UNREGISTERED_PHONE` | Number not active | Verify recipient number |
| `CARRIER_BLOCKED` | Carrier filtering | Contact provider support |
| `Twilio is not configured for this bot` | the Twilio connection is missing or inactive | Connect Twilio in Integrations; the message names the provider |

### Testing

Use provider test numbers during development, for example Twilio's magic numbers:
`+15005550006` is valid, `+15005550001` is invalid and `+15005550009` cannot be
routed.

### Checking Delivery Status

The send path reads the provider's response (the message sid) and does not
subscribe to delivery-status callbacks, so delivery reports are read in the
provider's own dashboard.

---

## Related Documentation

- [SEND SMS Keyword](../04-basic-scripting/keyword-sms.md) — BASIC keyword reference
- [Universal Messaging](../04-basic-scripting/universal-messaging.md) — Multi-channel messaging
- [Secrets Management](./secrets-management.md) — Secure credential storage
- [WhatsApp Channel](../06-channels/whatsapp-channel.md) — WhatsApp setup guide
- [Teams Channel](../06-channels/teams-channel.md) — Microsoft Teams setup (owned by the Channels chapter)

---

## Summary

SMS messaging in General Bots supports multiple providers with a unified interface and priority levels. Connect the provider in **Integrations**, leave `sms-provider` unset to use `twilio` (or set it to the provider you connected), then use the `SEND SMS` keyword in your BASIC scripts.

Priority levels allow you to:
- Use `low` for cost-effective promotional messages
- Use `normal` for standard notifications
- Use `high` for important transactional messages
- Use `urgent` for critical time-sensitive alerts

There is no fallback provider: a failed send is reported to the script, which
decides whether to retry or to reach the user another way.
