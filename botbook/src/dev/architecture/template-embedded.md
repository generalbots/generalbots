# Template: Embedded Devices 🟡 BETA

No embedded-device template ships in `bottemplates/bots/`; a bot that needs device data must use registered keywords and a real hardware integration.

## What exists today

| Claim | Status |
|---|---|
| `thermostat.bas`, `doorbell.bas`, `light-control.bas`, `security.bas`, `plant-monitor.bas`, `kiosk.bas` | Not present in `bottemplates/bots/**`. |
| `GPIO MODE`, `OLED INIT`, `READ TEMPERATURE`, `READ HUMIDITY` keywords | Not registered in `botbasic_*` or `botserver/src/basic/keywords/`. |
| An `embedded.gbai` template | Not present in the template inventory. |

The correct way to add a device integration is a BASIC keyword in a `botbasic_*` crate, or a tool script in the bot's `.gbdialog/` that calls an existing integration. Search the keyword source before writing a script that depends on a verb.

## Flow

```
device data → registered keyword / integration → BASIC tool → bot answer
```

## Limits

| Claim | Status |
|---|---|
| GPIO pin numbers or hardware addresses | Not asserted; no hardware abstraction is documented in this repository. |
| Offline device support | Not asserted; consult the integration that is actually used. |

## Related

- [Creating Custom Keywords](./custom-keywords.md) — how to add a keyword.
- [Bot Templates](./templates.md) — the templates that do ship.
