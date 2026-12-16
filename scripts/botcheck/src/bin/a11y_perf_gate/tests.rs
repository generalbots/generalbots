use super::browser::CdpTarget;
use super::report::{count_main_landmarks, Report};
use serde_json::{json, Value};
use std::error::Error;
use url::Url;

const DESKTOP: &str = "http://127.0.0.1:8080/suite/desktop.html";
const LOGIN: &str = "http://127.0.0.1:8080/suite/login.html";

fn fixture(final_url: &str) -> Value {
    json!({
        "finalUrl": final_url,
        "categories": {
            "accessibility": { "score": 0.945 },
            "performance": { "score": 0.195 }
        },
        "audits": {
            "bf-cache": { "id": "bf-cache", "title": "Back/forward cache", "score": 0, "scoreDisplayMode": "binary" },
            "landmark-one-main": { "id": "landmark-one-main", "title": "Page has a main landmark", "score": 1, "scoreDisplayMode": "binary" },
            "link-name": { "id": "link-name", "title": "Links have a discernible name", "score": null, "scoreDisplayMode": "binary" },
            "first-contentful-paint": { "id": "first-contentful-paint", "title": "First Contentful Paint", "score": 0.15, "scoreDisplayMode": "numeric" }
        }
    })
}

fn failures(
    value: Value,
    requested_url: &str,
    require_desktop: bool,
    landmarks: Option<usize>,
) -> Result<Vec<String>, Box<dyn Error>> {
    let report: Report = serde_json::from_value(value)?;
    let requested = Url::parse(requested_url)?;
    let outcome = report.evaluate(&requested, &report.final_url()?, require_desktop, landmarks);
    assert_eq!(outcome.passed(), outcome.failures.is_empty());
    Ok(outcome.failures)
}

#[test]
fn passes_at_rounded_floors() -> Result<(), Box<dyn Error>> {
    assert!(failures(fixture(DESKTOP), DESKTOP, true, Some(1))?.is_empty());
    Ok(())
}

#[test]
fn detects_every_regression_in_a_single_lighthouse_report() -> Result<(), Box<dyn Error>> {
    let mut report = fixture(LOGIN);
    report["categories"]["accessibility"]["score"] = json!(0.944);
    report["categories"]["performance"]["score"] = json!(0.194);
    report["audits"]["link-name"]["score"] = json!(0.9);
    assert_eq!(failures(report, DESKTOP, true, Some(0))?, [
        "accessibility 94 is below the 95 floor",
        "performance 19 is below the 20 smoke floor",
        "1 binary accessibility audit(s) failed",
        "refusing to certify /suite/desktop.html: the audit redirected to http://127.0.0.1:8080/suite/login.html",
        "no <main> or [role=main] landmark in the rendered page",
    ]);
    Ok(())
}

#[test]
fn accepts_matching_paths_and_permits_redirect_without_require_desktop(
) -> Result<(), Box<dyn Error>> {
    assert!(failures(fixture(LOGIN), LOGIN, true, Some(1))?.is_empty());
    assert!(failures(fixture(LOGIN), DESKTOP, false, Some(1))?.is_empty());
    let same_path = "https://suite.example.test/suite/desktop.html/?theme=dark#main";
    assert!(failures(fixture(same_path), DESKTOP, true, Some(1))?.is_empty());
    Ok(())
}

#[test]
fn distinguishes_missing_dom_from_missing_main_landmark() -> Result<(), Box<dyn Error>> {
    assert!(failures(fixture(DESKTOP), DESKTOP, true, None)?.is_empty());
    let landmarks =
        count_main_landmarks("<html><body><main-content>no landmark</main-content></body></html>")?;
    // Keep the rendered DOM detector's tag boundary semantics from the original gate.
    assert_eq!(landmarks, 1);
    let landmarks =
        count_main_landmarks("<html><body><mainland>no landmark</mainland></body></html>")?;
    assert_eq!(
        failures(fixture(DESKTOP), DESKTOP, true, Some(landmarks))?,
        ["no <main> or [role=main] landmark in the rendered page",]
    );
    assert_eq!(
        count_main_landmarks("<MAIN role='main'></MAIN><div ROLE=\"MAIN\"></div>")?,
        2
    );
    Ok(())
}

#[test]
fn uses_zero_for_missing_scores_and_rejects_broken_report_schema() -> Result<(), Box<dyn Error>> {
    let mut report = fixture(DESKTOP);
    report["categories"] = json!({ "performance": { "score": null } });
    assert_eq!(
        failures(report, DESKTOP, true, Some(1))?,
        [
            "accessibility 0 is below the 95 floor",
            "performance 0 is below the 20 smoke floor",
        ]
    );
    assert!(serde_json::from_value::<Report>(json!({ "categories": {}, "audits": {} })).is_err());
    assert!(
        serde_json::from_value::<Report>(json!({ "categories": {}, "finalUrl": DESKTOP })).is_err()
    );
    assert!(
        serde_json::from_value::<Report>(json!({ "finalUrl": DESKTOP, "audits": {} })).is_err()
    );
    assert!(serde_json::from_str::<Report>("{bad json").is_err());
    assert!(failures(fixture("relative/desktop.html"), DESKTOP, true, Some(1)).is_err());
    Ok(())
}

#[test]
fn cdp_target_preserves_default_ports_and_remote_hosts() -> Result<(), Box<dyn Error>> {
    for (endpoint, flags) in [
        ("http://127.0.0.1:9222/json/version", vec!["--port=9222"]),
        ("ws://localhost/devtools/browser/test", vec!["--port=80"]),
        (
            "wss://Chrome.EXAMPLE.test/devtools/browser/test",
            vec!["--port=443", "--hostname=chrome.example.test"],
        ),
        (
            "https://[::1]:9223/",
            vec!["--port=9223", "--hostname=[::1]"],
        ),
    ] {
        let cdp = CdpTarget::parse(endpoint).ok_or("expected a valid CDP target")?;
        assert_eq!(cdp.lighthouse_flags(), flags);
    }
    assert!(CdpTarget::parse("file:///tmp/chrome").is_none());
    assert!(CdpTarget::parse("localhost:9222").is_none());
    assert!(CdpTarget::parse("http://localhost:65536").is_none());
    Ok(())
}
