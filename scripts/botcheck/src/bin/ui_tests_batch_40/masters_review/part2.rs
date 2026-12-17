use super::*;

pub fn review(state: &MastersState, options: &ReviewOptions) -> Vec<Finding> {
    let deck = deck_size(&options.aspect);
    let mut findings: Vec<Finding> = Vec::new();
    let mut ids: BTreeSet<String> = BTreeSet::new();

    let _ = (&state.version, &state.brand.palette, &state.brand.mode, &state.brand.logo_url);
    // Layout and brand findings.
    for layout in &state.layouts {
        let roles_sorted = layout_roles(layout);
        let mut boxes: BTreeMap<String, Geometry> = BTreeMap::new();
        for role in &roles_sorted {
            let Some(box_) = box_of(layout, role) else {
                continue;
            };
            boxes.insert(role.clone(), box_.clone());
            if box_outside(&box_, &deck) {
                let mut finding = default_finding(
                    format!("overflow:{}:{}", layout.id, role),
                    "overflow",
                    "error",
                    "slides-masters-review-overflow",
                    "{layout}: {role} placeholder extends outside the {aspect} slide",
                );
                finding.layout_id = Some(layout.id.clone());
                finding.role = Some(role.clone());
                finding.params.insert("layout".to_string(), layout.name.clone());
                finding.params.insert("role".to_string(), role.clone());
                finding.params.insert("aspect".to_string(), deck.label.clone());
                finding.fix = Some(Fix {
                    kind: "geometry".to_string(),
                    layout_id: Some(layout.id.clone()),
                    role: Some(role.clone()),
                    geometry: Some(clamp_box(&box_, &deck)),
                });
                add_finding(&mut findings, &mut ids, &options.ignored, finding);
            }
        }

        let roles: Vec<String> = roles_sorted
            .iter()
            .filter(|role| boxes.contains_key(*role))
            .cloned()
            .collect();
        for i in 0..roles.len() {
            for j in (i + 1)..roles.len() {
                let a_role = &roles[i];
                let b_role = &roles[j];
                let a = match boxes.get(a_role) {
                    Some(value) => value,
                    None => continue,
                };
                let b = match boxes.get(b_role) {
                    Some(value) => value,
                    None => continue,
                };
                if !overlap(a, b) {
                    continue;
                }
                let (moved_role, moved_box, below) = if a.y <= b.y {
                    (b_role.clone(), b.clone(), a.clone())
                } else {
                    (a_role.clone(), a.clone(), b.clone())
                };
                let new_y = round2(below.y + below.h + GRID);
                let geometry = if new_y + moved_box.h <= deck.h {
                    Some(Geometry {
                        x: moved_box.x,
                        y: new_y,
                        w: moved_box.w,
                        h: moved_box.h,
                    })
                } else {
                    None
                };
                let mut finding = default_finding(
                    format!("collision:{}:{}:{}", layout.id, a_role, b_role),
                    "collision",
                    "error",
                    "slides-masters-review-collision",
                    "{layout}: {a} and {b} placeholders overlap",
                );
                finding.layout_id = Some(layout.id.clone());
                finding.role = Some(a_role.clone());
                finding.params.insert("layout".to_string(), layout.name.clone());
                finding.params.insert("a".to_string(), a_role.clone());
                finding.params.insert("b".to_string(), b_role.clone());
                finding.fix = geometry.map(|geometry| Fix {
                    kind: "geometry".to_string(),
                    layout_id: Some(layout.id.clone()),
                    role: Some(moved_role),
                    geometry: Some(geometry),
                });
                add_finding(&mut findings, &mut ids, &options.ignored, finding);
            }
        }

        let text_roles: Vec<String> = roles
            .iter()
            .filter(|role| {
                matches!(role.as_str(), "title" | "subtitle" | "body")
            })
            .cloned()
            .collect();
        if text_roles.len() > 1 {
            if let Some(dominant) = dominant_start(&text_roles, &boxes) {
                for role in &text_roles {
                    let Some(box_) = boxes.get(role) else {
                        continue;
                    };
                    if (box_.x - dominant).abs() <= TOLERANCE {
                        continue;
                    }
                    let mut finding = default_finding(
                        format!("alignment:{}:{}", layout.id, role),
                        "alignment",
                        "warning",
                        "slides-masters-review-alignment",
                        "{layout}: {role} starts at x={x}, not {margin}",
                    );
                    finding.layout_id = Some(layout.id.clone());
                    finding.role = Some(role.clone());
                    finding.params.insert("layout".to_string(), layout.name.clone());
                    finding.params.insert("role".to_string(), role.clone());
                    finding.params.insert("x".to_string(), box_.x.to_string());
                    finding.params.insert("margin".to_string(), dominant.to_string());
                    finding.fix = Some(Fix {
                        kind: "geometry".to_string(),
                        layout_id: Some(layout.id.clone()),
                        role: Some(role.clone()),
                        geometry: Some(Geometry {
                            x: dominant,
                            y: box_.y,
                            w: box_.w,
                            h: box_.h,
                        }),
                    });
                    add_finding(&mut findings, &mut ids, &options.ignored, finding);
                }
            }
        }

        let flat = theme_flat(state, None);
        let mut bindings: Vec<&str> = text_roles.iter().map(|s| s.as_str()).collect();
        bindings.extend(["date", "footer", "number"]);
        for role in bindings {
            let color_key = match role {
                "title" | "body" => "color.dk1",
                "subtitle" | "date" | "footer" | "number" => "color.dk2",
                _ => continue,
            };
            let foreground = match layout.theme_overrides.get(color_key) {
                Some(value) => value.as_str().unwrap_or("").to_string(),
                None => flat
                    .get(color_key)
                    .and_then(|value| value.as_str())
                    .unwrap_or("")
                    .to_string(),
            };
            let background = if !layout.background.is_empty() {
                layout.background.clone()
            } else {
                flat.get("color.lt1")
                    .and_then(|value| value.as_str())
                    .unwrap_or("")
                    .to_string()
            };
            let Some(ratio) = contrast(&foreground, &background) else {
                continue;
            };
            if ratio >= MIN_CONTRAST {
                continue;
            }
            let mut finding = default_finding(
                format!("contrast:{}:{}", layout.id, role),
                "contrast",
                "warning",
                "slides-masters-review-contrast",
                "{layout}: {role} contrast {ratio}:1 is below {min}:1",
            );
            finding.layout_id = Some(layout.id.clone());
            finding.role = Some(role.to_string());
            finding.params.insert("layout".to_string(), layout.name.clone());
            finding.params.insert("role".to_string(), role.to_string());
            finding
                .params
                .insert("ratio".to_string(), format!("{ratio:.2}"));
            finding
                .params
                .insert("min".to_string(), MIN_CONTRAST.to_string());
            finding.details = Some(json!({ "ratio": round2(ratio) }));
            add_finding(&mut findings, &mut ids, &options.ignored, finding);
        }
    }

    // Brand font findings.
    let brand = &state.brand;
    let mut allowed: Option<Vec<String>> = None;
    if brand.locked && !brand.fonts.is_empty() {
        allowed = Some(brand.fonts.clone());
    } else if let Some(fonts) = &options.available_fonts {
        allowed = Some(fonts.clone());
    }
    if let Some(allowed_fonts) = allowed {
        if !allowed_fonts.is_empty() {
            let mut theme_ids: Vec<String> = state.themes.keys().cloned().collect();
            theme_ids.sort();
            for theme_id in theme_ids {
                let flat = theme_flat(state, Some(&theme_id));
                let theme_name = state
                    .themes
                    .get(&theme_id)
                    .map(|theme| theme.name.clone())
                    .unwrap_or_default();
                for key in ["font.major", "font.minor"] {
                    let font = flat
                        .get(key)
                        .and_then(|value| value.as_str())
                        .unwrap_or("")
                        .to_string();
                    if font.is_empty() {
                        continue;
                    }
                    let ok = allowed_fonts
                        .iter()
                        .any(|name| name.eq_ignore_ascii_case(&font));
                    if ok {
                        continue;
                    }
                    let mut finding = default_finding(
                        format!("font:{theme_id}:{key}"),
                        "font",
                        "warning",
                        "slides-masters-review-font",
                        "{theme}: {key} uses “{font}”, which is not in the approved brand fonts",
                    );
                    finding.theme_id = Some(theme_id.clone());
                    finding.params.insert("theme".to_string(), theme_name.clone());
                    finding.params.insert("key".to_string(), key.to_string());
                    finding.params.insert("font".to_string(), font.clone());
                    finding.details = Some(json!({
                        "font": font,
                        "allowed": allowed_fonts.clone()
                    }));
                    add_finding(&mut findings, &mut ids, &options.ignored, finding);
                }
            }
        }
    }

    // Slide content findings.
    let mut slide_keys: Vec<String> = state.slides.keys().cloned().collect();
    for key in options.content.keys() {
        if !slide_keys.contains(key) {
            slide_keys.push(key.clone());
        }
    }
    slide_keys.sort_by_key(|key| key.parse::<i64>().unwrap_or(i64::MAX));
    for slide_key in slide_keys {
        let slide = state.slides.get(&slide_key);
        let values: BTreeMap<String, Value> = match options.content.get(&slide_key) {
            Some(Value::Object(map)) => map.iter().map(|(key, value)| (key.clone(), value.clone())).collect(),
            _ => BTreeMap::new(),
        };
        let mut layout_opt = layout_for(state, slide);
        if layout_opt.is_none() {
            if let Some(layout_id) = values.get("layoutId").and_then(|v| v.as_str()) {
                layout_opt = state.layouts.iter().find(|layout| layout.id == layout_id);
            }
        }
        let layout = layout_opt.or_else(|| state.layouts.first());
        let mut role_keys: Vec<String> = values.keys().cloned().collect();
        role_keys.sort();
        for role in role_keys {
            let Some(value) = values.get(&role) else {
                continue;
            };
            let Some(object) = value.as_object() else {
                continue;
            };
            let src = object
                .get("src")
                .and_then(|v| v.as_str())
                .filter(|v| !v.is_empty())
                .or_else(|| {
                    object
                        .get("media")
                        .and_then(|v| v.as_str())
                        .filter(|v| !v.is_empty())
                });
            if let Some(src) = src {
                let mut missing = object.get("missing") == Some(&Value::Bool(true));
                if let Some(media) = &options.media {
                    missing = !media.iter().any(|item| item.as_str() == src);
                }
                if missing {
                    let n = slide_key
                        .parse::<i64>()
                        .map(|value| (value + 1).to_string())
                        .unwrap_or_else(|_| slide_key.clone());
                    let mut finding = default_finding(
                        format!("media:{slide_key}:{role}"),
                        "media",
                        "error",
                        "slides-masters-review-media",
                        "Slide {n}: {role} media “{src}” is missing",
                    );
                    finding.slide_key = Some(slide_key.clone());
                    finding.role = Some(role.clone());
                    finding.params.insert("n".to_string(), n);
                    finding.params.insert("role".to_string(), role.clone());
                    finding.params.insert("src".to_string(), src.to_string());
                    finding.details = Some(json!({ "src": src }));
                    add_finding(&mut findings, &mut ids, &options.ignored, finding);
                }
                continue;
            }
            let Some(text) = object.get("text").and_then(|v| v.as_str()) else {
                continue;
            };
            let box_ = layout
                .and_then(|layout| box_of(layout, &role))
                .unwrap_or(Geometry {
                    x: 60.0,
                    y: 140.0,
                    w: 840.0,
                    h: 340.0,
                });
            let font_size = object
                .get("fontSize")
                .and_then(|v| v.as_f64())
                .filter(|value| *value > 0.0)
                .unwrap_or(18.0);
            let fit = text_fit(text, box_.w, box_.h, font_size);
            if !fit.overflow {
                continue;
            }
            let n = slide_key
                .parse::<i64>()
                .map(|value| (value + 1).to_string())
                .unwrap_or_else(|_| slide_key.clone());
            let mut finding = default_finding(
                format!("content-overflow:{slide_key}:{role}"),
                "content-overflow",
                "error",
                "slides-masters-review-content-overflow",
                "Slide {n}: {role} text needs {needed}px in a {available}px box — split the content or enlarge the box; the font size is unchanged",
            );
            finding.slide_key = Some(slide_key.clone());
            finding.role = Some(role.clone());
            finding.params.insert("n".to_string(), n);
            finding.params.insert("role".to_string(), role.clone());
            finding
                .params
                .insert("needed".to_string(), fit.needed_height.to_string());
            finding
                .params
                .insert("available".to_string(), fit.available_height.to_string());
            finding.details = Some(json!({
                "lines": fit.lines,
                "neededHeight": fit.needed_height,
                "availableHeight": fit.available_height,
                "overflow": fit.overflow,
                "fontSize": fit.font_size,
                "shrinksFont": fit.shrinks_font
            }));
            add_finding(&mut findings, &mut ids, &options.ignored, finding);
        }
    }

    findings.sort_by(|a, b| {
        let a_error = a.severity == "error";
        let b_error = b.severity == "error";
        if a_error != b_error {
            if a_error {
                std::cmp::Ordering::Less
            } else {
                std::cmp::Ordering::Greater
            }
        } else {
            a.id.cmp(&b.id)
        }
    });
    findings
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Summary {
    pub total: usize,
    pub errors: usize,
    pub warnings: usize,
}

pub fn summary(findings: &[Finding]) -> Summary {
    let mut out = Summary {
        total: findings.len(),
        errors: 0,
        warnings: 0,
    };
    for finding in findings {
        if finding.severity == "error" {
            out.errors += 1;
        } else {
            out.warnings += 1;
        }
    }
    out
}

pub fn apply_suggestion(engine: &mut Engine, finding: &Finding) -> bool {
    let Some(fix) = &finding.fix else {
        return false;
    };
    if fix.kind != "geometry" {
        return false;
    }
    let (Some(layout_id), Some(role), Some(geometry)) =
        (&fix.layout_id, &fix.role, &fix.geometry)
    else {
        return false;
    };
    engine.set_placeholder(layout_id, role, geometry.clone());
    true
}

pub fn role_finding<'a>(findings: &'a [Finding], kind: &str) -> Vec<&'a Finding> {
    findings.iter().filter(|item| item.kind == kind).collect()
}
