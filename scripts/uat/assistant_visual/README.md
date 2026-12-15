# Assistant visual regression tooling

This fixture targets #3677. #3678 owns cross-tab persistence, pre-paint
appearance sampling, and stylesheet loading and rollback behavior.

## Capture environment

Use the same disposable Linux x86-64 image for review and comparison, with
Chrome for Testing **131.0.6778.33**, Python 3.10 or later, and the repository's
locally served fonts. Use the shared suite audit CDP client. The comparator
also requires Pillow. Record the runner image digest with the approved
baselines so OS font fallback and rasterization can be reproduced.

Use a loopback suite provisioned with synthetic users, conversations, records
and documents. Store captures outside the checkout. The tool creates a separate
browser context and closes that context on exit. It keeps one CDP connection
attached so emulation and the new-document hook survive between commands.
Each command performs one fixture step and prints one JSON result. Wait for
that result before sending another command.

The fixture sets UTC, fixes the page's wall clock, pins locale and reduced
motion, and emulates the OS scheme. Capture verifies the loaded fonts, CSS,
shell readiness, effective viewport and scheme. At 100% it uses one device
pixel per CSS pixel. At 125% and 200% it emulates the reduced CSS viewport and
increased device scale of browser zoom. App zoom stays at 100%.

## Example

With the pinned browser listening on loopback, start the step console:

```sh
python3 scripts/uat/assistant_visual/visual.py --fixture-origin http://127.0.0.1:3000
```

Send these commands individually. Use a revision identifying the actual suite
under capture, including any integration build under review.

```text
open
prepare --width 1363 --height 936 --locale en --os-scheme light
navigate assistant
inspect
capture --app assistant --state rest --width 1363 --height 936 --revision REV --out /tmp/gb-actual
```

The standalone capture requires the Assistant URL, exact title, sidebar, main,
and authenticated shell readiness. To capture Dark, Light and System on each
OS polarity, open `#gbNavAppearance`, click the relevant
`[data-appearance-theme="dark"]` (or `light` or `system`) button, close the
dialog and repeat the capture with its corresponding `--scheme`. Use a new
context when changing emulation settings. Preserve the order of the UI choices
in the run evidence.

## Region fixtures

- Assistant `rail` covers the sidebar, app switch, toggle, section heading,
  new-chat button and appearance action. Set up `selected` by clicking an
  existing synthetic conversation through the rail. Seed a long synthetic
  Portuguese title such as “Revisão trimestral dos indicadores operacionais
  e das solicitações de acompanhamento” alongside a short title.
- For `focus`, use Tab or Shift+Tab until the rail toggle has visible keyboard
  focus. For `hover`, use `hover "#gbNavAppearance"`. For `pressed`, use
  `down "#gbSidebarToggle"`, capture, and release with
  `up "#gbSidebarToggle"`. For `disabled`, run `disable-send` to render
  the synthetic disabled composer button. Reload before continuing.
  For `dialog`, open Appearance before capture.
- Desktop captures use `navigate desktop`, then Start or the real parent
  app for contextual tools. Open Start with `click "#startBtn"`, and click
  the visible Start entry by its canonical ID. Pass the app's unique ready
  selector, for example `--ready '#docs-app[data-docs-overflow="ready"]'` or
  `--ready '#chat-app'`. Scope menu checks to the owning app and open More
  through the toolbar. Use real controls to verify Escape and focus return.
  For embedded tools supply the enclosing desktop window's canonical ID as
  `--host` and the rendered tool's root as `--ready`.
- For #3661, start with the default desktop Chat and open XRM, Mail and Docs
  from Start in that order. Capture each `cascade` case after its mount while
  it is still in front. Keep all earlier windows open. Record each window's
  bounds relative to the work area and verify the Close control is reachable.
  For the 550px content case on a 1440px desktop, drag the actual resize grip
  with `drag X Y END_X END_Y` and use `floating`.
- For #3662, capture Chat's `chat-before` after Export and Print have mounted
  and before the Workshop action appears. Use a delay on the synthetic
  server's late Workshop script response to keep that capture window open.
  Then release the response and capture `chat-after`. Use the same viewport,
  locale, zoom and preference for both. The tool checks action count,
  intersection, clipping and hit targets. Repeat after reopening Chat.
- Run `inventory --out /tmp/gb-inventory.json` on the synthetic desktop.
  It includes the #3655 inventory, current embedded registry and runtime
  catalog IDs. A reviewed exceptions JSON can map an ID to a reason, such as a
  retired alias with no launch surface. Contextual entries still need a
  capture from their real host when applicable.

## Comparison and evidence

Put independently reviewed clean captures in the expected input directory.
Review separate Dark references. The comparator never updates the expected
directory. It compares full crops with **zero pixel tolerance** and records
measured deltas in CSS pixels, including the offset relative to the content
origin. There are no masks. Font or runner changes require new reviewed
references.

For the controls, open a fresh standalone Assistant for each mutation. Run
`mutate shift` or `mutate stroke` and capture `rest` with the matching
`--negative` flag. Run `mutate clipping` and capture `rail` with
`--negative clipping`. Start from Dark for `mutate scheme` and capture
`rest --scheme dark --negative scheme`. Each control needs its matching clean
baseline and must fail its specific assertion.

```sh
python3 scripts/uat/assistant_visual/compare.py \
  --expected /tmp/gb-reviewed --actual /tmp/gb-actual \
  --inventory /tmp/gb-inventory.json --out /tmp/gb-report
```

The comparison exits nonzero for a missing capture or baseline, a failed
assertion, any changed pixel, or a missing negative control. Publish the entire
report directory on both success and failure. The **Assistant visual comparison**
workflow accepts two run IDs from this repository. The reference run must
contain the independently approved `assistant-visual-reviewed` artifact with
the case directories and optional reviewed `exceptions.json`. The capture run
must contain `assistant-visual-captures` with the synthetic case directories
and `inventory.json`. Dispatching this workflow compares those artifacts and
publishes `assistant-visual-report`, including captured errors if comparison
fails. It contains a per-case and per-app JSON report and
expected, actual and amplified pixel-difference images for failed regions when
both inputs exist. Retain the tested revision and runner identity with the
artifact. Review Assistant and matching app roles at equal available content
width. Preserve native editor content, tool-specific layouts and larger touch
targets.
