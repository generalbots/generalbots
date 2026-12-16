# Calculator 🟢 GA

<figure class="gb-screen"><div class="gb-screen-scroll"><img src="../../assets/suite/calculator-screen.svg" alt="Calculator Interface Screen" width="960" height="600"></div></figure>

Calculator is the suite's arithmetic surface: a standard keypad, a scientific
expression editor and a unit converter, all running in the browser with no
server round trip.

## What it does

| Tab | Behaviour |
|---|---|
| **Standard** | The everyday keypad: digits, the four operations, percentages, parentheses, π and a running preview |
| **Scientific** | A free expression field evaluated by the local engine, plus `sin`, `cos`, `tan`, inverses, `sqrt`, `ln`, `log`, `abs`, `exp`, powers and factorials |
| **Convert** | Length, mass and temperature conversion; the amount, source unit and target unit update the result as you type |

Convert uses the active locale’s decimal separator for amounts and results. Enter
ungrouped digits, with scientific notation if needed. An invalid amount shows
inline guidance and clears the conversion result.

| Control | Detail |
|---|---|
| **DEG / RAD** | Switches the angle unit used by the trigonometric functions; the choice is remembered |
| **History** | The last 50 completed expressions, newest first; reopen an expression or insert its full-precision result; clear it from the panel |
| **Copy** | Copies the current result to the clipboard |

## The engine

`botui/ui/suite/js/calculator-engine.js` is a small shunting-yard evaluator, not
`eval`. It accepts `+ - * / ^ ! %`, unary minus, parentheses, implicit
multiplication (`2π`, `3(4+1)`) and the function names above. `π`, `e`, `×`,
`÷`, `−` and thousands separators are normalised before tokenising. The preview
and the `=` key call the same function, so a malformed expression shows its
error instead of a guessed number.

History and the angle preference live in browser local storage
(`gb-calc-history`, `gb-calc-angle`); nothing is sent to the server.

## Limits

- Conversion covers length, mass and temperature only.
- The history belongs to this browser profile; it is not synced across devices.
- Results are formatted in the history list, but reusing one inserts the stored
  double, so only precision beyond what the engine holds is lost.

## Opening it

Calculator is part of the default product profile. Open **Calculator** from the
app menu or the Start menu; removing `calculator` from `apps=` hides the tile.

## See Also

- [Timer](./timer.md) - Countdown and focus timer
- [Notepad](./notepad.md) - Scratch notes
- [Apps overview](./) - Stability classification for the whole suite
