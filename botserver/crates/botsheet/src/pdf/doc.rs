//! Low-level PDF object assembly shared by the workbook exporter and the
//! range report printer (#3200).
//!
//! Objects are collected in memory; [`PdfDoc::finish`] writes the catalog, the
//! page tree, the two base fonts and a byte-exact xref table. There is no
//! timestamp and no random id anywhere in the file, so rendering the same
//! workbook twice produces identical bytes.

/// Object numbers of the four structural objects emitted before the pages:
/// catalog, page tree, regular font and bold font.
pub(super) const HEADER_OBJECTS: u32 = 4;

/// Accumulates PDF objects and emits the final byte stream.
pub(super) struct PdfDoc {
    objects: Vec<Vec<u8>>,
    page_refs: Vec<u32>,
}

impl PdfDoc {
    pub(super) fn new() -> Self {
        Self {
            objects: Vec::new(),
            page_refs: Vec::new(),
        }
    }

    pub(super) fn page_count(&self) -> usize {
        self.page_refs.len()
    }

    /// Pushes an object body and returns its absolute object number.
    fn push_object(&mut self, body: &[u8]) -> u32 {
        self.objects.push(body.to_vec());
        (self.objects.len() as u32) + HEADER_OBJECTS
    }

    /// Pushes a content stream as a proper `<< /Length >> stream ... endstream`
    /// object. A bare `BT ... ET` body is not a stream: readers accept the file
    /// but render a blank page (#2150 SHEET-10 step 3).
    pub(super) fn push_stream(&mut self, content: &[u8]) -> u32 {
        let mut body = format!("<< /Length {} >>\nstream\n", content.len()).into_bytes();
        body.extend_from_slice(content);
        body.extend_from_slice(b"\nendstream");
        self.push_object(&body)
    }

    /// Adds one page whose content stream is `content`, referencing both base
    /// fonts so a page can mix regular and bold runs.
    pub(super) fn add_page(
        &mut self,
        width: f32,
        height: f32,
        content: &[u8],
    ) -> Result<u32, String> {
        if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
            return Err("page size must be a positive finite value".to_string());
        }
        let stream_obj = self.push_stream(content);
        let page_body = format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w} {h}] \
             /Resources << /Font << /F1 3 0 R /F2 4 0 R >> >> /Contents {stream} 0 R >>",
            w = width as u32,
            h = height as u32,
            stream = stream_obj,
        );
        let page_ref = self.push_object(page_body.as_bytes());
        self.page_refs.push(page_ref);
        Ok(page_ref)
    }

    /// Serializes the object list with the catalog, pages tree, font objects,
    /// xref table and trailer.
    pub(super) fn finish(self) -> Vec<u8> {
        let mut out: Vec<u8> = Vec::with_capacity(4096);
        out.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");
        let mut offsets: Vec<usize> =
            Vec::with_capacity(self.objects.len() + HEADER_OBJECTS as usize);

        let mut emit = |out: &mut Vec<u8>, body: &[u8]| -> u32 {
            let obj_num = (offsets.len() + 1) as u32;
            offsets.push(out.len());
            out.extend_from_slice(format!("{obj_num} 0 obj\n").as_bytes());
            out.extend_from_slice(body);
            out.extend_from_slice(b"\nendobj\n");
            obj_num
        };

        emit(&mut out, b"<< /Type /Catalog /Pages 2 0 R >>");
        let pages_kids: Vec<String> = self.page_refs.iter().map(|p| format!("{p} 0 R")).collect();
        let pages_body = format!(
            "<< /Type /Pages /Kids [{}] /Count {} >>",
            pages_kids.join(" "),
            self.page_refs.len()
        );
        emit(&mut out, pages_body.as_bytes());
        emit(
            &mut out,
            b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>",
        );
        emit(
            &mut out,
            b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>",
        );
        for body in &self.objects {
            emit(&mut out, body);
        }

        let xref_offset = out.len();
        out.extend_from_slice(b"xref\n");
        out.extend_from_slice(format!("0 {}\n", offsets.len() + 1).as_bytes());
        out.extend_from_slice(b"0000000000 65535 f \n");
        for offset in &offsets {
            out.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
        }
        out.extend_from_slice(
            format!(
                "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_offset}\n%%EOF\n",
                offsets.len() + 1
            )
            .as_bytes(),
        );
        out
    }
}
