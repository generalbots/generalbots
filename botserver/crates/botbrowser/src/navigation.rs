//! History navigation helpers for live browser sessions (#4728).

use std::time::Duration;

use anyhow::{Context, Result};
use chromiumoxide::page::Page;

use super::{BrowserSession, PageState};

impl BrowserSession {
    async fn read_state_after_action(&self, page: &Page) -> Result<PageState> {
        let current_url = page.url().await.ok().flatten().unwrap_or_else(String::new);
        if !current_url.is_empty() {
            crate::url_policy::validate_navigation_target(&current_url)
                .await
                .map_err(anyhow::Error::msg)?;
        }
        let title = page.get_title().await.ok().flatten().unwrap_or_else(String::new);
        let text_content = super::extract_page_text(page).await;
        *self.current_url.lock().await = current_url.clone();
        *self.title.lock().await = title.clone();
        Ok(PageState {
            url: current_url,
            title,
            text_snippet: text_content.chars().take(3000).collect(),
            text_length: text_content.len(),
        })
    }

    async fn run_history_action(&self, script: &str) -> Result<PageState> {
        let page = self.page.lock().await;
        page.evaluate(script)
            .await
            .context("Failed to run browser history action")?;
        tokio::time::sleep(Duration::from_millis(500)).await;
        self.read_state_after_action(&page).await
    }

    pub async fn go_back(&self) -> Result<PageState> {
        self.run_history_action("history.back()").await
    }

    pub async fn go_forward(&self) -> Result<PageState> {
        self.run_history_action("history.forward()").await
    }

    pub async fn reload(&self) -> Result<PageState> {
        let page = self.page.lock().await;
        page.evaluate("window.location.reload()")
            .await
            .context("Failed to reload browser page")?;
        tokio::time::sleep(Duration::from_millis(800)).await;
        self.read_state_after_action(&page).await
    }
}
