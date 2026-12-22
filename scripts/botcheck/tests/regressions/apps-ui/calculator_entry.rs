//! Exercise the shipped keypad with the actual parser, preview and result formatting.
use rquickjs::{Context, Runtime};

#[test]
fn calculator_next_entry_and_scientific_operations() -> rquickjs::Result<()> {
    let runtime = Runtime::new()?;
    let context = Context::full(&runtime)?;
    context.with(|ctx| {
        ctx.eval::<(), _>(r##"
            globalThis.window = globalThis;
            const box = { querySelector: id => id === "#gb-calc-preview" ? {} : null };
            globalThis.document = { getElementById: () => box };
            globalThis.localStorage = { setItem() {}, getItem() { return null; } };
        "##)?;
        for script in [
            include_str!("../../../../../botui/ui/suite/js/calculator-engine.js"),
            include_str!("../../../../../botui/ui/suite/calculator/modules/01_state.js"),
            include_str!("../../../../../botui/ui/suite/calculator/modules/02_render.js"),
            include_str!("../../../../../botui/ui/suite/calculator/modules/03_events.js"),
        ] {
            ctx.eval::<(), _>(script)?;
        }
        ctx.eval::<(), _>("GBCalc.loadState(); const press = GBCalc.pressKeyForTests;")?;
        for (keys, expected) in [
            ("4 = 7", 7.0),
            ("1 / 3 = * 3 =", 1.0),
            ("2 , 5 ±", -2.5),
            ("2 , 5 ± ±", 2.5),
            ("2 + 2 1/", 0.25),
            ("1 / 3 = 1/", 3.0),
            ("9 = sqrt( 4 ) =", 2.0),
        ] {
            let js = format!("press('C'); '{keys}'.split(' ').forEach(press); GBCalc.state.lastResult");
            assert_eq!(ctx.eval::<f64, _>(js)?, expected, "{keys}");
        }
        Ok(())
    })
}
