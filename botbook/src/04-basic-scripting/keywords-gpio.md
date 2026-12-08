# GPIO & IoT Keywords — not implemented 🟡 PREVIEW

This page documented a family of hardware keywords — `GPIO MODE`, `GPIO SET`,
`GPIO GET`, `GPIO PWM`, `GPIO SERVO`, `I2C SCAN/READ/WRITE`,
`SPI OPEN/TRANSFER/CLOSE`, `READ TEMPERATURE/HUMIDITY/DISTANCE/MOTION/LIGHT`,
`LCD *`, `OLED *`, `RELAY SET` and `BUZZER` — for controlling Raspberry Pi,
Orange Pi and other SBC hardware from a BASIC dialog.

**None of them is registered.** The claim is checked against the same sources the
BASIC reference is generated from: `botserver/crates/botbasic_*/src/keywords/`
and `botserver/src/basic/keywords/` contain no GPIO, I2C, SPI, display or sensor
keyword, and `python3 scripts/gen_basic_reference.py --check` produces a keyword
list without a single one of them. A dialog that calls `GPIO SET 17, HIGH` does
not reach hardware; there is no `GPIO` syntax to resolve.

## What the documentation described

The table records the keywords this page used to promise, so an existing script
is not mistaken for working code.

| Documented keyword | Registered | Note |
|---|---|---|
| `GPIO MODE`, `GPIO SET`, `GPIO GET` | no | no pin-mode or pin-state keyword exists |
| `GPIO PWM`, `GPIO SERVO` | no | no PWM or servo keyword exists |
| `I2C SCAN`, `I2C READ`, `I2C WRITE` | no | no bus keyword exists |
| `SPI OPEN`, `SPI TRANSFER`, `SPI CLOSE` | no | no bus keyword exists |
| `READ TEMPERATURE`, `READ HUMIDITY` | no | no sensor keyword exists |
| `READ DISTANCE`, `READ MOTION`, `READ LIGHT` | no | no sensor keyword exists |
| `LCD INIT/PRINT/CLEAR`, `OLED INIT/PRINT/DRAW/CLEAR` | no | no display keyword exists |
| `RELAY SET`, `BUZZER` | no | no actuator keyword exists |

The pin tables, wiring diagrams and example programs that filled this page were
removed with it: they described a capability the server does not have, and a
pinout is only useful to a keyword that can address the pin.

## What does exist

Code execution from a dialog is real, inside a sandbox and limited to a program
the keyword is given — not a hardware API:

| Keyword | Runs | Authority |
|---|---|---|
| `RUN PYTHON` | Python source in the code sandbox | `botbasic_ai/src/keywords/code_sandbox/run_python_keyword.rs` |
| `RUN JAVASCRIPT`, `RUN JS` | JavaScript source in the same sandbox | same file |
| `RUN BASH` | a shell script in the same sandbox | same file |

See [Running Code from BASIC](./keyword-run-code.md) for the sandbox backends and
their limits, and the [BASIC Scripting index](./README.md) for the keywords that
are registered.

## See Also

- [Running Code from BASIC](./keyword-run-code.md)
- [BASIC Scripting](./README.md)
