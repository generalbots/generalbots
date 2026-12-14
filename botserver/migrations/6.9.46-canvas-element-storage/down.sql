-- #3467 — reverse of 6.9.46-canvas-element-storage. Every value written by the
-- up migration is restored: the enum code maps back to its label (code 0 uses
-- the original label kept in `properties->>'$type'`), and the compact property
-- keys are expanded to the long names.

ALTER TABLE canvas_elements
    ALTER COLUMN element_type TYPE VARCHAR(255)
    USING CASE element_type
        WHEN 1 THEN 'rectangle'
        WHEN 2 THEN 'ellipse'
        WHEN 3 THEN 'line'
        WHEN 4 THEN 'arrow'
        WHEN 5 THEN 'freehand_path'
        WHEN 6 THEN 'text'
        WHEN 7 THEN 'image'
        WHEN 8 THEN 'sticky'
        WHEN 9 THEN 'frame'
        WHEN 10 THEN 'connector'
        WHEN 0 THEN COALESCE(properties->>'$type', 'rectangle')
        ELSE 'rectangle'
    END;

UPDATE canvas_elements
SET properties = properties - '$type'
WHERE jsonb_typeof(properties) = 'object' AND properties ? '$type';

UPDATE canvas_elements
SET properties = COALESCE((
        SELECT jsonb_object_agg(
            CASE key
                WHEN '$f' THEN 'fill_color'
                WHEN '$s' THEN 'stroke_color'
                WHEN '$w' THEN 'stroke_width'
                WHEN '$o' THEN 'opacity'
                WHEN '$t' THEN 'text'
                WHEN '$z' THEN 'font_size'
                WHEN '$ff' THEN 'font_family'
                WHEN '$ta' THEN 'text_align'
                WHEN '$i' THEN 'image_url'
                WHEN '$p' THEN 'path_data'
                WHEN '$r' THEN 'corner_radius'
                WHEN '$sa' THEN 'start_arrow'
                WHEN '$ea' THEN 'end_arrow'
                ELSE key
            END,
            value
        )
        FROM jsonb_each(properties)
    ), '{}'::jsonb)
WHERE properties <> '{}'::jsonb
  AND jsonb_typeof(properties) = 'object';

-- Meeting whiteboard element types (codes 1..12 from the `ShapeType` enum).
ALTER TABLE whiteboard_elements
    ALTER COLUMN element_type TYPE VARCHAR(255)
    USING CASE element_type
        WHEN 1 THEN 'Rectangle'
        WHEN 2 THEN 'Ellipse'
        WHEN 3 THEN 'Line'
        WHEN 4 THEN 'Arrow'
        WHEN 5 THEN 'Freehand'
        WHEN 6 THEN 'Text'
        WHEN 7 THEN 'Image'
        WHEN 8 THEN 'Sticky'
        WHEN 9 THEN 'Polygon'
        WHEN 10 THEN 'Triangle'
        WHEN 11 THEN 'Diamond'
        WHEN 12 THEN 'Star'
        WHEN 0 THEN COALESCE(properties->>'$type', 'Rectangle')
        ELSE 'Rectangle'
    END;

UPDATE whiteboard_elements
SET properties = properties - '$type'
WHERE jsonb_typeof(properties) = 'object' AND properties ? '$type';
