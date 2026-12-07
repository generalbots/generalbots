# WEATHER / FORECAST Keywords 🟡 BETA

Get weather information for any location using OpenWeatherMap API.

## WEATHER

```basic
result = WEATHER "London"
TALK result
```

Returns current conditions: temperature, humidity, wind, visibility.

## FORECAST

```basic
result = FORECAST "Paris", 5
TALK result
```

Returns multi-day forecast with high/low temps and rain chance.

## Configuration

The key is the **API Key** field of the bot's **Weather** connection in the
Integrations app; saving the form writes it to that connection's Vault entry.
`WEATHER` and `FORECAST` resolve it per call
(`botintegrations/src/runtime_credentials.rs:122`), so a saved key is used without
a restart. A missing key answers
`Weather API key is not configured. Connect the Weather provider in Integrations.`

Open **Integrations → Weather**, paste the key into **API Key** and save with
**Connect securely**. Get a free API key at
[openweathermap.org](https://openweathermap.org/api).

## See Also
