# Weather 🟢 GA

<img src="../../../assets/suite/weather-screen.svg" alt="Weather screen">

<img src="../../../assets/guides/desktop-map.svg" alt="Where Weather appears in the General Bots desktop">

## What it is

Weather shows current conditions and a forecast for any city (registry description for `weather`).

## Open it

The registry lists `weather` as always visible and `AppStatus::Supported`. Click **Start**, type **Weather** and select its tile; see [Find an app](../../01-find-an-app.md).

## Do this

| Task | Label you will see |
|---|---|
| Find a city | **Search city… (e.g. São Paulo)**, **Search** |
| Empty state | **Search for a city to see current conditions.** |
| Read the observation time | **As of** |
| Retry a failed lookup | **Retry** |

1. Open **Weather** and type a city in **Search city… (e.g. São Paulo)**.
2. Choose **Search** and read the conditions, with the observation time after **As of**.
3. If the lookup fails, choose **Retry**.

## Limits

- **Weather is offline and no saved data exists.** is the app's own offline empty state; there is nothing to display in that case.
- The shipped widget offers a city search and a retry; no other control is declared in `botui/ui/suite/weather/`.

## Related

- [Chat](./chat.md)
- [Channels](../../../admin/channels/channels.md)
- [Calendar](./calendar.md)
- [Suite apps](./README.md)
