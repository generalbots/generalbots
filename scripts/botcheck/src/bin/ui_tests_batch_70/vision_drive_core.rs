//! Transport, session and reopen state machine for the Vision -> Drive model.

use super::vision_drive_bytes::checksum;
use super::vision_drive_format::{
    exists_in, file_name_of, folder_of, join_path, reviewed_text, serialize, unique_file_name,
    Output, Record,
};
use std::collections::BTreeMap;
#[derive(Clone, Debug, Default)]
pub struct SaveError {
    pub status: u16,
    pub message: String,
    pub ambiguous: bool,
}

#[derive(Clone, Debug)]
pub struct WriteSnapshot {
    pub path: String,
    pub content: String,
}

#[derive(Clone, Debug)]
pub struct Receipt {
    pub id: String,
    pub bucket: String,
    pub path: String,
    pub folder: String,
    pub file_name: String,
    pub version: Option<String>,
    pub checksum: String,
    pub recovered: bool,
}

#[derive(Clone, Debug, Default)]
pub struct FakeTransport {
    pub files: BTreeMap<String, String>,
    pub writes: Vec<WriteSnapshot>,
    pub reads: Vec<String>,
    pub fail_next: Option<SaveError>,
    pub lose_ack: bool,
}

impl FakeTransport {
    pub fn list(&self, folder: &str) -> Vec<String> {
        self.files
            .keys()
            .filter(|path| folder_of(path) == folder)
            .map(|path| file_name_of(path))
            .collect()
    }

    pub fn write(&mut self, path: &str, content: &str) -> Result<Receipt, SaveError> {
        if let Some(error) = self.fail_next.take() {
            return Err(error);
        }
        self.files.insert(path.to_string(), content.to_string());
        self.writes.push(WriteSnapshot {
            path: path.to_string(),
            content: content.to_string(),
        });
        if self.lose_ack {
            self.lose_ack = false;
            return Err(SaveError {
                status: 0,
                message: "connection lost".to_string(),
                ambiguous: true,
            });
        }
        Ok(Receipt {
            id: format!("b1/{path}"),
            bucket: "b1".to_string(),
            path: path.to_string(),
            folder: folder_of(path),
            file_name: file_name_of(path),
            version: None,
            checksum: String::new(),
            recovered: false,
        })
    }

    pub fn read(&self, path: &str) -> Result<String, SaveError> {
        match self.files.get(path) {
            Some(value) => Ok(value.clone()),
            None => Err(SaveError {
                status: 404,
                message: "HTTP 404".to_string(),
                ambiguous: false,
            }),
        }
    }

    pub fn versions(&self) -> Vec<(String, String)> {
        vec![(
            "2026-12-15T10:05:00Z".to_string(),
            "v/2026-12-15T10:05:00Z".to_string(),
        )]
    }
}

#[derive(Clone, Debug)]
pub struct Session {
    pub record: Record,
    pub output: Option<Output>,
    pub state: String,
    pub error: String,
    pub stage: String,
    pub attempts: usize,
    pub uncertain: bool,
    pub receipt: Option<Receipt>,
    pub recovery: String,
    pub review_folder: String,
    pub review_file_name: String,
    pub review_format: String,
    pub review_text: String,
}

impl Session {
    pub fn create(
        record: Record,
        folder: &str,
        format: Option<&str>,
        reviewed: Option<&str>,
        existing_names: &[String],
    ) -> Self {
        let output = serialize(record.clone(), folder, format, reviewed, existing_names, None);
        let ok = output.ok;
        Self {
            review_folder: folder.to_string(),
            review_file_name: String::new(),
            review_format: format.map(str::to_string).unwrap_or_default(),
            review_text: reviewed_text(&record, reviewed),
            record,
            output: if ok { Some(output.clone()) } else { None },
            state: if ok { "draft".to_string() } else { "failed".to_string() },
            error: if ok { String::new() } else { output.error },
            stage: if ok { "draft".to_string() } else { "serialize".to_string() },
            attempts: 0,
            uncertain: false,
            receipt: None,
            recovery: String::new(),
        }
    }

    pub fn begin(&mut self) -> bool {
        if matches!(self.state.as_str(), "writing" | "saved" | "cancelled") {
            return false;
        }
        self.state = "writing".to_string();
        self.attempts += 1;
        self.stage = if self.attempts > 1 || self.uncertain {
            "resolve".to_string()
        } else {
            "write".to_string()
        };
        true
    }

    pub fn cancel(&mut self) -> bool {
        if matches!(self.state.as_str(), "writing" | "saved") {
            return false;
        }
        self.state = "cancelled".to_string();
        self.stage = "cancelled".to_string();
        true
    }

    pub fn fail(&mut self, error: SaveError) -> &mut Self {
        let ambiguous = error.ambiguous
            || error.status == 0
            || error.status == 408
            || error.status == 429
            || (error.status >= 500 && error.status != 507);
        self.state = if ambiguous { "uncertain" } else { "failed" }.to_string();
        self.uncertain = ambiguous;
        self.error = if error.message.is_empty() {
            "save_failed".to_string()
        } else {
            error.message
        };
        self.stage = "failed".to_string();
        self
    }

    pub fn succeed(&mut self, receipt: Option<Receipt>) -> &mut Self {
        self.state = "saved".to_string();
        self.uncertain = false;
        self.error.clear();
        self.stage = "saved".to_string();
        let output = self.output.clone();
        let path = match &receipt {
            Some(value) if !value.path.is_empty() => value.path.clone(),
            _ => output.as_ref().map(|item| item.path.clone()).unwrap_or_default(),
        };
        let bucket = receipt
            .as_ref()
            .map(|value| value.bucket.clone())
            .unwrap_or_default();
        let id = match &receipt {
            Some(value) if !value.id.is_empty() => value.id.clone(),
            _ => {
                if bucket.is_empty() {
                    path.clone()
                } else {
                    format!("{bucket}/{path}")
                }
            }
        };
        let checksum_value = match &receipt {
            Some(value) if !value.checksum.is_empty() => value.checksum.clone(),
            _ => output
                .as_ref()
                .map(|item| item.checksum.clone())
                .unwrap_or_default(),
        };
        self.receipt = Some(Receipt {
            id,
            bucket,
            folder: folder_of(&path),
            file_name: file_name_of(&path),
            path,
            version: receipt.and_then(|value| value.version),
            checksum: checksum_value,
            recovered: false,
        });
        self
    }

    fn adopt(&mut self, path: &str) -> &mut Self {
        self.recovery = "adopted".to_string();
        let receipt = Some(Receipt {
            id: path.to_string(),
            bucket: String::new(),
            path: path.to_string(),
            folder: folder_of(path),
            file_name: file_name_of(path),
            version: None,
            checksum: String::new(),
            recovered: false,
        });
        self.succeed(receipt);
        if let Some(item) = &mut self.receipt {
            item.recovered = true;
            if let Some(output) = &self.output {
                item.checksum = output.checksum.clone();
            }
        }
        self
    }

    fn rename(&mut self, file_name: String) {
        if let Some(output) = &mut self.output {
            output.file_name = file_name;
            output.path = join_path(&output.folder, &output.file_name);
        }
    }
}

pub fn save<'a>(session: &'a mut Session, transport: &mut FakeTransport) -> &'a mut Session {
    if session.output.is_none() {
        return session;
    }
    if !session.begin() {
        return session;
    }
    let folder = match &session.output {
        Some(output) => output.folder.clone(),
        None => return session,
    };
    if session.uncertain {
        let names = transport.list(&folder);
        let file_name = match &session.output {
            Some(output) => output.file_name.clone(),
            None => return session,
        };
        if !exists_in(&names, &file_name) {
            session.recovery = "absent".to_string();
        } else {
            let path = match &session.output {
                Some(output) => output.path.clone(),
                None => return session,
            };
            match transport.read(&path) {
                Ok(bytes) => {
                    let matches = match &session.output {
                        Some(output) => checksum(bytes.as_bytes()) == output.checksum,
                        None => false,
                    };
                    if matches {
                        session.adopt(&path);
                        return session;
                    }
                    let ext = match &session.output {
                        Some(output) => output.format.clone(),
                        None => "txt".to_string(),
                    };
                    let preferred = if session.review_file_name.is_empty() {
                        file_name.clone()
                    } else {
                        session.review_file_name.clone()
                    };
                    let renamed = unique_file_name(
                        &session.record,
                        &ext,
                        &names,
                        Some(&preferred),
                    );
                    session.rename(renamed);
                    session.recovery = "renamed".to_string();
                    session.stage = "write".to_string();
                }
                Err(error) => {
                    session.fail(error);
                    return session;
                }
            }
        }
    } else {
        let names = transport.list(&folder);
        let file_name = match &session.output {
            Some(output) => output.file_name.clone(),
            None => return session,
        };
        if exists_in(&names, &file_name) {
            let ext = match &session.output {
                Some(output) => output.format.clone(),
                None => "txt".to_string(),
            };
            let preferred = if session.review_file_name.is_empty() {
                file_name
            } else {
                session.review_file_name.clone()
            };
            let renamed = unique_file_name(&session.record, &ext, &names, Some(&preferred));
            session.rename(renamed);
            session.recovery = "renamed".to_string();
        }
    }
    let (path, content) = match &session.output {
        Some(output) => (output.path.clone(), output.text.clone()),
        None => return session,
    };
    match transport.write(&path, &content) {
        Ok(receipt) => {
            session.succeed(Some(receipt));
        }
        Err(error) => {
            session.fail(error);
        }
    }
    session
}

pub struct Opened {
    pub ok: bool,
    pub text: String,
    pub error: String,
    pub version: Option<String>,
    pub receipt: Receipt,
}

fn normalize_receipt(receipt: &Receipt) -> Receipt {
    let bucket = receipt.bucket.clone();
    let id = if receipt.id.is_empty() {
        if bucket.is_empty() {
            receipt.path.clone()
        } else {
            format!("{bucket}/{}", receipt.path)
        }
    } else {
        receipt.id.clone()
    };
    Receipt {
        id,
        bucket,
        path: receipt.path.clone(),
        folder: folder_of(&receipt.path),
        file_name: file_name_of(&receipt.path),
        version: receipt.version.clone(),
        checksum: receipt.checksum.clone(),
        recovered: receipt.recovered,
    }
}

pub fn open_saved(receipt: &Receipt, transport: &FakeTransport) -> Opened {
    let value = normalize_receipt(receipt);
    let mut result = Opened {
        ok: false,
        text: String::new(),
        error: String::new(),
        version: None,
        receipt: value.clone(),
    };
    let bytes = match transport.read(&value.path) {
        Ok(bytes) => bytes,
        Err(_) => {
            result.error = "unreadable".to_string();
            return result;
        }
    };
    result.text = bytes.clone();
    let actual = checksum(bytes.as_bytes());
    if !value.checksum.is_empty() && actual != value.checksum {
        result.error = "changed".to_string();
        return result;
    }
    if let Some((stamp, _)) = transport.versions().first() {
        result.version = Some(stamp.clone());
    }
    result.ok = true;
    result
}
