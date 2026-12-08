#![allow(dead_code, clippy::missing_transmute_annotations)]
//! Just enough SQLite to read a tool's database: the copy Windows ships (winsqlite3.dll),
//! loaded when needed, so the app carries no SQLite of its own.

use std::ffi::{CStr, CString, c_char, c_int, c_void};

use windows::{
    Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW},
    core::{PCSTR, s, w},
};

type Open = unsafe extern "C" fn(*const c_char, *mut *mut c_void, c_int, *const c_char) -> c_int;
type Prepare = unsafe extern "C" fn(*mut c_void, *const c_char, c_int, *mut *mut c_void, *mut *const c_char) -> c_int;
type Bind = unsafe extern "C" fn(*mut c_void, c_int, i64) -> c_int;
type Step = unsafe extern "C" fn(*mut c_void) -> c_int;
type ColInt = unsafe extern "C" fn(*mut c_void, c_int) -> i64;
type ColDouble = unsafe extern "C" fn(*mut c_void, c_int) -> f64;
type Free = unsafe extern "C" fn(*mut c_void) -> c_int;
type Exec = unsafe extern "C" fn(*mut c_void, *const c_char, *const c_void, *mut c_void, *mut *mut c_char) -> c_int;
type ErrMsg = unsafe extern "C" fn(*mut c_void) -> *const c_char;

const OK: c_int = 0;
const ROW: c_int = 100;
const DONE: c_int = 101;
const READ_ONLY: c_int = 1;
const READ_WRITE_CREATE: c_int = 6;

struct Api {
    open: Open,
    prepare: Prepare,
    bind: Bind,
    step: Step,
    int: ColInt,
    double: ColDouble,
    finalize: Free,
    close: Free,
    exec: Exec,
    errmsg: ErrMsg,
}

fn api() -> Option<Api> {
    unsafe {
        let lib = LoadLibraryW(w!("winsqlite3.dll")).ok()?;
        let f = |name: PCSTR| GetProcAddress(lib, name);
        Some(Api {
            open: std::mem::transmute::<_, Open>(f(s!("sqlite3_open_v2"))?),
            prepare: std::mem::transmute::<_, Prepare>(f(s!("sqlite3_prepare_v2"))?),
            bind: std::mem::transmute::<_, Bind>(f(s!("sqlite3_bind_int64"))?),
            step: std::mem::transmute::<_, Step>(f(s!("sqlite3_step"))?),
            int: std::mem::transmute::<_, ColInt>(f(s!("sqlite3_column_int64"))?),
            double: std::mem::transmute::<_, ColDouble>(f(s!("sqlite3_column_double"))?),
            finalize: std::mem::transmute::<_, Free>(f(s!("sqlite3_finalize"))?),
            close: std::mem::transmute::<_, Free>(f(s!("sqlite3_close"))?),
            exec: std::mem::transmute::<_, Exec>(f(s!("sqlite3_exec"))?),
            errmsg: std::mem::transmute::<_, ErrMsg>(f(s!("sqlite3_errmsg"))?),
        })
    }
}

pub struct Db {
    api: Api,
    db: *mut c_void,
}

impl Drop for Db {
    fn drop(&mut self) {
        unsafe { (self.api.close)(self.db) };
    }
}

impl Db {
    fn open_with(path: &str, flags: c_int) -> Result<Db, String> {
        let api = api().ok_or("winsqlite3.dll is not available")?;
        let c = CString::new(path).map_err(|_| "bad path")?;
        let mut db = std::ptr::null_mut();
        let rc = unsafe { (api.open)(c.as_ptr(), &mut db, flags, std::ptr::null()) };
        let this = Db { api, db };
        if rc != OK || db.is_null() {
            return Err(format!("cannot open the database ({rc})"));
        }
        Ok(this)
    }

    /// Opens an existing database for reading only.
    pub fn open_read(path: &str) -> Result<Db, String> {
        Self::open_with(path, READ_ONLY)
    }

    #[cfg(test)]
    pub fn create(path: &str) -> Result<Db, String> {
        Self::open_with(path, READ_WRITE_CREATE)
    }

    fn error(&self) -> String {
        unsafe { CStr::from_ptr((self.api.errmsg)(self.db)).to_string_lossy().into_owned() }
    }

    #[cfg(test)]
    pub fn exec(&self, sql: &str) -> Result<(), String> {
        let c = CString::new(sql).map_err(|_| "bad sql")?;
        let rc = unsafe { (self.api.exec)(self.db, c.as_ptr(), std::ptr::null(), std::ptr::null_mut(), std::ptr::null_mut()) };
        if rc == OK { Ok(()) } else { Err(self.error()) }
    }

    /// Runs `sql` with one integer parameter and hands each row's first `ints` columns as
    /// integers, and the next `doubles` as numbers, to `row`.
    pub fn query(&self, sql: &str, param: i64, ints: usize, doubles: usize, mut row: impl FnMut(&[i64], &[f64])) -> Result<(), String> {
        let c = CString::new(sql).map_err(|_| "bad sql")?;
        let mut stmt = std::ptr::null_mut();
        let rc = unsafe { (self.api.prepare)(self.db, c.as_ptr(), -1, &mut stmt, std::ptr::null_mut()) };
        if rc != OK || stmt.is_null() {
            return Err(self.error());
        }
        unsafe { (self.api.bind)(stmt, 1, param) };
        let (mut i, mut d) = (vec![0i64; ints], vec![0f64; doubles]);
        let result = loop {
            match unsafe { (self.api.step)(stmt) } {
                ROW => {
                    for (k, v) in i.iter_mut().enumerate() {
                        *v = unsafe { (self.api.int)(stmt, k as c_int) };
                    }
                    for (k, v) in d.iter_mut().enumerate() {
                        *v = unsafe { (self.api.double)(stmt, (ints + k) as c_int) };
                    }
                    row(&i, &d);
                }
                DONE => break Ok(()),
                _ => break Err(self.error()),
            }
        };
        unsafe { (self.api.finalize)(stmt) };
        result
    }
}
