//! #4274 — off-line QuickJS regressions for the shipped project resource
//! simulation, resource table formatting and leveling preview.
//!
//! Executes the production browser scripts and the fixed measured-table
//! fixture. No Node, browser, server or database is started.

use rquickjs::{Context, Runtime};
use serde_json::Value;
use std::fs;
use std::path::PathBuf;

const CALENDAR_JS: &str = include_str!("../../../../../botui/ui/suite/project/project-schedule-calendar.js");
const SCHEDULE_JS: &str = include_str!("../../../../../botui/ui/suite/project/project-schedule.js");
const SIMULATION_JS: &str = include_str!("../../../../../botui/ui/suite/project/project-simulation.js");
const LEVEL_JS: &str = include_str!("../../../../../botui/ui/suite/project/project-simulation-level.js");
const STATE_A_JS: &str = include_str!("../../../../../botui/ui/suite/project/project-state_a.js");
const FIXTURE_JSON: &str = include_str!("../../../../../botui/ui/suite/tests/fixtures/project/units_4274.json");

const SIMULATION_HARNESS: &str = r#"
globalThis.window = globalThis;
globalThis.__RESULT__ = "";
"#;

const STATE_HARNESS: &str = r#"
globalThis.window = globalThis;
globalThis.__RESULT__ = "";
globalThis.__RESOURCES__ = [];
globalThis.__CONTAINER__ = { innerHTML: "" };
globalThis.document = {
  getElementById: function (id) {
    return id === "resource-container" ? globalThis.__CONTAINER__ : null;
  },
  addEventListener: function () {}
};
globalThis.fetch = function () {
  return Promise.resolve({
    ok: true,
    json: function () { return Promise.resolve(globalThis.__RESOURCES__); }
  });
};
"#;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn read(relative: &str) -> String {
    let path = root().join(relative);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn run_quickjs(harness: &str, sources: &[&str], scenario: &str) -> Value {
    let runtime = Runtime::new().expect("quickjs runtime");
    runtime.set_memory_limit(64 * 1024 * 1024);
    let context = Context::full(&runtime).expect("quickjs context");
    let fixture_literal = serde_json::to_string(FIXTURE_JSON).expect("fixture literal");
    let fixture_assignment = format!("globalThis.__FIXTURE_JSON__ = {fixture_literal};");
    let loaded = context.with(|ctx| -> Result<(), String> {
        ctx.eval::<(), _>(harness)
            .map_err(|error| format!("load harness: {error}"))?;
        ctx.eval::<(), _>(fixture_assignment.as_str())
            .map_err(|error| format!("load fixture: {error}"))?;
        for source in sources {
            ctx.eval::<(), _>(*source)
                .map_err(|error| format!("load production script: {error}"))?;
        }
        ctx.eval::<(), _>(scenario)
            .map_err(|error| format!("run scenario: {error}"))?;
        Ok(())
    });
    if let Err(error) = loaded {
        panic!("{error}");
    }
    let mut jobs = 0usize;
    while runtime.is_job_pending() {
        assert!(jobs < 20_000, "scenario exceeded its Promise job budget");
        if let Err(error) = runtime.execute_pending_job() {
            panic!("scenario raised an exception in a Promise job: {error}");
        }
        jobs += 1;
    }
    let raw = context
        .with(|ctx| ctx.eval::<String, _>("globalThis.__RESULT__ || ''"))
        .expect("read scenario result");
    assert!(!raw.is_empty(), "scenario did not set __RESULT__");
    serde_json::from_str(&raw).expect("scenario result is JSON")
}

fn failures(result: &Value) -> Vec<String> {
    result
        .get("failures")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

const SIMULATION_SCENARIO: &str = r#"
(function () {
  var fixture = JSON.parse(globalThis.__FIXTURE_JSON__);
  var sim = globalThis.GBProjectSimulation;
  var failures = [];
  function fail(message) { failures.push(message); }
  function clone(value) { return JSON.parse(JSON.stringify(value)); }
  function near(actual, expected) {
    return Math.abs(Number(actual) - Number(expected)) < 0.0001;
  }
  function checkNear(actual, expected, label) {
    if (!near(actual, expected)) {
      fail(label + ": expected " + expected + ", got " + actual);
    }
  }
  var opts = {
    project_start: fixture.project_start,
    working_days: fixture.working_days,
    hours_per_day: fixture.hours_per_day,
    resource_units_version: 2
  };
  function resourceFor(percent) {
    var resource = clone(fixture.resource);
    resource.max_units = percent;
    resource.units_version = 2;
    return resource;
  }
  function assignmentsFor(percent) {
    return fixture.assignments.map(function (assignment) {
      var copy = clone(assignment);
      copy.units = percent;
      copy.units_version = 2;
      return copy;
    });
  }
  function mondayRow(model) {
    return model.rows.filter(function (row) { return row.date === "2026-01-05"; })[0];
  }

  // Measured table against the shipped simulator: internal percent resources.
  fixture.measured.forEach(function (entry) {
    var model = sim.simulate(
      fixture.tasks,
      [resourceFor(entry.percent)],
      assignmentsFor(entry.percent),
      opts
    );
    var row = mondayRow(model);
    if (!row) {
      fail("measured ratio " + entry.ratio + ": missing Monday row");
      return;
    }
    checkNear(row.capacity, entry.capacity, "measured ratio " + entry.ratio + " capacity");
    checkNear(row.allocated, 6, "measured ratio " + entry.ratio + " assigned");
    checkNear(row.overload, entry.overload, "measured ratio " + entry.ratio + " overload");
    checkNear(model.sums.overload, entry.overload, "measured ratio " + entry.ratio + " total overload");
    checkNear(
      sim.resourceUnits(resourceFor(entry.percent), opts) * 100,
      entry.percent,
      "measured ratio " + entry.ratio + " displayed percent"
    );

    // Explicit ratio provenance (old snapshots) converts once too.
    var ratioResource = clone(fixture.resource);
    ratioResource.max_units = entry.ratio;
    ratioResource.units_version = 1;
    var ratioAssignments = fixture.assignments.map(function (assignment) {
      var copy = clone(assignment);
      copy.units = entry.ratio;
      copy.units_version = 1;
      return copy;
    });
    var ratioModel = sim.simulate(
      fixture.tasks,
      [ratioResource],
      ratioAssignments,
      opts
    );
    var ratioRow = mondayRow(ratioModel);
    if (!ratioRow) {
      fail("ratio " + entry.ratio + ": missing Monday row");
      return;
    }
    checkNear(ratioRow.capacity, entry.capacity, "ratio " + entry.ratio + " capacity");
    checkNear(ratioRow.overload, entry.overload, "ratio " + entry.ratio + " overload");
    checkNear(
      sim.resourceUnits(ratioResource, opts) * 100,
      entry.percent,
      "ratio " + entry.ratio + " displayed percent"
    );
  });

  // Provenance, never magnitude: the same stored 1 is 1% or 100% by version.
  checkNear(
    sim.resourceUnits({ max_units: 1, units_version: 1 }, opts) * 100,
    100,
    "ratio provenance stored 1 is 100%"
  );
  checkNear(
    sim.resourceUnits({ max_units: 1, units_version: 2 }, opts) * 100,
    1,
    "percent provenance stored 1 is 1%"
  );
  checkNear(
    sim.resourceUnits({ max_units: 1 }, { resource_units_version: 0 }) * 100,
    1,
    "legacy unversioned stored 1 is 1%"
  );

  // Assignment modes: only Units, explicit Work and no information.
  var full = resourceFor(100);
  var baseAssignment = fixture.assignments[0];
  function assignmentWith(overrides) {
    var copy = clone(baseAssignment);
    Object.keys(overrides).forEach(function (key) { copy[key] = overrides[key]; });
    return copy;
  }
  function simulateOne(assignment) {
    return sim.simulate([fixture.tasks[0]], [full], [assignment], opts);
  }
  var onlyUnits = simulateOne(assignmentWith({
    units: 50, units_version: 2, units_present: true,
    work_present: false, work_hours: 0
  }));
  var onlyRow = mondayRow(onlyUnits);
  if (!onlyRow) fail("only Units: missing row");
  else {
    checkNear(onlyRow.allocated, 4, "only Units allocated");
    checkNear(onlyRow.overload, 0, "only Units overload");
    if (onlyRow.unknown) fail("only Units must not be unknown");
  }

  var explicitWork = simulateOne(assignmentWith({
    units: 50, units_version: 2, units_present: true,
    work_present: true, work_hours: 3
  }));
  var workRow = mondayRow(explicitWork);
  if (!workRow) fail("explicit Work: missing row");
  else {
    checkNear(workRow.allocated, 3, "explicit Work overrides Units");
    checkNear(workRow.overload, 0, "explicit Work overload");
    if (workRow.unknown) fail("explicit Work must not be unknown");
  }

  var explicitZeroWork = simulateOne(assignmentWith({
    units: 50, units_version: 2, units_present: true,
    work_present: true, work_hours: 0
  }));
  var zeroWorkRow = mondayRow(explicitZeroWork);
  if (!zeroWorkRow) fail("explicit zero Work: missing row");
  else {
    checkNear(zeroWorkRow.allocated, 0, "explicit zero Work is honored");
    if (zeroWorkRow.unknown) fail("explicit zero Work must not be unknown");
  }

  var noInfo = simulateOne(assignmentWith({
    units: 0, units_version: 2, units_present: false,
    work_present: false, work_hours: 0
  }));
  var noInfoRow = mondayRow(noInfo);
  if (!noInfoRow) fail("no information: missing unknown row");
  else {
    if (!noInfoRow.unknown) fail("no information must stay unknown");
    checkNear(noInfoRow.allocated, 0, "no information allocated");
  }
  if (noInfo.unknown_tasks.indexOf(fixture.tasks[0].id) === -1) {
    fail("no information task must be listed in unknown_tasks");
  }

  var zeroUnits = simulateOne(assignmentWith({
    units: 0, units_version: 2, units_present: true,
    work_present: false, work_hours: 0
  }));
  var zeroUnitsRow = mondayRow(zeroUnits);
  if (!zeroUnitsRow) fail("explicit zero Units: missing row");
  else {
    checkNear(zeroUnitsRow.allocated, 0, "explicit zero Units allocated");
    if (zeroUnitsRow.unknown) fail("explicit zero Units must not be unknown");
  }

  // Leveling previews: full-time ratio 1 (100%) has zero overload and must
  // propose no moves; real 50% overload still proposes a move within float.
  function levelAt(percent) {
    return sim.levelResources(
      fixture.tasks,
      [resourceFor(percent)],
      assignmentsFor(percent),
      opts,
      { preserve_deadlines: true }
    );
  }
  var fullLevel = levelAt(100);
  if (fullLevel.moves.length !== 0) {
    fail("full-time leveling proposed " + fullLevel.moves.length + " false moves");
  }
  if (fullLevel.status !== "feasible") fail("full-time leveling status " + fullLevel.status);
  checkNear(fullLevel.overloaded_hours_before, 0, "full-time overload before");
  checkNear(fullLevel.overloaded_hours_after, 0, "full-time overload after");

  var pooledLevel = levelAt(200);
  if (pooledLevel.moves.length !== 0) {
    fail("pooled leveling proposed " + pooledLevel.moves.length + " false moves");
  }
  if (pooledLevel.status !== "feasible") fail("pooled leveling status " + pooledLevel.status);

  var halfLevel = levelAt(50);
  if (halfLevel.moves.length < 1) fail("half-time real overload proposed no moves");
  if (halfLevel.status !== "feasible") fail("half-time leveling status " + halfLevel.status);
  checkNear(halfLevel.overloaded_hours_before, 2, "half-time overload before");
  checkNear(halfLevel.overloaded_hours_after, 0, "half-time overload after");
  if (halfLevel.unresolved.length !== 0) fail("half-time leveling left unresolved overload");
  if (halfLevel.moves.length > 0) {
    checkNear(halfLevel.moves[0].daily_hours_before, 3, "move daily hours before");
  }

  globalThis.__RESULT__ = JSON.stringify({ failures: failures });
})();
"#;

const STATE_SCENARIO: &str = r#"
(function () {
  var failures = [];
  globalThis.currentProjectId = "project-4274";
  globalThis.currentProjectData = { settings: { resource_units_version: 2 } };
  globalThis.__RESOURCES__ = [
    { id: "r0", name: "ratio 0", resource_type: "work", max_units: 0, units_version: 2 },
    { id: "r1", name: "ratio 0.01", resource_type: "work", max_units: 1, units_version: 2 },
    { id: "r2", name: "ratio 0.5", resource_type: "work", max_units: 50, units_version: 2 },
    { id: "r3", name: "ratio 1", resource_type: "work", max_units: 100, units_version: 2 },
    { id: "r4", name: "ratio 2", resource_type: "work", max_units: 200, units_version: 2 },
    { id: "r5", name: "material", resource_type: "material", max_units: 2.5, units_version: 3 }
  ];
  globalThis.renderResourceView().then(function () {
    var html = globalThis.__CONTAINER__.innerHTML;
    ["0%", "1%", "50%", "100%", "200%"].forEach(function (expected) {
      if (html.indexOf("<td>" + expected + "</td>") === -1) {
        failures.push("resource table missing displayed percent " + expected);
      }
    });
    if (html.indexOf("<td>2.5</td>") === -1) {
      failures.push("material resource quantity must stay raw 2.5");
    }
    globalThis.__RESULT__ = JSON.stringify({ failures: failures });
  }).catch(function (error) {
    globalThis.__RESULT__ = JSON.stringify({ failures: ["render error: " + error] });
  });
})();
"#;

#[test]
fn measured_table_assignment_modes_and_leveling_use_shipped_scripts() {
    let result = run_quickjs(
        SIMULATION_HARNESS,
        &[CALENDAR_JS, SCHEDULE_JS, SIMULATION_JS, LEVEL_JS],
        SIMULATION_SCENARIO,
    );
    assert_eq!(failures(&result), Vec::<String>::new());
}

#[test]
fn resource_table_displays_internal_percent_and_raw_non_work_units() {
    let result = run_quickjs(STATE_HARNESS, &[STATE_A_JS], STATE_SCENARIO);
    assert_eq!(failures(&result), Vec::<String>::new());
}

#[test]
fn fixed_fixture_and_source_contract_pin_external_desktop_reference() {
    let fixture: Value = serde_json::from_str(FIXTURE_JSON).expect("fixture json");
    let measured = fixture
        .get("measured")
        .and_then(Value::as_array)
        .expect("measured table");
    let ratios: Vec<f64> = measured
        .iter()
        .filter_map(|entry| entry.get("ratio").and_then(Value::as_f64))
        .collect();
    assert_eq!(ratios, vec![0.0, 0.01, 0.5, 1.0, 2.0]);
    let full_time = measured
        .iter()
        .find(|entry| entry.get("ratio").and_then(Value::as_f64) == Some(1.0))
        .expect("ratio 1 row");
    assert_eq!(full_time.get("capacity").and_then(Value::as_f64), Some(8.0));
    assert_eq!(full_time.get("overload").and_then(Value::as_f64), Some(0.0));
    let reference = fixture
        .get("desktop_reference")
        .and_then(Value::as_str)
        .or_else(|| {
            fixture
                .get("desktop_reference")
                .and_then(|value| value.get("source"))
                .and_then(Value::as_str)
        })
        .unwrap_or("");
    assert!(reference.contains("Project desktop"));
    let level = read("botui/ui/suite/project/project-simulation-level.js");
    assert!(level.contains("if (total <= 0.001) break;"));
    assert!(level.contains("units_version: 2"));
    let core = read("botui/ui/suite/project/project-simulation.js");
    assert!(core.contains("never by magnitude"));
}
