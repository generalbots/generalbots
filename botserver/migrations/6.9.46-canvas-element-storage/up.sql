-- #3467 — Canvas element storage: a lossless, reversible compaction.
--
-- Two wastes were measured on `canvas_elements`:
--   1. `element_type` was a VARCHAR(255) repeating labels such as "rectangle"
--      (varlena header + 9 bytes) on every row. The domain already models the
--      type as an enum, so the row stores the same enum as a SMALLINT code.
--   2. `properties` repeated the long JSONB keys `fill_color`,
--      `stroke_width`, ... on every element. The keys are renamed to the
--      documented codes in `botcanvas/src/properties_codec.rs`.
--
-- No geometry column changes type: x/y/width/height/rotation stay
-- DOUBLE PRECISION, and JSON number values are copied byte-for-byte. Unknown
-- element labels and unknown property keys are preserved verbatim so the down
-- migration regenerates the original rows.

-- 1. Compact the known property keys. Unknown keys pass through unchanged.
UPDATE canvas_elements
SET properties = COALESCE((
        SELECT jsonb_object_agg(
            CASE key
                WHEN 'fill_color' THEN '$f'
                WHEN 'stroke_color' THEN '$s'
                WHEN 'stroke_width' THEN '$w'
                WHEN 'opacity' THEN '$o'
                WHEN 'text' THEN '$t'
                WHEN 'font_size' THEN '$z'
                WHEN 'font_family' THEN '$ff'
                WHEN 'text_align' THEN '$ta'
                WHEN 'image_url' THEN '$i'
                WHEN 'path_data' THEN '$p'
                WHEN 'corner_radius' THEN '$r'
                WHEN 'start_arrow' THEN '$sa'
                WHEN 'end_arrow' THEN '$ea'
                ELSE key
            END,
            value
        )
        FROM jsonb_each(properties)
    ), '{}'::jsonb)
WHERE properties <> '{}'::jsonb
  AND jsonb_typeof(properties) = 'object';

-- 2. Keep labels the domain enum does not know (the read path already falls
--    back to "rectangle", but the down migration must be able to restore them).
UPDATE canvas_elements
SET properties = CASE
        WHEN jsonb_typeof(properties) = 'object'
            THEN jsonb_set(properties, '{$type}', to_jsonb(element_type), true)
        ELSE jsonb_build_object('$type', element_type)
    END
WHERE element_type NOT IN (
    'rectangle', 'ellipse', 'line', 'arrow', 'freehand_path',
    'text', 'image', 'sticky', 'frame', 'connector'
);

-- 3. Store the enum as the same small integer the Rust model uses. Code 0 is
--    the unknown label preserved in `properties->>'$type'` above.
ALTER TABLE canvas_elements
    ALTER COLUMN element_type TYPE SMALLINT
    USING CASE element_type
        WHEN 'rectangle' THEN 1
        WHEN 'ellipse' THEN 2
        WHEN 'line' THEN 3
        WHEN 'arrow' THEN 4
        WHEN 'freehand_path' THEN 5
        WHEN 'text' THEN 6
        WHEN 'image' THEN 7
        WHEN 'sticky' THEN 8
        WHEN 'frame' THEN 9
        WHEN 'connector' THEN 10
        ELSE 0
    END;

-- 4. The meeting whiteboard table uses the same shape of waste. Its labels
--    come from the `ShapeType` enum (`Rectangle`, ...), but older writers also
--    used lowercase. Codes 1..12 are that enum; code 0 keeps the original
--    label in `properties->>'$type'` so the down migration is exact.
UPDATE whiteboard_elements
SET properties = CASE
        WHEN jsonb_typeof(properties) = 'object'
            THEN jsonb_set(properties, '{$type}', to_jsonb(element_type), true)
        ELSE jsonb_build_object('$type', element_type)
    END
WHERE element_type NOT IN (
    'Rectangle', 'Ellipse', 'Line', 'Arrow', 'Freehand', 'Text',
    'Image', 'Sticky', 'Polygon', 'Triangle', 'Diamond', 'Star'
);

ALTER TABLE whiteboard_elements
    ALTER COLUMN element_type TYPE SMALLINT
    USING CASE element_type
        WHEN 'Rectangle' THEN 1
        WHEN 'rectangle' THEN 1
        WHEN 'Ellipse' THEN 2
        WHEN 'ellipse' THEN 2
        WHEN 'Line' THEN 3
        WHEN 'line' THEN 3
        WHEN 'Arrow' THEN 4
        WHEN 'arrow' THEN 4
        WHEN 'Freehand' THEN 5
        WHEN 'freehand' THEN 5
        WHEN 'Text' THEN 6
        WHEN 'text' THEN 6
        WHEN 'Image' THEN 7
        WHEN 'image' THEN 7
        WHEN 'Sticky' THEN 8
        WHEN 'sticky' THEN 8
        WHEN 'Polygon' THEN 9
        WHEN 'polygon' THEN 9
        WHEN 'Triangle' THEN 10
        WHEN 'triangle' THEN 10
        WHEN 'Diamond' THEN 11
        WHEN 'diamond' THEN 11
        WHEN 'Star' THEN 12
        WHEN 'star' THEN 12
        ELSE 0
    END;
