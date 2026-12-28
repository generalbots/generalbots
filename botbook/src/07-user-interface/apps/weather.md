# Weather

Weather shows current conditions and a seven-day forecast for a searched city
or the browser's location. Each daily row can be expanded for hourly
temperature, precipitation probability and wind readings. The current forecast
and a selected hourly reading can be copied as a localized summary; when the
clipboard is unavailable or exposes a zero-argument stub, the app selects the
summary in a text box for manual copying.

## Sample data and scope

Open the desktop with `?fixture=1` for repeatable current, seven-day and
hourly forecasts. **Use my location** then reads sample coordinates without
requesting device location. Sample searches use separate browser storage
for the city, saved places and forecast and leave the profile city unchanged.
If both local sources fail, Weather shows an unavailable or stale state.
