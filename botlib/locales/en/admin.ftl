# =============================================================================
# General Bots - Admin Translations (English)
# =============================================================================
# Administrative interface translations for the GB Admin Panel
# =============================================================================

# -----------------------------------------------------------------------------
# Admin Navigation & Dashboard
# -----------------------------------------------------------------------------
admin-title = Administration
admin-dashboard = Admin Dashboard
admin-overview = Overview
admin-welcome = Welcome to the Admin Panel

admin-nav-dashboard = Dashboard
admin-nav-users = Users
admin-nav-bots = Bots
admin-nav-tenants = Tenants
admin-nav-settings = Settings
admin-nav-logs = Logs
admin-nav-analytics = Analytics
admin-nav-security = Security
admin-nav-integrations = Integrations
admin-nav-billing = Billing
admin-nav-support = Support
admin-nav-groups = Groups
admin-nav-dns = DNS
admin-nav-system = System

# -----------------------------------------------------------------------------
# Admin Quick Actions
# -----------------------------------------------------------------------------
admin-quick-actions = Quick Actions
admin-create-user = Create User
admin-create-group = Create Group
admin-register-dns = Register DNS
admin-recent-activity = Recent Activity
admin-system-health = System Health

# -----------------------------------------------------------------------------
# User Management
# -----------------------------------------------------------------------------
admin-users-title = User Management
admin-users-list = User List
admin-users-add = Add User
admin-users-edit = Edit User
admin-users-delete = Delete User
admin-users-search = Search users...
admin-users-filter = Filter Users
admin-users-export = Export Users
admin-users-import = Import Users
admin-users-total = Total Users
admin-users-active = Active Users
admin-users-inactive = Inactive Users
admin-users-suspended = Suspended Users
admin-users-pending = Pending Verification
admin-users-last-login = Last Login
admin-users-created = Created
admin-users-role = Role
admin-users-status = Status
admin-users-actions = Actions
admin-users-no-users = No users found
admin-users-confirm-delete = Are you sure you want to delete this user?
admin-users-deleted = User deleted successfully
admin-users-saved = User saved successfully
admin-users-invite = Invite User
admin-users-invite-sent = Invitation sent successfully
admin-users-bulk-actions = Bulk Actions
admin-users-select-all = Select All
admin-users-deselect-all = Deselect All

# User Details
admin-user-details = User Details
admin-user-profile = Profile
admin-user-email = Email
admin-user-name = Name
admin-user-phone = Phone
admin-user-avatar = Avatar
admin-user-timezone = Timezone
admin-user-language = Language
admin-user-role-admin = Administrator
admin-user-role-manager = Manager
admin-user-role-user = User
admin-user-role-viewer = Viewer
admin-user-status-active = Active
admin-user-status-inactive = Inactive
admin-user-status-suspended = Suspended
admin-user-status-pending = Pending
admin-user-permissions = Permissions
admin-user-activity = Activity Log
admin-user-sessions = Active Sessions
admin-user-terminate-session = Terminate Session
admin-user-terminate-all = Terminate All Sessions
admin-user-reset-password = Reset Password
admin-user-force-logout = Force Logout
admin-user-enable-2fa = Enable 2FA
admin-user-disable-2fa = Disable 2FA

# -----------------------------------------------------------------------------
# Group Management
# -----------------------------------------------------------------------------
admin-groups-title = Group Management
admin-groups-subtitle = Manage groups, members, and permissions
admin-groups-list = Group List
admin-groups-add = Add Group
admin-groups-create = Create Group
admin-groups-edit = Edit Group
admin-groups-delete = Delete Group
admin-groups-search = Search groups...
admin-groups-filter = Filter Groups
admin-groups-total = Total Groups
admin-groups-active = Active Groups
admin-groups-no-groups = No groups found
admin-groups-confirm-delete = Are you sure you want to delete this group?
admin-groups-deleted = Group deleted successfully
admin-groups-saved = Group saved successfully
admin-groups-created = Group created successfully
admin-groups-loading = Loading groups...

# Group Details
admin-group-details = Group Details
admin-group-name = Group Name
admin-group-description = Description
admin-group-visibility = Visibility
admin-group-visibility-public = Public
admin-group-visibility-private = Private
admin-group-visibility-hidden = Hidden
admin-group-join-policy = Join Policy
admin-group-join-invite = Invite Only
admin-group-join-request = Request to Join
admin-group-join-open = Open
admin-group-members = Members
admin-group-member-count = { $count ->
    [one] { $count } member
   *[other] { $count } members
}
admin-group-add-member = Add Member
admin-group-remove-member = Remove Member
admin-group-permissions = Permissions
admin-group-settings = Settings
admin-group-analytics = Analytics
admin-group-overview = Overview

# Group View Modes
admin-groups-view-grid = Grid View
admin-groups-view-list = List View
admin-groups-all-visibility = All Visibility

# -----------------------------------------------------------------------------
# DNS Management
# -----------------------------------------------------------------------------
admin-dns-title = DNS Management
admin-dns-subtitle = Register and manage DNS hostnames for your bots
admin-dns-register = Register Hostname
admin-dns-registered = Registered Hostnames
admin-dns-search = Search hostnames...
admin-dns-refresh = Refresh
admin-dns-loading = Loading DNS records...
admin-dns-no-records = No DNS records found
admin-dns-confirm-delete = Are you sure you want to remove this hostname?
admin-dns-deleted = Hostname removed successfully
admin-dns-saved = DNS record saved successfully
admin-dns-created = Hostname registered successfully

# DNS Form Fields
admin-dns-hostname = Hostname
admin-dns-hostname-placeholder = mybot.example.com
admin-dns-hostname-help = Enter the full domain name you want to register
admin-dns-record-type = Record Type
admin-dns-record-type-a = A (IPv4)
admin-dns-record-type-aaaa = AAAA (IPv6)
admin-dns-record-type-cname = CNAME
admin-dns-ttl = TTL (seconds)
admin-dns-ttl-5min = 5 minutes (300)
admin-dns-ttl-1hour = 1 hour (3600)
admin-dns-ttl-1day = 1 day (86400)
admin-dns-target = Target/IP Address
admin-dns-target-placeholder-ipv4 = 192.168.1.1
admin-dns-target-placeholder-ipv6 = 2001:db8::1
admin-dns-target-placeholder-cname = target.example.com
admin-dns-target-help-a = Enter the IPv4 address to point to
admin-dns-target-help-aaaa = Enter the IPv6 address to point to
admin-dns-target-help-cname = Enter the target domain name
admin-dns-auto-ssl = Automatically provision SSL certificate

# DNS Table Headers
admin-dns-col-hostname = Hostname
admin-dns-col-type = Type
admin-dns-col-target = Target
admin-dns-col-ttl = TTL
admin-dns-col-ssl = SSL
admin-dns-col-status = Status
admin-dns-col-actions = Actions

# DNS Status
admin-dns-status-active = Active
admin-dns-status-pending = Pending
admin-dns-status-error = Error
admin-dns-ssl-enabled = SSL Enabled
admin-dns-ssl-disabled = No SSL
admin-dns-ssl-pending = SSL Pending

# DNS Info Cards
admin-dns-help-title = DNS Configuration Help
admin-dns-help-a-record = A Record
admin-dns-help-a-record-desc = Maps a domain name to an IPv4 address. Use this to point your hostname directly to a server IP.
admin-dns-help-aaaa-record = AAAA Record
admin-dns-help-aaaa-record-desc = Maps a domain name to an IPv6 address. Similar to A record but for IPv6 connectivity.
admin-dns-help-cname-record = CNAME Record
admin-dns-help-cname-record-desc = Creates an alias from one domain to another. Useful for pointing subdomains to your main domain.
admin-dns-help-ssl = SSL/TLS
admin-dns-help-ssl-desc = Automatically provisions Let's Encrypt certificates for secure HTTPS connections.

# DNS Edit/Remove Modals
admin-dns-edit-title = Edit DNS Record
admin-dns-remove-title = Remove Hostname
admin-dns-remove-warning = This will delete the DNS record and any associated SSL certificates. The hostname will no longer resolve.

# -----------------------------------------------------------------------------
# Bot Management
# -----------------------------------------------------------------------------
admin-bots-title = Bot Management
admin-bots-list = Bot List
admin-bots-add = Add Bot
admin-bots-edit = Edit Bot
admin-bots-delete = Delete Bot
admin-bots-search = Search bots...
admin-bots-filter = Filter Bots
admin-bots-total = Total Bots
admin-bots-active = Active Bots
admin-bots-inactive = Inactive Bots
admin-bots-draft = Draft Bots
admin-bots-published = Published Bots
admin-bots-no-bots = No bots found
admin-bots-confirm-delete = Are you sure you want to delete this bot?
admin-bots-deleted = Bot deleted successfully
admin-bots-saved = Bot saved successfully
admin-bots-duplicate = Duplicate Bot
admin-bots-export = Export Bot
admin-bots-import = Import Bot
admin-bots-publish = Publish
admin-bots-unpublish = Unpublish
admin-bots-test = Test Bot
admin-bots-logs = Bot Logs
admin-bots-analytics = Bot Analytics
admin-bots-conversations = Conversations
admin-bots-templates = Templates
admin-bots-dialogs = Dialogs
admin-bots-knowledge-base = Knowledge Base

# Bot Details
admin-bot-details = Bot Details
admin-bot-name = Bot Name
admin-bot-description = Description
admin-bot-avatar = Bot Avatar
admin-bot-language = Language
admin-bot-timezone = Timezone
admin-bot-greeting = Greeting Message
admin-bot-fallback = Fallback Message
admin-bot-channels = Channels
admin-bot-channel-web = Web Chat
admin-bot-channel-whatsapp = WhatsApp
admin-bot-channel-telegram = Telegram
admin-bot-channel-slack = Slack
admin-bot-channel-teams = Microsoft Teams
admin-bot-channel-email = Email
admin-bot-model = AI Model
admin-bot-temperature = Temperature
admin-bot-max-tokens = Max Tokens
admin-bot-system-prompt = System Prompt

# -----------------------------------------------------------------------------
# Tenant Management
# -----------------------------------------------------------------------------
admin-tenants-title = Tenant Management
admin-tenants-list = Tenant List
admin-tenants-add = Add Tenant
admin-tenants-edit = Edit Tenant
admin-tenants-delete = Delete Tenant
admin-tenants-search = Search tenants...
admin-tenants-total = Total Tenants
admin-tenants-active = Active Tenants
admin-tenants-suspended = Suspended Tenants
admin-tenants-trial = Trial Tenants
admin-tenants-no-tenants = No tenants found
admin-tenants-confirm-delete = Are you sure you want to delete this tenant?
admin-tenants-deleted = Tenant deleted successfully
admin-tenants-saved = Tenant saved successfully

# Tenant Details
admin-tenant-details = Tenant Details
admin-tenant-name = Tenant Name
admin-tenant-domain = Domain
admin-tenant-plan = Plan
admin-tenant-plan-free = Free
admin-tenant-plan-starter = Starter
admin-tenant-plan-professional = Professional
admin-tenant-plan-enterprise = Enterprise
admin-tenant-users = Users
admin-tenant-bots = Bots
admin-tenant-storage = Storage Used
admin-tenant-api-calls = API Calls
admin-tenant-limits = Usage Limits
admin-tenant-billing = Billing Info

# -----------------------------------------------------------------------------
# System Settings
# -----------------------------------------------------------------------------
admin-settings-title = System Settings
admin-settings-general = General Settings
admin-settings-security = Security Settings
admin-settings-email = Email Settings
admin-settings-storage = Storage Settings
admin-settings-integrations = Integrations
admin-settings-api = API Settings
admin-settings-appearance = Appearance
admin-settings-localization = Localization
admin-settings-notifications = Notifications
admin-settings-backup = Backup & Restore
admin-settings-maintenance = Maintenance Mode
admin-settings-saved = Settings saved successfully
admin-settings-reset = Reset to Defaults
admin-settings-confirm-reset = Are you sure you want to reset all settings to defaults?

# General Settings
admin-settings-site-name = Site Name
admin-settings-site-url = Site URL
admin-settings-admin-email = Admin Email
admin-settings-support-email = Support Email
admin-settings-default-language = Default Language
admin-settings-default-timezone = Default Timezone
admin-settings-date-format = Date Format
admin-settings-time-format = Time Format
admin-settings-currency = Currency

# Email Settings
admin-settings-smtp-host = SMTP Host
admin-settings-smtp-port = SMTP Port
admin-settings-smtp-user = SMTP Username
admin-settings-smtp-password = SMTP Password
admin-settings-smtp-encryption = Encryption
admin-settings-smtp-from-name = From Name
admin-settings-smtp-from-email = From Email
admin-settings-smtp-test = Send Test Email
admin-settings-smtp-test-success = Test email sent successfully
admin-settings-smtp-test-failed = Failed to send test email

# Storage Settings
admin-settings-storage-provider = Storage Provider
admin-settings-storage-local = Local Storage
admin-settings-storage-s3 = Amazon S3
admin-settings-storage-otterio = OtterIO
admin-settings-storage-gcs = Google Cloud Storage
admin-settings-storage-azure = Azure Blob Storage
admin-settings-storage-bucket = Bucket Name
admin-settings-storage-region = Region
admin-settings-storage-access-key = Access Key
admin-settings-storage-secret-key = Secret Key
admin-settings-storage-endpoint = Endpoint URL

# -----------------------------------------------------------------------------
# System Logs
# -----------------------------------------------------------------------------
admin-logs-title = System Logs
admin-logs-search = Search logs...
admin-logs-filter-level = Filter by Level
admin-logs-filter-source = Filter by Source
admin-logs-filter-date = Filter by Date
admin-logs-level-all = All Levels
admin-logs-level-debug = Debug
admin-logs-level-info = Info
admin-logs-level-warning = Warning
admin-logs-level-error = Error
admin-logs-level-critical = Critical
admin-logs-export = Export Logs
admin-logs-clear = Clear Logs
admin-logs-confirm-clear = Are you sure you want to clear all logs?
admin-logs-cleared = Logs cleared successfully
admin-logs-no-logs = No logs found
admin-logs-refresh = Refresh
admin-logs-auto-refresh = Auto Refresh
admin-logs-timestamp = Timestamp
admin-logs-level = Level
admin-logs-source = Source
admin-logs-message = Message
admin-logs-details = Details

# -----------------------------------------------------------------------------
# Analytics
# -----------------------------------------------------------------------------
admin-analytics-title = Analytics
admin-analytics-overview = Overview
admin-analytics-users = User Analytics
admin-analytics-bots = Bot Analytics
admin-analytics-conversations = Conversation Analytics
admin-analytics-performance = Performance
admin-analytics-period = Time Period
admin-analytics-period-today = Today
admin-analytics-period-week = This Week
admin-analytics-period-month = This Month
admin-analytics-period-quarter = This Quarter
admin-analytics-period-year = This Year
admin-analytics-period-custom = Custom Range
admin-analytics-export = Export Report
admin-analytics-total-users = Total Users
admin-analytics-new-users = New Users
admin-analytics-active-users = Active Users
admin-analytics-total-bots = Total Bots
admin-analytics-active-bots = Active Bots
admin-analytics-total-conversations = Total Conversations
admin-analytics-avg-response-time = Avg Response Time
admin-analytics-satisfaction-rate = Satisfaction Rate
admin-analytics-resolution-rate = Resolution Rate

# -----------------------------------------------------------------------------
# Security
# -----------------------------------------------------------------------------
admin-security-title = Security
admin-security-overview = Security Overview
admin-security-audit-log = Audit Log
admin-security-login-attempts = Login Attempts
admin-security-blocked-ips = Blocked IPs
admin-security-api-keys = API Keys
admin-security-webhooks = Webhooks
admin-security-cors = CORS Settings
admin-security-rate-limiting = Rate Limiting
admin-security-encryption = Encryption
admin-security-2fa = Two-Factor Authentication
admin-security-sso = Single Sign-On
admin-security-password-policy = Password Policy

# API Keys
admin-api-keys-title = API Keys
admin-api-keys-add = Create API Key
admin-api-keys-name = Key Name
admin-api-keys-key = API Key
admin-api-keys-secret = Secret Key
admin-api-keys-created = Created
admin-api-keys-last-used = Last Used
admin-api-keys-expires = Expires
admin-api-keys-never = Never
admin-api-keys-revoke = Revoke
admin-api-keys-confirm-revoke = Are you sure you want to revoke this API key?
admin-api-keys-revoked = API key revoked successfully
admin-api-keys-created-success = API key created successfully
admin-api-keys-copy = Copy to Clipboard
admin-api-keys-copied = Copied!
admin-api-keys-warning = Make sure to copy your API key now. You won't be able to see it again!

# -----------------------------------------------------------------------------
# Billing
# -----------------------------------------------------------------------------
admin-billing-title = Billing
admin-billing-overview = Billing Overview
admin-billing-current-plan = Current Plan
admin-billing-usage = Usage
admin-billing-invoices = Invoices
admin-billing-payment-methods = Payment Methods
admin-billing-upgrade = Upgrade Plan
admin-billing-downgrade = Downgrade Plan
admin-billing-cancel = Cancel Subscription
admin-billing-invoice-date = Invoice Date
admin-billing-invoice-amount = Amount
admin-billing-invoice-status = Status
admin-billing-invoice-paid = Paid
admin-billing-invoice-pending = Pending
admin-billing-invoice-overdue = Overdue
admin-billing-invoice-download = Download Invoice

# -----------------------------------------------------------------------------
# Backup & Restore
# -----------------------------------------------------------------------------
admin-backup-title = Backup & Restore
admin-backup-create = Create Backup
admin-backup-restore = Restore Backup
admin-backup-schedule = Schedule Backups
admin-backup-list = Backup History
admin-backup-name = Backup Name
admin-backup-size = Size
admin-backup-created = Created
admin-backup-download = Download
admin-backup-delete = Delete
admin-backup-confirm-restore = Are you sure you want to restore this backup? This will overwrite current data.
admin-backup-confirm-delete = Are you sure you want to delete this backup?
admin-backup-in-progress = Backup in progress...
admin-backup-completed = Backup completed successfully
admin-backup-failed = Backup failed
admin-backup-restore-in-progress = Restore in progress...
admin-backup-restore-completed = Restore completed successfully
admin-backup-restore-failed = Restore failed

# -----------------------------------------------------------------------------
# Maintenance Mode
# -----------------------------------------------------------------------------
admin-maintenance-title = Maintenance Mode
admin-maintenance-enable = Enable Maintenance Mode
admin-maintenance-disable = Disable Maintenance Mode
admin-maintenance-status = Current Status
admin-maintenance-active = Maintenance mode is active
admin-maintenance-inactive = Maintenance mode is inactive
admin-maintenance-message = Maintenance Message
admin-maintenance-default-message = We are currently performing scheduled maintenance. Please check back soon.
admin-maintenance-allowed-ips = Allowed IP Addresses
admin-maintenance-confirm-enable = Are you sure you want to enable maintenance mode? Users will not be able to access the system.

# -----------------------------------------------------------------------------
# Common Admin UI Elements
# -----------------------------------------------------------------------------
admin-required = Required
admin-optional = Optional
admin-loading = Loading...
admin-saving = Saving...
admin-deleting = Deleting...
admin-confirm = Confirm
admin-cancel = Cancel
admin-save = Save
admin-create = Create
admin-update = Update
admin-delete = Delete
admin-edit = Edit
admin-view = View
admin-close = Close
admin-back = Back
admin-next = Next
admin-previous = Previous
admin-refresh = Refresh
admin-export = Export
admin-import = Import
admin-search = Search
admin-filter = Filter
admin-clear = Clear
admin-select = Select
admin-select-all = Select All
admin-deselect-all = Deselect All
admin-actions = Actions
admin-more-actions = More Actions
admin-no-data = No data available
admin-error = An error occurred
admin-success = Success
admin-warning = Warning
admin-info = Information

# Table Pagination
admin-showing = Showing { $from } to { $to } of { $total } results
admin-page = Page { $current } of { $total }
admin-items-per-page = Items per page
admin-go-to-page = Go to page

# Bulk Actions
admin-bulk-delete = Delete Selected
admin-bulk-export = Export Selected
admin-bulk-activate = Activate Selected
admin-bulk-deactivate = Deactivate Selected
admin-selected-count = { $count ->
    [one] { $count } item selected
   *[other] { $count } items selected
}


# ── Settings navigation (issue #1304) ──────────────────────────────
# The settings sidebar referenced these ids directly; without them the menu
# rendered the raw key instead of the label ("[id] instead of real text").
admin-audit = Audit Log
admin-audit-subtitle = System activity trail
admin-users = Users
admin-users-subtitle = People with access to this workspace
admin-groups = Groups
admin-bots = Bots
admin-bots-subtitle = Manage assistant bots
admin-dns = DNS


# ── #2307 Users & Groups dialogs / status regions ──────────────────
admin-add-user = Add User
admin-add-group = Add Group
admin-search-users = Search users...
admin-search-groups = Search groups...
admin-confirm-title = Confirm action
admin-confirm-accept = Confirm
admin-col-user = User
admin-col-email = Email
admin-col-organization = Organization
admin-col-roles = Roles
admin-col-status = Status
admin-col-actions = Actions
admin-status-active = Active
admin-status-inactive = Inactive
admin-action-edit = Edit
admin-action-delete = Delete
admin-view-members = View Members
admin-members-suffix = members
admin-creating = Creating…
admin-user-created = User created and added to organization
admin-group-created = Group created successfully
admin-user-deleted = User deleted
admin-group-deleted = Group deleted
admin-member-removed = Member removed
admin-confirm-delete-user = Delete this user?
admin-confirm-delete-group = Delete this group?
admin-confirm-remove-member = Remove member?
admin-failed-load-users = Failed to load users.
admin-failed-load-groups = Failed to load groups.
admin-failed-create-user = Failed to create user.
admin-failed-create-group = Failed to create group.
admin-no-users = No users found
admin-no-groups = No groups found

# semantic i18n key (#2542)
admin-org-switch-title = Switch Organization

# semantic i18n key (#2542)
admin-org-create-new-title = Create New Organization

# semantic i18n key (#2542)
admin-org-name-label = Organization Name

# semantic i18n key (#2542)
admin-org-url-slug-label = URL Slug

# semantic i18n key (#2542)
admin-org-slug-preview = organization-slug

# semantic i18n key (#2542)
admin-org-plan-label = Plan

# semantic i18n key (#2542)
admin-org-plan-free = Free

# semantic i18n key (#2542)
admin-org-plan-starter = Starter

# semantic i18n key (#2542)
admin-org-create-btn = Create Organization

# semantic i18n key (#2542)
admin-filter-all-roles = All Roles

# semantic i18n key (#2542)
admin-user-role-moderator = Moderator

# semantic i18n key (#2542)
admin-filter-all-status = All Status

# semantic i18n key (#2542)
admin-users-last-active = Last Active

# semantic i18n key (#2542)
admin-users-loading = Loading users...

# semantic i18n key (#2542)
admin-users-create-new = Create New User

# semantic i18n key (#2542)
admin-users-send-welcome-email = Send welcome email

# semantic i18n key (#2542)
admin-users-require-password-change = Require password change on first login

# semantic i18n key (#2542)
admin-users-delete-warning = This action cannot be undone. All user data will be permanently removed.

# semantic i18n key (#2542)
accounts-subtitle = Manage your social media and messaging channel integrations

# semantic i18n key (#2542)
accounts-channel-facebook = Facebook

# semantic i18n key (#2542)
accounts-channel-twitter-x = Twitter / X

# semantic i18n key (#2542)
accounts-channel-bluesky = Bluesky

# semantic i18n key (#2542)
accounts-channel-threads = Threads

# semantic i18n key (#2542)
accounts-channel-tiktok = TikTok

# semantic i18n key (#2542)
accounts-channel-youtube = YouTube

# semantic i18n key (#2542)
accounts-channel-pinterest = Pinterest

# semantic i18n key (#2542)
accounts-channel-reddit = Reddit

# semantic i18n key (#2542)
accounts-channel-snapchat = Snapchat

# semantic i18n key (#2542)
accounts-messaging = Messaging

# semantic i18n key (#2542)
accounts-channel-whatsapp-business = WhatsApp Business

# semantic i18n key (#2542)
accounts-channel-twilio-sms = Twilio SMS

# semantic i18n key (#2542)
accounts-channel-wechat = WeChat

# semantic i18n key (#2542)
accounts-channel-gmail-google-workspace = Gmail / Google Workspace

# semantic i18n key (#2542)
accounts-channel-outlook-office-365 = Outlook / Office 365

# semantic i18n key (#2542)
accounts-channel-custom-smtp = Custom SMTP

# semantic i18n key (#2542)
accounts-redirecting-authorization = Redirecting to authorization...

# semantic i18n key (#2542)
accounts-configure-smtp-server = Configure SMTP Server

# semantic i18n key (#2542)
accounts-save-configuration = Save Configuration

# semantic i18n key (#2542)
accounts-account-details = Account Details

# semantic i18n key (#2542)
accounts-connection-status = Connection Status

# semantic i18n key (#2542)
accounts-sample-username = @username

# semantic i18n key (#2542)
accounts-sample-connected-since = January 15, 2025

# semantic i18n key (#2542)
accounts-permissions = Permissions

# semantic i18n key (#2542)
admin-groups-hidden = Hidden

# semantic i18n key (#2542)
admin-groups-detail-title = Group Details

# semantic i18n key (#2542)
admin-groups-tab-overview = Overview

# semantic i18n key (#2542)
admin-groups-tab-members = Members

# semantic i18n key (#2542)
admin-groups-tab-permissions = Permissions

# semantic i18n key (#2542)
admin-groups-tab-kbs = Knowledge Bases

# semantic i18n key (#2542)
admin-groups-create-title = Create New Group

# semantic i18n key (#2542)
admin-groups-visibility = Visibility

# semantic i18n key (#2542)
admin-groups-join-policy = Join Policy

# semantic i18n key (#2542)
admin-groups-invite-only = Invite Only

# semantic i18n key (#2542)
admin-groups-request-join = Request to Join

# semantic i18n key (#2542)
admin-groups-allow-member-invite = Allow members to invite others

# semantic i18n key (#2542)
admin-groups-enable-chat = Enable group chat

# semantic i18n key (#2542)
admin-groups-add-members = Add Members

# semantic i18n key (#2542)
admin-groups-search-users = Search Users

# semantic i18n key (#2542)
admin-groups-selected-users = Selected Users

# semantic i18n key (#2542)
admin-groups-no-users-selected = No users selected

# semantic i18n key (#2542)
admin-groups-role-member = Member

# semantic i18n key (#2542)
admin-groups-role-moderator = Moderator

# semantic i18n key (#2542)
admin-groups-send-invites = Send Invites

# semantic i18n key (#2542)
admin-groups-email-addresses = Email Addresses

# semantic i18n key (#2542)
admin-groups-emails-help = Enter one email address per line

# semantic i18n key (#2542)
admin-groups-personal-message-optional = Personal Message (optional)

# semantic i18n key (#2542)
admin-groups-delete-warning = This will remove all members and delete all group data. This action cannot be undone.

# semantic i18n key (#2542)
admin-billing-dashboard-title = Billing Dashboard

# semantic i18n key (#2542)
admin-billing-dashboard-subtitle = Comprehensive analytics and insights for your organization's billing and usage

# semantic i18n key (#2542)
admin-billing-dashboard-current-period = Current Period

# semantic i18n key (#2542)
admin-billing-dashboard-year-to-date = Year to Date

# semantic i18n key (#2542)
admin-billing-dashboard-current-spending = Current Spending

# semantic i18n key (#2542)
admin-billing-dashboard-quota-utilization = Quota Utilization

# semantic i18n key (#2542)
admin-billing-dashboard-average-quotas = Average across all quotas

# semantic i18n key (#2542)
admin-billing-dashboard-api-calls = API Calls

# semantic i18n key (#2542)
admin-billing-dashboard-storage-used = Storage Used

# semantic i18n key (#2542)
admin-billing-dashboard-spending-trends = Spending Trends

# semantic i18n key (#2542)
admin-billing-dashboard-daily = Daily

# semantic i18n key (#2542)
admin-billing-dashboard-weekly = Weekly

# semantic i18n key (#2542)
admin-billing-dashboard-cost-breakdown = Cost Breakdown by Service

# semantic i18n key (#2542)
admin-billing-dashboard-quota-management = Quota Management

# semantic i18n key (#2542)
admin-billing-dashboard-team-members = Team Members

# semantic i18n key (#2542)
admin-billing-dashboard-no-alerts = No alerts configured

# semantic i18n key (#2542)
admin-billing-dashboard-usage-by-bot = Usage by Bot

# semantic i18n key (#2542)
admin-billing-dashboard-bot-customer-support = Customer Support Bot

# semantic i18n key (#2542)
admin-billing-dashboard-bot-cs-01 = bot_cs_01

# semantic i18n key (#2542)
admin-billing-dashboard-bot-sales-assistant = Sales Assistant

# semantic i18n key (#2542)
admin-billing-dashboard-bot-sa-01 = bot_sa_01

# semantic i18n key (#2542)
admin-billing-dashboard-bot-hr-assistant = HR Assistant

# semantic i18n key (#2542)
admin-billing-dashboard-bot-hr-01 = bot_hr_01

# semantic i18n key (#2542)
admin-billing-dashboard-bot-it-helpdesk = IT Helpdesk

# semantic i18n key (#2542)
admin-billing-dashboard-bot-it-01 = bot_it_01

# semantic i18n key (#2542)
admin-billing-dashboard-recent-invoices = Recent Invoices

# semantic i18n key (#2542)
admin-billing-dashboard-alerts = Billing Alerts

# semantic i18n key (#2542)
admin-billing-dashboard-invoice-generated-january = Invoice generated for January

# semantic i18n key (#2542)
admin-billing-dashboard-quota-settings = Quota Settings

# semantic i18n key (#2542)
admin-billing-dashboard-invoices-limit = Invoices limit

# semantic i18n key (#2542)
admin-billing-dashboard-team-members-limit = Team Members limit

# semantic i18n key (#2542)
admin-billing-dashboard-bots-limit = Bots limit

# semantic i18n key (#2542)
admin-billing-dashboard-alert-thresholds = Billing Alert Thresholds

# semantic i18n key (#2542)
admin-billing-subscription-title = Billing & Subscription

# semantic i18n key (#2542)
admin-billing-manage-subscription-desc = Manage your organization's subscription, payment methods, and billing history

# semantic i18n key (#2542)
admin-billing-per-month = /month

# semantic i18n key (#2542)
admin-billing-next-billing-date = Next billing date:

# semantic i18n key (#2542)
admin-billing-next-billing-date-value = February 21, 2025

# semantic i18n key (#2542)
admin-billing-usage-this-period = Usage This Period

# semantic i18n key (#2542)
admin-billing-usage-period-value = Jan 21 - Feb 21, 2025

# semantic i18n key (#2542)
admin-billing-payment-method = Payment Method

# semantic i18n key (#2542)
admin-billing-card-expiry-value = Expires 12/2026

# semantic i18n key (#2542)
admin-billing-billing-address = Billing Address

# semantic i18n key (#2542)
admin-billing-address-suite = Suite 456

# semantic i18n key (#2542)
admin-billing-address-city = San Francisco, CA 94102

# semantic i18n key (#2542)
admin-billing-address-country = United States

# semantic i18n key (#2542)
admin-billing-upgrade-your-plan = Upgrade Your Plan

# semantic i18n key (#2542)
admin-billing-recommended = Recommended

# semantic i18n key (#2542)
admin-billing-priority-support = Priority support

# semantic i18n key (#2542)
admin-billing-upgrade-to-business = Upgrade to Business

# semantic i18n key (#2542)
admin-billing-enterprise = Enterprise

# semantic i18n key (#2542)
admin-billing-unlimited-everything = Unlimited everything

# semantic i18n key (#2542)
admin-billing-dedicated-support = Dedicated support

# semantic i18n key (#2542)
admin-billing-custom-integrations = Custom integrations

# semantic i18n key (#2542)
admin-billing-sla-guarantee = SLA guarantee

# semantic i18n key (#2542)
admin-billing-contact-sales = Contact Sales

# semantic i18n key (#2542)
admin-billing-prorated-notice = Your next invoice will be prorated based on your remaining billing period.

# semantic i18n key (#2542)
admin-billing-sorry-to-see-you-go = We're sorry to see you go!

# semantic i18n key (#2542)
admin-billing-cancel-consider-options = Before you cancel, would you like to consider any of these options?

# semantic i18n key (#2542)
admin-billing-stay-reduced-rate = Stay with us at a reduced rate

# semantic i18n key (#2542)
admin-billing-accept-offer = Accept Offer

# semantic i18n key (#2542)
admin-billing-pause-your-subscription = Pause your subscription

# semantic i18n key (#2542)
admin-billing-pause-up-to-3-months = Take a break for up to 3 months

# semantic i18n key (#2542)
admin-billing-pause-instead = Pause Instead

# semantic i18n key (#2542)
admin-billing-downgrade-smaller-plan = Downgrade to a smaller plan

# semantic i18n key (#2542)
admin-billing-keep-essential-features = Keep essential features at a lower cost

# semantic i18n key (#2542)
admin-billing-view-plans = View Plans

# semantic i18n key (#2542)
admin-billing-why-cancelling = Why are you cancelling?

# semantic i18n key (#2542)
admin-billing-select-reason = Select a reason...

# semantic i18n key (#2542)
admin-billing-reason-too-expensive = Too expensive

# semantic i18n key (#2542)
admin-billing-reason-missing-features = Missing features I need

# semantic i18n key (#2542)
admin-billing-reason-not-using = Not using it enough

# semantic i18n key (#2542)
admin-billing-reason-switching = Switching to another product

# semantic i18n key (#2542)
admin-billing-reason-temporary = Temporary - will be back

# semantic i18n key (#2542)
admin-billing-additional-feedback = Additional feedback (optional)

# semantic i18n key (#2542)
admin-billing-keep-subscription = Keep Subscription

# semantic i18n key (#2542)
admin-groups-placeholder-name = Engineering Team
admin-groups-placeholder-description = Describe the purpose of this group...
admin-groups-placeholder-search-members = Search by name or email...
admin-groups-placeholder-invite-emails = Enter email addresses, one per line...
admin-groups-placeholder-invite-message = Add a personal message to the invite...

# semantic i18n key (#2542)
admin-org-placeholder-search = Search organizations...

# semantic i18n key (#2542)
accounts-placeholder-smtp-host = smtp.example.com
accounts-placeholder-smtp-username = your@email.com
accounts-placeholder-smtp-password = ••••••••
accounts-placeholder-smtp-from-address = noreply@example.com
accounts-placeholder-smtp-from-name = Your Company

# semantic i18n key (#2542)
admin-placeholder-username = username
admin-placeholder-email = user@example.com
admin-placeholder-display-name = John Doe
admin-placeholder-password = ••••••••
admin-placeholder-group-name = Engineering Team
admin-placeholder-group-description = Group description...

# semantic i18n key (#2542)
admin-org-placeholder-name = Enter organization name
admin-org-placeholder-slug = organization-slug
admin-billing-placeholder-feedback = Help us improve...
admin-billing-dashboard-placeholder-invoices-limit = 100
admin-billing-dashboard-placeholder-team-limit = 50
admin-billing-dashboard-placeholder-bots-limit = 10
admin-billing-dashboard-warning-threshold = Warning threshold (%)
admin-billing-dashboard-critical-threshold = Critical threshold (%)
admin-billing-dashboard-exceeded-threshold = Exceeded threshold (%)
admin-billing-dashboard-placeholder-warning = 80
admin-billing-dashboard-placeholder-critical = 90
admin-billing-dashboard-placeholder-exceeded = 100
# semantic i18n key (#2542)
admin-billing-dashboard-toggle-breakdown-view = Toggle breakdown view

# #3618 — accounts permission list entry
admin-accounts-delete-posts = Delete posts
