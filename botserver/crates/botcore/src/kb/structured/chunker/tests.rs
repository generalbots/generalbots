    use super::super::SourceKind;
    use super::*;

    fn acl() -> AclMetadata {
        AclMetadata::private("tenant-a")
    }

    fn chunk_doc(doc: &str, file: &str, version: &str, text: &str) -> Vec<StructuredChunk> {
        StructureAwareChunker::default().chunk_document(doc, "t", file, version, text, &acl())
    }

    fn chunk(text: &str) -> Vec<StructuredChunk> {
        chunk_doc("d", "f", "1", text)
    }

    fn chunk_with(options: ChunkOptions, text: &str) -> Vec<StructuredChunk> {
        StructureAwareChunker::new(options).chunk_document("d", "t", "f", "1", text, &acl())
    }

    #[test]
    fn clause_chunk_carries_section_and_page() {
        let text =
            "# Employment\n## Termination\n[[PAGE:12]]\n7.3 Termination Notice\nThe notice period is ninety days.";
        let chunks = chunk_doc("contract", "contract.docx", "3", &text);
        let clause = chunks.iter().find(|c| c.source.locator == "7.3");
        assert!(clause.is_some());
        if let Some(c) = clause {
            assert_eq!(c.source.page, Some(12));
            assert_eq!(c.source.kind, SourceKind::Clause);
            assert!(c.heading_path.iter().any(|h| h.contains("Termination")));
            assert_eq!(c.citation().file, "contract.docx");
            assert_eq!(c.citation().version, "3");
        }
    }

    #[test]
    fn inline_markers_address_page_slide_and_cell() {
        let text =
            "[[PAGE:4]]\nPage four body.\n[[SLIDE:5]]\nQuarterly revenue.\n[[CELL:B2]]\nCell total body.";
        let chunks = chunk(text);
        let find = |locator: &str| {
            chunks
                .iter()
                .find(|c| c.source.locator == locator)
                .map(|c| (&c.source.kind, c.source.page))
        };
        assert_eq!(find("4"), Some((&SourceKind::Page, Some(4))));
        assert_eq!(find("5"), Some((&SourceKind::Slide, Some(4))));
        assert_eq!(find("B2"), Some((&SourceKind::Cell, Some(4))));
    }

    #[test]
    fn sheet_marker_creates_section_address() {
        let chunks = chunk("[[SHEET:Q1]]\nSummary body for the quarter.");
        assert_eq!(chunks.len(), 1);
        assert_eq!(chunks[0].source.kind, SourceKind::Section);
        assert_eq!(chunks[0].source.locator, "Q1");
        assert_eq!(chunks[0].source.page, Some(1));
    }

    #[test]
    fn form_feeds_advance_page_numbers() {
        let chunks = chunk("Alpha body.\n# Part A\u{000c}Beta body.\n# Part B");
        assert_eq!(chunks.len(), 2);
        assert_eq!(chunks[0].source.page, Some(1));
        assert_eq!(chunks[1].source.page, Some(2));
        assert_eq!(chunks[0].content, "Alpha body.");
        assert_eq!(chunks[1].content, "Beta body.");
    }

    #[test]
    fn markdown_headings_build_hierarchical_path() {
        let chunks = chunk("# Intro\n## Details\nBody under details.\n### Deep\nDeep body.");
        assert_eq!(chunks.len(), 2);
        assert_eq!(chunks[0].heading_path, ["Intro", "Details"]);
        assert_eq!(chunks[1].heading_path, ["Intro", "Details", "Deep"]);
    }

    #[test]
    fn stable_ids_repeat_and_change_on_edit() {
        let text = "7.3 Notice\nThe notice period is ninety days from the effective date.";
        let first = chunk(text);
        let second = chunk(text);
        assert_eq!(first.len(), second.len());
        assert_eq!(first[0].id, second[0].id);

        let edited = chunk_doc("d", "f", "2", text);
        assert_ne!(first[0].id, edited[0].id);
    }

    #[test]
    fn rechunking_same_text_is_deterministic() {
        let text =
            "# Guide\n7.3 Notice\nThe notice period is ninety days.\n[[SLIDE:2]]\nSlide body.";
        let first = chunk(text);
        let second = chunk(text);
        assert!(!first.is_empty());
        assert_eq!(first, second);
    }

    #[test]
    fn long_sections_are_windowed_within_max_chars() {
        let options = ChunkOptions {
            max_chars: 120,
            overlap_chars: 20,
        };
        let chunks = chunk_with(options, &"Section text repeats. ".repeat(40));
        assert!(chunks.len() > 1);
        assert!(chunks.iter().all(|c| c.content.chars().count() <= 120));
    }

    #[test]
    fn windows_overlap_by_configured_amount() {
        let options = ChunkOptions {
            max_chars: 100,
            overlap_chars: 20,
        };
        let chunks = chunk_with(options, &"word ".repeat(60));
        assert!(chunks.len() >= 2);
        for pair in chunks.windows(2) {
            let prev: Vec<char> = pair[0].content.chars().collect();
            let next: Vec<char> = pair[1].content.chars().collect();
            let tail: String = prev[prev.len() - 20..].iter().collect();
            let head: String = next[..20].iter().collect();
            assert_eq!(tail, head);
        }
    }

    #[test]
    fn prose_clause_number_stays_in_body() {
        let c = chunk("Clause 7.3: the notice period is ninety days and ZORBLAXKEY applies.");
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].source.kind, SourceKind::Page);
        assert!(c[0].content.contains("ZORBLAXKEY"));
    }

    #[test]
    fn short_clause_heading_keeps_locator() {
        let c = chunk("Clause 7.3 Notice\nBody.");
        assert!(c.iter().any(|x| x.source.kind == SourceKind::Clause));
        assert!(c.iter().any(|x| x.source.locator == "7.3"));
    }

    #[test]
    fn heading_text_is_embedded_in_content() {
        let c = chunk("Clause 7.3 Notice\nBody.");
        assert!(c.iter().any(|x| x.content.contains("Clause 7.3 Notice")));
    }
