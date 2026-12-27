# Weather 🟢 GA

> **Enabled by the default product profile.** Add `weather` to the `apps=` line of a custom `.product` file to keep it, or remove it to hide the app.


<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/weather-screen.svg" alt="Weather Interface Screen" width="960" height="600"></div></figure>

Weather shows current conditions for a city you search for, or for your own location.

## What it does

| Capability | Detail |
|---|---|
| **Search by city** | Type a city name to see its conditions; several matching places ask you to choose |
| **Current conditions** | Temperature, condition icon, humidity, wind, observed time, units and freshness for the selected place |
| **My location** | Choose **Use my location** to request the browser's geolocation; denial or timeout is reported and city search stays available |
| **Hourly and 7-day forecast** | The week list shows seven days. Expand a day to compare temperature, precipitation chance and wind per hour in the forecast location's time zone |
| **Copy summary** | Select an hour and choose **Copy** to get a summary with the place, date, local interval, units and forecast retrieval time. If clipboard access is unavailable, Weather offers selectable text |

When the live weather provider is unavailable, the server returns the deterministic sample fixture marked as sample data; the header labels it **Sample data — live weather service unavailable.** so the figures are not presented as live observations.

## Why it is in a business suite

Weather is context, not decoration. Schedule changes, site visits, travel and delivery planning all depend on it, and having it inside the same desktop as the calendar and the tasks avoids switching to another device for a one-line answer.

An assistant can also answer weather questions directly in [Chat](./chat.md) without opening this app.

## Opening it

Open **Weather** from the app menu or the Start menu. The app is part of the
default product profile (`apps=…,weather`); removing it from `.product` hides
the launcher tile and also removes it from the assistant's UI-plan catalog.

## Data path

The app calls `GET /api/weather?city=…` (or `?lat=…&lon=…`) on the botserver.
The server geocodes the city and fetches the seven-day forecast from
Open-Meteo, returning the payload to the browser. Proxying keeps the app
working on dual-stack networks where the browser picks an unreachable IPv6
geocoding host, and avoids any CORS dependency in the UI.

When the live geocoding or forecast upstream is unavailable, `GET /api/weather`
returns the deterministic sample fixture instead of an empty error, with
`fixture: true` and `source: "sample-fixture"`; the app displays the sample-data
label in its observation header. The fixture is also selected explicitly with
`?fixture=1` or `GB_WEATHER_FIXTURE=1` for offline tests. Its payloads live in
`botui/ui/suite/weather/fixtures/sample-forecast.json`,
`sample-hourly.json` and `sample-geolocation.json` and contain no PII, secrets
or outbound calls.

On the dedicated sample tenant/branch, the weather endpoint idempotently seeds
the sample user's `location` preference, cached Open-Meteo fixture
(`weather_cached_forecast`) and geolocation fixture (`weather_geolocation`) in
`user_preferences`; reruns do not duplicate rows or touch real tenants. In the
browser, `?fixture=1` also starts from the sample city and uses the sample
geolocation when browser geolocation is unavailable.

Hourly readings load when you expand a forecast day from
`GET /api/weather?hourly=true&lat=…&lon=…`. The weekly forecast stays visible
if hourly readings are unavailable, and cached readings show when they were
fetched.

## Limits

- "Use my location" depends on the browser granting location permission and
  the page Permissions-Policy allowing geolocation for this origin.
- Conditions come from an external provider, so live figures require outbound
  network access from the server; otherwise the labelled sample fixture is shown.

## See Also

- [Channels](../../06-channels/channels.md) - Asking the bot for an answer instead
- [Calendar](./calendar.md) - Planning around the forecast
- [Apps overview](./) - Stability classification for the whole suite
