use super::*;

impl SlidesDelta {
    pub(super) fn process_loop(
        &mut self,
        batch_id: &str,
        handler: &mut dyn FnMut(&str, &Value) -> HandlerResult,
    ) {
        loop {
            if self.pending.is_some() {
                return;
            }
            let next = match self.batches.get_mut(batch_id) {
                Some(batch) => {
                    if batch.cancelled || batch.halted {
                        batch.queue.clear();
                        None
                    } else if batch.queue.is_empty() {
                        None
                    } else {
                        Some(batch.queue.remove(0))
                    }
                }
                None => return,
            };
            let mut item = match next {
                Some(item) => item,
                None => {
                    self.finalize_batch(batch_id);
                    return;
                }
            };
            if item.operation_id.is_none() {
                let (batch_name, kind) = match self.batches.get(batch_id) {
                    Some(batch) => (batch.batch_id.clone(), item.kind.clone()),
                    None => return,
                };
                if let Some(batch) = self.batches.get_mut(batch_id) {
                    batch.seq += 1;
                    let suffix = if kind == "title" { "rename" } else { "insert" };
                    item.operation_id = Some(format!("{}:{}:{}", batch_name, suffix, batch.seq));
                }
            }
            let (url, body) = self.build_body(batch_id, &item);
            self.calls.push(Call {
                url: url.clone(),
                body: body.clone(),
            });
            match handler(&url, &body) {
                HandlerResult::Ready(response) => {
                    self.handle_response(batch_id, &item, response);
                }
                HandlerResult::Pending => {
                    self.pending = Some(PendingCall {
                        batch_id: batch_id.to_string(),
                        item,
                    });
                    return;
                }
            }
        }
    }

    pub(super) fn resolve_pending(
        &mut self,
        response: HttpResponse,
        handler: &mut dyn FnMut(&str, &Value) -> HandlerResult,
    ) {
        let Some(pending) = self.pending.take() else {
            return;
        };
        self.handle_response(&pending.batch_id, &pending.item, response);
        self.process_loop(&pending.batch_id, handler);
    }

    pub(super) fn apply(
        &mut self,
        payload: &Value,
        handler: &mut dyn FnMut(&str, &Value) -> HandlerResult,
    ) -> String {
        let batch = self.create_batch(payload);
        let batch_id = batch.batch_id.clone();
        let explicit_target = payload
            .get("file")
            .and_then(|value| value.as_str())
            .map(|value| !real_deck(value).is_empty())
            .unwrap_or(false);
        self.batches.insert(batch_id.clone(), batch);
        if !explicit_target || self.batches[&batch_id].deck_id.is_empty() {
            self.toast("slides-deck-error", "error");
            return batch_id;
        }
        let ops = payload
            .get("ops")
            .and_then(|value| value.as_array())
            .cloned()
            .unwrap_or_default();
        for op in ops {
            if op.is_null() {
                continue;
            }
            match op.get("op").and_then(|value| value.as_str()).unwrap_or("") {
                "add_slide" => {
                    let item = item_from_op(&op);
                    self.enqueue(&batch_id, item);
                }
                "finalize" => {
                    if let Some(batch) = self.batches.get_mut(&batch_id) {
                        batch.finalize = true;
                    }
                }
                "fill" => {
                    let field = op
                        .get("field")
                        .and_then(|value| value.as_str())
                        .unwrap_or("")
                        .to_lowercase();
                    let value = op.get("value").cloned().unwrap_or(Value::Null);
                    if field.contains("title") {
                        let item = SlideItem {
                            kind: "title".to_string(),
                            layout: String::new(),
                            position: None,
                            title: clean(value.as_str().unwrap_or("")),
                            body: String::new(),
                            operation_id: None,
                        };
                        self.enqueue(&batch_id, item);
                    } else if field.contains("body") || field.contains("slide") {
                        for entry in split_slides(&value) {
                            let item = slide_item(&entry);
                            self.enqueue(&batch_id, item);
                        }
                    }
                }
                _ => {}
            }
        }
        self.process_loop(&batch_id, handler);
        batch_id
    }

    pub(super) fn retry(
        &mut self,
        batch_id: &str,
        handler: &mut dyn FnMut(&str, &Value) -> HandlerResult,
    ) {
        match self.batches.get_mut(batch_id) {
            Some(batch) => {
                if batch.cancelled || batch.failed_items.is_empty() {
                    return;
                }
                let items: Vec<SlideItem> = batch.failed_items.drain(..).collect();
                batch.last_error = None;
                batch.refreshed = false;
                for item in &items {
                    batch.queue.push(item.clone());
                }
            }
            None => return,
        }
        self.process_loop(batch_id, handler);
    }

    pub(super) fn call_bodies(&self, url: &str) -> Vec<Value> {
        self.calls
            .iter()
            .filter(|call| call.url == url)
            .map(|call| call.body.clone())
            .collect()
    }

    pub(super) fn toasts_of(&self, kind: &str) -> Vec<&Toast> {
        self.toasts
            .iter()
            .filter(|toast| kind.is_empty() || toast.kind == kind)
            .collect()
    }
}
