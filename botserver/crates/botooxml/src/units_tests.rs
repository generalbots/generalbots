use super::*;

#[test]
fn twips_points_emu_and_css_px_round_trip() {
    assert_eq!(twips_to_emu(1440), Ok(914_400));
    assert_eq!(emu_to_twips(914_400), Ok(1440));
    assert_eq!(points_to_emu(72.0), Ok(914_400));
    assert_eq!(emu_to_points(914_400), Ok(72.0));
    assert_eq!(css_px_to_emu(96.0), Ok(914_400));
    assert_eq!(emu_to_css_px(914_400), Ok(96.0));
    assert_eq!(twips_to_css_px(1440), Ok(96.0));
    assert_eq!(css_px_to_twips(96.0), Ok(1440));
    assert_eq!(twips_to_points(1440), Ok(72.0));
    assert_eq!(points_to_twips(72.0), Ok(1440));

    let twips = Length::from_twips(1440);
    assert!(twips.is_ok());
    let mut current = twips;
    for unit in [Unit::Point, Unit::Emu, Unit::CssPx, Unit::Twip] {
        current = current.and_then(|length| length.convert_to(unit));
    }
    assert_eq!(current, twips);
    if let Ok(length) = twips {
        assert_eq!(length.to_emu(), Ok(914_400));
        assert_eq!(length.convert_to(Unit::CssPx).map(|l| l.value()), Ok(96.0));
    }
}

#[test]
fn named_lengths_expose_unit_and_value_without_hidden_rounding() {
    let emu = Length::from_emu(127_000).map(|l| l.value());
    assert_eq!(emu, Ok(127_000.0));
    let points = Length::from_points(10.0).and_then(|l| l.to_css_px());
    // IEEE-754 result of 10.0 * (4.0 / 3.0), one ulp below 40.0 / 3.0.
    assert_eq!(points, Ok(13.333_333_333_333_332));
    let half = css_px_to_points(0.75);
    assert_eq!(half, Ok(0.5625));
}

#[test]
fn non_finite_negative_and_overflow_are_refused() {
    assert_eq!(points_to_emu(f64::NAN), Err(UnitError::NonFinite("points")));
    assert_eq!(css_px_to_points(f64::INFINITY), Err(UnitError::NonFinite("css px")));
    assert_eq!(
        css_px_to_points(-1.0),
        Err(UnitError::NegativeLength("css px"))
    );
    assert_eq!(Length::new(f64::NAN, Unit::Point), Err(UnitError::NonFinite("length")));
    assert_eq!(twips_to_emu(i64::MAX), Err(UnitError::Overflow));
    assert_eq!(Length::from_css_px(1.0e13), Err(UnitError::Overflow));
    assert_eq!(ems_overflow(), Err(UnitError::Overflow));
}

fn ems_overflow() -> Result<i64, UnitError> {
    points_to_emu(1.0e15)
}

#[test]
fn scale_metadata_is_required_and_validated() {
    let scale = ScaleMetadata::new(1.25);
    assert!(scale.is_ok());
    if let Ok(scale) = scale {
        let authored = Length::from_css_px(100.0);
        let displayed = authored.and_then(|length| scale.display_length(length));
        assert!(displayed.is_ok());
        if let Ok(displayed) = displayed {
            assert_eq!(displayed.unit(), Unit::Point);
            assert!((displayed.value() - 93.75).abs() < 1.0e-9);
        }
    }
    assert_eq!(ScaleMetadata::new(0.0), Err(UnitError::NonPositiveScale));
    assert_eq!(ScaleMetadata::new(-1.0), Err(UnitError::NonPositiveScale));
    assert_eq!(ScaleMetadata::new(f64::NAN), Err(UnitError::NonFinite("scale")));
    assert_eq!(ScaleMetadata::new(0.0001), Err(UnitError::InvalidScale));
    assert_eq!(ScaleMetadata::new(1000.0), Err(UnitError::InvalidScale));
    assert_eq!(require_scale(None), Err(UnitError::MissingScale));
    assert_eq!(
        display_to_authored_css_px(100.0, Some(ScaleMetadata::unity())),
        Err(UnitError::DisplayRoundingNotAuthored)
    );
}

#[test]
fn display_rounding_cannot_feed_authored_dimensions() {
    let scale = ScaleMetadata::new(1.0).ok();
    let refused = display_to_authored_css_px(800.4, scale);
    assert_eq!(refused, Err(UnitError::DisplayRoundingNotAuthored));
    let missing = display_to_authored_css_px(800.0, None);
    assert_eq!(missing, Err(UnitError::MissingScale));
}
