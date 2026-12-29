//! #4833 — precomputed complex-field depths for one XML part.
//!
//! The save patcher and preservation validator parse many paragraphs from the
//! same `word/document.xml`. Recomputing `complex_field_depth_before` from the
//! start of the part for every paragraph is quadratic on large virtualized
//! documents and kept the autosave response open after the body was persisted.
//! One linear scan answers every paragraph lookup.

use crate::math_omml_scan::{next_tag, tag_attr};

#[derive(Debug, Clone, Default)]
pub(crate) struct FieldDepthMap {
    points: Vec<(usize, usize)>,
}

impl FieldDepthMap {
    pub(crate) fn scan(xml: &str) -> Self {
        if !xml.contains("w:fldChar") {
            return Self::default();
        }
        let mut points = Vec::new();
        let mut depth = 0usize;
        let mut pos = 0usize;
        while let Some(tag) = next_tag(xml, pos) {
            pos = tag.end;
            if crate::docx_fidelity::fields::qualified(tag.body) != "w:fldChar"
                || tag.closing
            {
                continue;
            }
            match tag_attr(tag.body, "w:fldCharType").unwrap_or("") {
                "begin" => depth += 1,
                "end" => depth = depth.saturating_sub(1),
                _ => continue,
            }
            points.push((tag.start, depth));
        }
        Self { points }
    }

    pub(crate) fn depth_before(&self, offset: usize) -> usize {
        let index = self.points.partition_point(|(pos, _)| *pos < offset);
        index
            .checked_sub(1)
            .and_then(|previous| self.points.get(previous))
            .map(|(_, depth)| *depth)
            .unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::FieldDepthMap;
    use crate::docx_fidelity::fields::complex_field_depth_before;

    #[test]
    fn field_depth_map_matches_linear_scan_for_large_documents() {
        let xml = "<w:p><w:r><w:fldChar w:fldCharType=\"begin\"/></w:r>\
            <w:r><w:t>One</w:t></w:r></w:p>\
            <w:p><w:r><w:t>Body</w:t></w:r></w:p>\
            <w:p><w:r><w:fldChar w:fldCharType=\"end\"/></w:r>\
            <w:r><w:t>Two</w:t></w:r></w:p>";
        let map = FieldDepthMap::scan(xml);
        for offset in [0, 20, xml.find("Body").expect("body"), xml.len()] {
            assert_eq!(map.depth_before(offset), complex_field_depth_before(xml, offset));
        }
        let plain = "<w:p><w:r><w:t>Plain</w:t></w:r></w:p>".repeat(2000);
        assert_eq!(FieldDepthMap::scan(&plain).depth_before(plain.len()), 0);
    }
}
