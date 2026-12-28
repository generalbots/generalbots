# Weather

Weather shows current conditions and a seven-day forecast for a searched city
or the browser's location. Each daily row can be expanded for hourly
temperature, precipitation probability and wind readings. The current forecast
and a selected hourly reading can be copied as a localized summary; when the
clipboard is unavailable, the app exposes a selectable manual-copy fallback.

## Sample data and scope

The local sample tenant uses deterministic current, seven-day, hourly and
geolocation fixtures. The fixture is selected only for local UAT, is safe to
rerun, contains no real PII or secrets, and makes no outbound or paid-model
call. Provider failures render an honest localized unavailable/stale state
instead of silently presenting invented live weather.
