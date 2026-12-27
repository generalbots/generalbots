//! Q02 (#4719) — bounded malformed-input property checks for the Docs and
//! Slides readers that run without a server, database or network.
//!
//! The deterministic mutator mirrors `bottest/tests/fuzz_regressions.rs`: the
//! same fixed xorshift seed produces the same bounded corpus on every run, and
//! every case must return a typed `Result` without panicking or hanging. The
//! spreadsheet reader has the equivalent property in `fuzz_regressions.rs`.

struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed | 1)
    }

    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, limit: usize) -> usize {
        if limit == 0 {
            0
        } else {
            (self.next() % limit as u64) as usize
        }
    }
}

fn mutate(seed: &[u8], rng: &mut Rng) -> Vec<u8> {
    let alphabet = b"{}[]\"',:=/\\&<>%0123456789abcdefAZ_ \n\t";
    let mut out = seed.to_vec();
    for _ in 0..=rng.below(4) {
        if out.is_empty() {
            out.push(alphabet[rng.below(alphabet.len())]);
            continue;
        }
        match rng.below(4) {
            0 => {
                let at = rng.below(out.len());
                out[at] ^= 1 << rng.below(8);
            }
            1 => {
                let at = rng.below(out.len() + 1);
                out.insert(at, alphabet[rng.below(alphabet.len())]);
            }
            2 => {
                let at = rng.below(out.len());
                out.remove(at);
            }
            _ => {
                let at = rng.below(out.len());
                let len = 1 + rng.below(out.len() - at);
                out.truncate(at + len);
            }
        }
    }
    out
}

const HOSTILE_SEEDS: &[&[u8]] = &[
    b"",
    b"PK\x03\x04",
    b"PK\x03\x04\x14\x00\x00\x00",
    b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1",
    b"<?xml version=\"1.0\"?><workbook/>",
    b"<!DOCTYPE d [<!ENTITY a \"aaaaaaaaaa\"><!ENTITY b \"&a;&a;&a;&a;\">]><d>&b;</d>",
    b"<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:body/></w:document>",
    b"<p:presentation xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\"/>",
];

fn bounded_corpus() -> Vec<Vec<u8>> {
    let mut rng = Rng::new(0x4719_4719_4719_4719);
    let mut cases = Vec::new();
    for seed in HOSTILE_SEEDS {
        for _ in 0..64 {
            cases.push(mutate(seed, &mut rng));
        }
    }
    cases
}

#[test]
fn docs_readers_return_typed_results_for_malformed_bounded_input() {
    for case in bounded_corpus() {
        let _ = botdocs::ooxml::load_docx_preserving(&case);
        let _ = botdocs::storage::convert_docx_to_html(&case);
    }
}

#[test]
fn slides_reader_returns_typed_results_for_malformed_bounded_input() {
    for case in bounded_corpus() {
        let _ = botslides::ooxml::load_pptx_preserving(&case);
    }
}
