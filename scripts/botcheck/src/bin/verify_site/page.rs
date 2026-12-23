use html5ever::tendril::StrTendril;
use html5ever::tokenizer::states::RawKind::{Rawtext, ScriptData};
use html5ever::tokenizer::{
    BufferQueue, TagKind, Token, TokenSink, TokenSinkResult, Tokenizer, TokenizerOpts,
};
use std::cell::RefCell;
use std::collections::BTreeSet;

#[derive(Default)]
pub(super) struct Page {
    pub h1: usize,
    pub hrefs: BTreeSet<String>,
    pub body: String,
    pub title: String,
}

#[derive(Default)]
struct PageTokens {
    page: Page,
    in_body: usize,
    in_title: bool,
    skip: usize,
    previous_token_was_text: bool,
}

impl PageTokens {
    fn append_text(&mut self, text: &str) {
        if self.in_title {
            self.page.title.push_str(text);
        }
        if self.in_body > 0 && self.skip == 0 {
            // The old checker joins text runs across tags with a space.
            if !self.previous_token_was_text {
                self.page.body.push(' ');
            }
            self.page.body.push_str(text);
        }
        self.previous_token_was_text = true;
    }

    fn close(&mut self, tag: &str) {
        match tag {
            // Match the legacy verifier's text span around data-pagefind-body.
            "div" => self.in_body = self.in_body.saturating_sub(1),
            "title" => self.in_title = false,
            "script" | "style" => self.skip = self.skip.saturating_sub(1),
            _ => {}
        }
    }
}

struct Sink(RefCell<PageTokens>);

impl TokenSink for Sink {
    type Handle = ();

    fn process_token(&self, token: Token, _line: u64) -> TokenSinkResult<()> {
        let mut state = self.0.borrow_mut();
        match token {
            Token::CharacterTokens(text) => state.append_text(&text),
            Token::NullCharacterToken => state.append_text("\0"),
            Token::ParseError(_) => {}
            Token::TagToken(tag) => {
                state.previous_token_was_text = false;
                let name = tag.name.as_ref();
                if tag.kind == TagKind::EndTag {
                    state.close(name);
                    return TokenSinkResult::Continue;
                }
                match name {
                    "h1" => state.page.h1 += 1,
                    "a" => {
                        if let Some(href) = tag.attrs.iter().find(|attr| {
                            let local: &str = attr.name.local.as_ref();
                            local == "href" && !attr.value.is_empty()
                        }) {
                            state.page.hrefs.insert(href.value.to_string());
                        }
                    }
                    "div" => {
                        if tag
                            .attrs
                            .iter()
                            .any(|attr| {
                                let local: &str = attr.name.local.as_ref();
                                local == "data-pagefind-body"
                            })
                        {
                            state.in_body += 1;
                        }
                    }
                    "title" => state.in_title = true,
                    "style" | "script" => state.skip += 1,
                    _ => {}
                }
                if tag.self_closing {
                    state.close(name);
                } else if name == "script" {
                    return TokenSinkResult::RawData(ScriptData);
                } else if name == "style" {
                    return TokenSinkResult::RawData(Rawtext);
                }
            }
            _ => state.previous_token_was_text = false,
        }
        TokenSinkResult::Continue
    }
}

pub(super) fn read(text: &str) -> Page {
    let input = BufferQueue::default();
    input.push_back(StrTendril::from(text));
    let tokenizer = Tokenizer::new(Sink(RefCell::default()), TokenizerOpts::default());
    let _ = tokenizer.feed(&input);
    tokenizer.end();
    tokenizer.sink.0.into_inner().page
}
