use super::*;
use crate::auth::{CanvasUnauthorized, CanvasUser};
use crate::tenant_scope::{authorize_scoped_canvas, CanvasAction};

pub async fn canvas_elements_svg(
    State(state): State<Arc<CanvasState>>,
    Path(canvas_id): Path<Uuid>,
    caller: CanvasUser,
) -> Result<Html<String>, CanvasUnauthorized> {
    let Ok(mut conn) = state.pool.get() else {
        return Ok(Html(String::new()));
    };

    let (org_id, bot_id) = (state.get_bot_context)(&state.pool);
    if authorize_scoped_canvas(
        &mut conn,
        canvas_id,
        CanvasAction::ViewCanvas,
        caller.user_id,
        org_id,
        bot_id,
    )
    .is_err()
    {
        return Ok(Html(String::new()));
    }

    let elements: Vec<DbCanvasElement> = canvas_elements::table
        .filter(canvas_elements::canvas_id.eq(canvas_id))
        .order(canvas_elements::z_index.asc())
        .load(&mut conn)
        .unwrap_or_else(|e| {
            log::warn!("canvas svg: failed to load elements: {e}");
            Vec::new()
        });

    let mut svg_elements = String::new();
    let needs_arrowhead = elements.iter().any(|element| {
        let kind = ElementType::from_code(element.element_type);
        kind == ElementType::Arrow || kind == ElementType::Connector
    });
    if needs_arrowhead {
        svg_elements.push_str(
            r##"<defs><marker id="arrowhead" markerWidth="10" markerHeight="7" refX="9" refY="3.5" orient="auto"><polygon points="0 0, 10 3.5, 0 7" fill="context-stroke"/></marker></defs>"##,
        );
    }
    for el in &elements {
        let svg = render_element_svg(el);
        svg_elements.push_str(&svg);
    }

    Ok(Html(svg_elements))
}

pub(crate) fn render_element_svg(element: &DbCanvasElement) -> String {
    let id = element.id;
    let x = element.x;
    let y = element.y;
    let width = element.width;
    let height = element.height;
    let rotation = element.rotation;

    let transform = if rotation != 0.0 {
        format!(
            r##" transform="rotate({rotation} {} {})""##,
            x + width / 2.0,
            y + height / 2.0
        )
    } else {
        String::new()
    };

    let kind = ElementType::from_code(element.element_type);
    let properties = crate::properties_codec::decode(&element.properties);
    let fill = properties.fill_color.as_deref().unwrap_or("transparent");
    let stroke = properties.stroke_color.as_deref().unwrap_or("#000000");
    let stroke_width = properties.stroke_width.unwrap_or(2.0);
    let opacity = properties.opacity.unwrap_or(1.0);

    match kind.as_str() {
        "rectangle" => {
            let corner_radius = properties.corner_radius.unwrap_or(0.0);
            format!(
                r##"<rect data-element-id="{id}" x="{x}" y="{y}" width="{width}" height="{height}" rx="{corner_radius}" fill="{fill}" stroke="{stroke}" stroke-width="{stroke_width}" opacity="{opacity}"{transform} class="canvas-element"/>"##
            )
        }
        "ellipse" => {
            let cx = x + width / 2.0;
            let cy = y + height / 2.0;
            let rx = width / 2.0;
            let ry = height / 2.0;
            format!(
                r##"<ellipse data-element-id="{id}" cx="{cx}" cy="{cy}" rx="{rx}" ry="{ry}" fill="{fill}" stroke="{stroke}" stroke-width="{stroke_width}" opacity="{opacity}"{transform} class="canvas-element"/>"##
            )
        }
        "line" | "arrow" => {
            let x2 = x + width;
            let y2 = y + height;
            let marker = if kind == ElementType::Arrow {
                r##" marker-end="url(#arrowhead)""##
            } else {
                ""
            };
            format!(
                r##"<line data-element-id="{id}" x1="{x}" y1="{y}" x2="{x2}" y2="{y2}" stroke="{stroke}" stroke-width="{stroke_width}" opacity="{opacity}"{marker}{transform} class="canvas-element"/>"##
            )
        }
        "text" => {
            let text = properties.text.as_deref().unwrap_or("");
            let font_size = properties.font_size.unwrap_or(16.0);
            let font_family = properties.font_family.as_deref().unwrap_or("sans-serif");
            let text_y = y + font_size;
            format!(
                r##"<text data-element-id="{id}" x="{x}" y="{text_y}" font-size="{font_size}" font-family="{font_family}" fill="{fill}" opacity="{opacity}"{transform} class="canvas-element">{text}</text>"##,
                text = html_escape(text)
            )
        }
        "freehand_path" => {
            let path_data = properties.path_data.as_deref().unwrap_or("");
            format!(
                r##"<path data-element-id="{id}" d="{path_data}" fill="none" stroke="{stroke}" stroke-width="{stroke_width}" opacity="{opacity}"{transform} class="canvas-element"/>"##
            )
        }
        "sticky" => {
            let text = properties.text.as_deref().unwrap_or("");
            let bg = properties.fill_color.as_deref().unwrap_or("#ffeb3b");
            format!(
                r##"<g data-element-id="{id}" class="canvas-element sticky-note"{transform}>
<rect x="{x}" y="{y}" width="{width}" height="{height}" fill="{bg}" stroke="#000" stroke-width="1"/>
<text x="{text_x}" y="{text_y}" font-size="14" fill="#000">{text}</text>
</g>"##,
                text_x = x + 8.0,
                text_y = y + 24.0,
                text = html_escape(text)
            )
        }
        "connector" => {
            let x2 = x + width;
            let y2 = y + height;
            let mid_x = x + (x2 - x) / 2.0;
            format!(
                r##"<path data-element-id="{id}" d="M {x} {y} C {mid_x} {y} {mid_x} {y2} {x2} {y2}" fill="none" stroke="{stroke}" stroke-width="{stroke_width}" opacity="{opacity}" marker-end="url(#arrowhead)"{transform} class="canvas-element"/>"##
            )
        }
        "frame" => format!(
            r##"<rect data-element-id="{id}" x="{x}" y="{y}" width="{width}" height="{height}" fill="none" stroke="{stroke}" stroke-width="{stroke_width}" opacity="{opacity}"{transform} class="canvas-element"/>"##
        ),
        _ => format!(
            r##"<rect data-element-id="{id}" x="{x}" y="{y}" width="{width}" height="{height}" fill="{fill}" stroke="{stroke}" stroke-width="{stroke_width}" opacity="{opacity}"{transform} class="canvas-element"/>"##
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    fn row(element_type: i16, properties: serde_json::Value) -> DbCanvasElement {
        DbCanvasElement {
            id: Uuid::nil(),
            canvas_id: Uuid::nil(),
            element_type,
            x: 1.0,
            y: 2.0,
            width: 30.0,
            height: 40.0,
            rotation: 0.0,
            z_index: 0,
            locked: false,
            properties,
            created_by: Uuid::nil(),
            created_at: Utc::now(),
            updated_at: Utc::now(),
        }
    }

    #[test]
    fn compact_properties_and_the_type_code_render_the_same_svg() {
        let compact = row(
            ElementType::Sticky.code(),
            serde_json::json!({ "$f": "#fde68a", "$t": "note" }),
        );
        let legacy = row(
            ElementType::Sticky.code(),
            serde_json::json!({ "fill_color": "#fde68a", "text": "note" }),
        );
        let compact_svg = render_element_svg(&compact);
        assert_eq!(compact_svg, render_element_svg(&legacy));
        assert!(compact_svg.contains("sticky-note"));
        assert!(compact_svg.contains("#fde68a"));
        assert!(compact_svg.contains("note"));
    }

    #[test]
    fn a_rectangle_keeps_its_corner_radius_from_a_compact_key() {
        let element = row(
            ElementType::Rectangle.code(),
            serde_json::json!({ "$f": "#fff", "$r": 4.0 }),
        );
        let svg = render_element_svg(&element);
        assert!(svg.contains(r#"rx="4""#), "{svg}");
    }
}
