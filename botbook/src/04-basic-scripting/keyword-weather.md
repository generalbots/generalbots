# WEATHER 🟡 BETA

`WEATHER "location"` returns current conditions for a place. `FORECAST` returns
a multi-day forecast.

## Syntax

```basic
current = WEATHER "Sao Paulo"
forecast = FORECAST "Sao Paulo", 3
```

`WEATHER` takes one location string. `FORECAST` takes a location and a number of
days. Both call the weather provider configured for the bot and return maps.

Current conditions include `location`, `temperature`, `description`, `humidity`,
`wind_speed`, `wind_direction`, `feels_like`, `pressure` and `visibility`.
Forecast entries include the date/time, temperature, description and rain
chance.

## Example

```basic
now = WEATHER "Lisbon"
TALK now.location + ": " + now.temperature + " C, " + now.description
```

## Limits

- A provider key must be configured; without it the call fails.
- `WEATHER` takes one argument. There is no units or language argument.
- The result is a map, not a formatted sentence.
- Forecast day counts are passed to the provider; the provider may return fewer
  entries.

Implementation: `botserver/crates/botbasic_comms/src/keywords/weather.rs`.

See also [the generated messaging reference](./generated/messaging.md).
