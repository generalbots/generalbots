# Tickets

Ticket mutations check the HTTP result before
refreshing the detail and list views. Failed requests are reported through the localized
`tickets-action-failed` alert instead of being presented as successful.

AI suggestion text is rendered as text in the result card. Server-provided
reasoning and category values are never concatenated into HTML.
