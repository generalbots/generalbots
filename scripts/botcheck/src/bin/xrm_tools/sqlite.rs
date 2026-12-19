//! Minimal SQLite binding over the system libsqlite3 shared library.
//!
//! The botcheck crate intentionally has no sqlite dependency, so the FFI
//! surface is loaded dynamically through libc dlopen/dlsym and only the
//! functions used by the XRM tools are bound.

use crate::xrm_tools::value::{Row, Value};
use serde_json::Number;
use std::collections::BTreeMap;
use std::ffi::{c_char, c_int, c_uchar, c_void, CStr, CString};
use std::sync::OnceLock;

const SQLITE_OK: c_int = 0;
const SQLITE_ROW: c_int = 100;
const SQLITE_DONE: c_int = 101;
const SQLITE_INTEGER: c_int = 1;
const SQLITE_FLOAT: c_int = 2;
const SQLITE_TEXT: c_int = 3;
const SQLITE_NULL: c_int = 5;
const SQLITE_OPEN_READONLY: c_int = 1;
const SQLITE_OPEN_READWRITE: c_int = 2;
const SQLITE_OPEN_CREATE: c_int = 4;
const RTLD_NOW: c_int = 2;

extern "C" {
    fn dlopen(filename: *const c_char, flags: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
}

type Destructor = Option<unsafe extern "C" fn(*mut c_void)>;

struct Api {
    open_v2: unsafe extern "C" fn(*const c_char, *mut *mut c_void, c_int, *const c_char) -> c_int,
    close: unsafe extern "C" fn(*mut c_void) -> c_int,
    errmsg: unsafe extern "C" fn(*mut c_void) -> *const c_char,
    exec: unsafe extern "C" fn(
        *mut c_void,
        *const c_char,
        Option<unsafe extern "C" fn(*mut c_void, c_int, *mut *mut c_char, *mut *mut c_char) -> c_int>,
        *mut c_void,
        *mut *mut c_char,
    ) -> c_int,
    prepare_v2: unsafe extern "C" fn(
        *mut c_void,
        *const c_char,
        c_int,
        *mut *mut c_void,
        *mut *const c_char,
    ) -> c_int,
    finalize: unsafe extern "C" fn(*mut c_void) -> c_int,
    step: unsafe extern "C" fn(*mut c_void) -> c_int,
    column_count: unsafe extern "C" fn(*mut c_void) -> c_int,
    column_name: unsafe extern "C" fn(*mut c_void, c_int) -> *const c_char,
    column_type: unsafe extern "C" fn(*mut c_void, c_int) -> c_int,
    column_text: unsafe extern "C" fn(*mut c_void, c_int) -> *const c_uchar,
    column_bytes: unsafe extern "C" fn(*mut c_void, c_int) -> c_int,
    column_int64: unsafe extern "C" fn(*mut c_void, c_int) -> i64,
    column_double: unsafe extern "C" fn(*mut c_void, c_int) -> f64,
    bind_null: unsafe extern "C" fn(*mut c_void, c_int) -> c_int,
    bind_int64: unsafe extern "C" fn(*mut c_void, c_int, i64) -> c_int,
    bind_double: unsafe extern "C" fn(*mut c_void, c_int, f64) -> c_int,
    bind_text: unsafe extern "C" fn(*mut c_void, c_int, *const c_char, c_int, Destructor) -> c_int,
}

static API: OnceLock<Result<Api, String>> = OnceLock::new();

fn api() -> Result<&'static Api, String> {
    API.get_or_init(load_api).as_ref().map_err(|e| e.clone())
}

fn load_api() -> Result<Api, String> {
    let mut handle: *mut c_void = std::ptr::null_mut();
    for name in ["libsqlite3.so.0", "libsqlite3.so", "libsqlite3.dylib"] {
        if let Ok(c_name) = CString::new(name) {
            let candidate = unsafe { dlopen(c_name.as_ptr(), RTLD_NOW) };
            if !candidate.is_null() {
                handle = candidate;
                break;
            }
        }
    }
    if handle.is_null() {
        return Err("libsqlite3 shared library not found".to_string());
    }
    unsafe {
        Ok(Api {
            open_v2: load_sym(handle, "sqlite3_open_v2")?,
            close: load_sym(handle, "sqlite3_close")?,
            errmsg: load_sym(handle, "sqlite3_errmsg")?,
            exec: load_sym(handle, "sqlite3_exec")?,
            prepare_v2: load_sym(handle, "sqlite3_prepare_v2")?,
            finalize: load_sym(handle, "sqlite3_finalize")?,
            step: load_sym(handle, "sqlite3_step")?,
            column_count: load_sym(handle, "sqlite3_column_count")?,
            column_name: load_sym(handle, "sqlite3_column_name")?,
            column_type: load_sym(handle, "sqlite3_column_type")?,
            column_text: load_sym(handle, "sqlite3_column_text")?,
            column_bytes: load_sym(handle, "sqlite3_column_bytes")?,
            column_int64: load_sym(handle, "sqlite3_column_int64")?,
            column_double: load_sym(handle, "sqlite3_column_double")?,
            bind_null: load_sym(handle, "sqlite3_bind_null")?,
            bind_int64: load_sym(handle, "sqlite3_bind_int64")?,
            bind_double: load_sym(handle, "sqlite3_bind_double")?,
            bind_text: load_sym(handle, "sqlite3_bind_text")?,
        })
    }
}

unsafe fn load_sym<T: Copy>(handle: *mut c_void, name: &str) -> Result<T, String> {
    let c_name = CString::new(name).map_err(|e| format!("bad symbol name: {e}"))?;
    let ptr = dlsym(handle, c_name.as_ptr());
    if ptr.is_null() {
        return Err(format!("sqlite3 symbol not found: {name}"));
    }
    Ok(std::mem::transmute_copy::<*mut c_void, T>(&ptr))
}

fn error_message(db: *mut c_void) -> String {
    match api() {
        Ok(api) => unsafe {
            let ptr = (api.errmsg)(db);
            if ptr.is_null() {
                "sqlite error".to_string()
            } else {
                CStr::from_ptr(ptr).to_string_lossy().into_owned()
            }
        },
        Err(err) => err,
    }
}

pub struct Connection {
    db: *mut c_void,
}

impl Connection {
    pub fn open(path: &str, read_only: bool) -> Result<Self, String> {
        let api = api()?;
        let c_path = CString::new(path).map_err(|e| format!("invalid path: {e}"))?;
        let flags = if read_only {
            SQLITE_OPEN_READONLY
        } else {
            SQLITE_OPEN_READWRITE | SQLITE_OPEN_CREATE
        };
        let mut db: *mut c_void = std::ptr::null_mut();
        let code = unsafe { (api.open_v2)(c_path.as_ptr(), &mut db, flags, std::ptr::null()) };
        if code != SQLITE_OK {
            let message = if db.is_null() {
                format!("sqlite open failed ({code})")
            } else {
                error_message(db)
            };
            if !db.is_null() {
                unsafe {
                    (api.close)(db);
                }
            }
            return Err(message);
        }
        Ok(Self { db })
    }

    pub fn exec(&self, sql: &str) -> Result<(), String> {
        let api = api()?;
        let c_sql = CString::new(sql).map_err(|e| format!("invalid SQL: {e}"))?;
        let code = unsafe {
            (api.exec)(
                self.db,
                c_sql.as_ptr(),
                None,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        if code != SQLITE_OK {
            return Err(error_message(self.db));
        }
        Ok(())
    }

    pub fn query(&self, sql: &str, params: &[Value]) -> Result<Vec<Row>, String> {
        let api = api()?;
        let c_sql = CString::new(sql).map_err(|e| format!("invalid SQL: {e}"))?;
        let mut stmt: *mut c_void = std::ptr::null_mut();
        let prep = unsafe {
            (api.prepare_v2)(
                self.db,
                c_sql.as_ptr(),
                -1,
                &mut stmt,
                std::ptr::null_mut(),
            )
        };
        if prep != SQLITE_OK {
            let message = error_message(self.db);
            if !stmt.is_null() {
                unsafe {
                    (api.finalize)(stmt);
                }
            }
            return Err(message);
        }
        let mut result = Vec::new();
        let outcome = self.bind_all(api, stmt, params).and_then(|()| self.collect_rows(api, stmt, &mut result));
        unsafe {
            (api.finalize)(stmt);
        }
        outcome.map(|()| result)
    }

    pub fn execute(&self, sql: &str, params: &[Value]) -> Result<(), String> {
        let api = api()?;
        let c_sql = CString::new(sql).map_err(|e| format!("invalid SQL: {e}"))?;
        let mut stmt: *mut c_void = std::ptr::null_mut();
        let prep = unsafe {
            (api.prepare_v2)(
                self.db,
                c_sql.as_ptr(),
                -1,
                &mut stmt,
                std::ptr::null_mut(),
            )
        };
        if prep != SQLITE_OK {
            let message = error_message(self.db);
            if !stmt.is_null() {
                unsafe {
                    (api.finalize)(stmt);
                }
            }
            return Err(message);
        }
        let outcome = self.bind_all(api, stmt, params).and_then(|()| {
            let code = unsafe { (api.step)(stmt) };
            if code == SQLITE_DONE || code == SQLITE_ROW {
                Ok(())
            } else {
                Err(error_message(self.db))
            }
        });
        unsafe {
            (api.finalize)(stmt);
        }
        outcome
    }

    fn bind_all(&self, api: &Api, stmt: *mut c_void, params: &[Value]) -> Result<(), String> {
        let transient: Destructor = unsafe { std::mem::transmute::<isize, Destructor>(-1) };
        for (index, value) in params.iter().enumerate() {
            let position = match i32::try_from(index + 1) {
                Ok(value) => value,
                Err(_) => return Err("too many SQL parameters".to_string()),
            };
            let code = unsafe {
                match value {
                    Value::Null => (api.bind_null)(stmt, position),
                    Value::Bool(flag) => (api.bind_int64)(stmt, position, if *flag { 1 } else { 0 }),
                    Value::Number(number) => {
                        if let Some(int_value) = number.as_i64() {
                            (api.bind_int64)(stmt, position, int_value)
                        } else if let Some(uint_value) = number.as_u64() {
                            (api.bind_int64)(stmt, position, uint_value as i64)
                        } else if let Some(float_value) = number.as_f64() {
                            (api.bind_double)(stmt, position, float_value)
                        } else {
                            (api.bind_null)(stmt, position)
                        }
                    }
                    Value::String(text) => (api.bind_text)(
                        stmt,
                        position,
                        text.as_ptr() as *const c_char,
                        text.len() as c_int,
                        transient,
                    ),
                    Value::Array(_) | Value::Object(_) => {
                        return Err("unsupported SQL parameter type".to_string());
                    }
                }
            };
            if code != SQLITE_OK {
                return Err(error_message(self.db));
            }
        }
        Ok(())
    }

    fn collect_rows(&self, api: &Api, stmt: *mut c_void, target: &mut Vec<Row>) -> Result<(), String> {
        loop {
            let code = unsafe { (api.step)(stmt) };
            if code == SQLITE_DONE {
                return Ok(());
            }
            if code != SQLITE_ROW {
                return Err(error_message(self.db));
            }
            let count = unsafe { (api.column_count)(stmt) };
            let mut row = Row::new();
            for index in 0..count {
                let name_ptr = unsafe { (api.column_name)(stmt, index) };
                let name = if name_ptr.is_null() {
                    format!("column_{index}")
                } else {
                    unsafe { CStr::from_ptr(name_ptr).to_string_lossy().into_owned() }
                };
                let kind = unsafe { (api.column_type)(stmt, index) };
                let value = match kind {
                    SQLITE_INTEGER => Value::Number(Number::from(unsafe {
                        (api.column_int64)(stmt, index)
                    })),
                    SQLITE_FLOAT => {
                        let number = unsafe { (api.column_double)(stmt, index) };
                        match Number::from_f64(number) {
                            Some(value) => Value::Number(value),
                            None => Value::Null,
                        }
                    }
                    SQLITE_TEXT => {
                        let ptr = unsafe { (api.column_text)(stmt, index) };
                        let len = unsafe { (api.column_bytes)(stmt, index) };
                        if ptr.is_null() || len <= 0 {
                            Value::String(String::new())
                        } else {
                            let bytes = unsafe { std::slice::from_raw_parts(ptr, len as usize) };
                            Value::String(String::from_utf8_lossy(bytes).into_owned())
                        }
                    }
                    SQLITE_NULL => Value::Null,
                    _ => {
                        let ptr = unsafe { (api.column_text)(stmt, index) };
                        let len = unsafe { (api.column_bytes)(stmt, index) };
                        if ptr.is_null() || len <= 0 {
                            Value::String(String::new())
                        } else {
                            let bytes = unsafe { std::slice::from_raw_parts(ptr, len as usize) };
                            Value::String(String::from_utf8_lossy(bytes).into_owned())
                        }
                    }
                };
                row.insert(name, value);
            }
            target.push(row);
        }
    }

    pub fn close(mut self) {
        if !self.db.is_null() {
            if let Ok(api) = api() {
                unsafe {
                    (api.close)(self.db);
                }
            }
            self.db = std::ptr::null_mut();
        }
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        if !self.db.is_null() {
            if let Ok(api) = api() {
                unsafe {
                    (api.close)(self.db);
                }
            }
            self.db = std::ptr::null_mut();
        }
    }
}

pub fn connect_read_only(path: &str) -> Result<Connection, String> {
    Connection::open(path, true)
}

pub fn connect_apply(path: &str) -> Result<Connection, String> {
    Connection::open(path, false)
}

pub fn table_exists(conn: &Connection, table: &str) -> bool {
    let sql = "SELECT name FROM sqlite_master WHERE type='table' AND name = ?";
    match conn.query(sql, &[Value::String(table.to_string())]) {
        Ok(rows) => !rows.is_empty(),
        Err(_) => false,
    }
}

pub fn quote_identifier(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

pub fn map_rows_to_objects(rows: Vec<Row>) -> Vec<Value> {
    rows.into_iter().map(|row| crate::xrm_tools::value::row_to_value(&row)).collect()
}

pub fn object_list_to_rows(values: &[Value]) -> Vec<BTreeMap<String, Value>> {
    values.iter().map(crate::xrm_tools::value::value_to_row).collect()
}
