//! Windows-only broker for a child of the current executable. Every operation
//! is fixed to its own synthetic controls. Never SendInput, desktop capture,
//! arbitrary HWND, process discovery, model text, credential or network access.
#![allow(non_snake_case)]
use super::{LAB, Proof, SAMPLE, WORKER_FLAG};
use crate::bots::control::{Action, Cancel, Execution, Origin, TargetKind};
use sha2::{Digest, Sha256};
use std::{
    ffi::c_void,
    io::Read,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicI64, AtomicU32, AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};
type Handle = *mut c_void;
type Hwnd = Handle;
type WndProc = unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize;
const NULL: Handle = std::ptr::null_mut();
const CLASS: &str = "VestraSyntheticControlLab-v1";
const CAPTION: &str = "Synthetic lab screenshot (local only)";
const BUTTON: i32 = 101;
const EDIT: i32 = 102;
const BANNER: i32 = 103;
const COUNT: i32 = 104;
const WM_CREATE: u32 = 1;
const WM_DESTROY: u32 = 2;
const WM_CLOSE: u32 = 0x10;
const WM_SETTEXT: u32 = 0x0c;
const WM_COMMAND: u32 = 0x111;
const WM_TIMER: u32 = 0x113;
const WM_APP: u32 = 0x8000;
const CMD: u32 = WM_APP + 0x145;
const STATUS: u32 = WM_APP + 0x146;
const CANCEL: u32 = WM_APP + 0x147;
const BM_CLICK: u32 = 0xf5;
const STM_SETIMAGE: u32 = 0x172;
const WS_CHILD: u32 = 0x40000000;
const WS_VISIBLE: u32 = 0x10000000;
const WS_OVERLAPPEDWINDOW: u32 = 0x00cf0000;
const WS_BORDER: u32 = 0x00800000;
const WS_TABSTOP: u32 = 0x00010000;
const ES_PASSWORD: u32 = 0x20;
const SS_BITMAP: u32 = 0x0e;
const GWL_STYLE: i32 = -16;
const GWLP_WNDPROC: i32 = -4;
const SMTO_BLOCK: u32 = 1;
const SMTO_ABORTIFHUNG: u32 = 2;
const SMTO_ERRORONEXIT: u32 = 0x20;
const TIMER_ID: usize = 1;
const READY: usize = 10;
const ACTIVE: usize = 11;
const DONE: usize = 12;
const TAKEN: usize = 13;
const FAILED: usize = 14;
const CANCELED_BEFORE_ACTION: usize = 15;
const DONE_TAKEN: usize = 16;
const OUTCOME_UNCERTAIN: usize = 17;
const DELAY_MS: u32 = 1500;
const OP_LIMIT: Duration = Duration::from_secs(3);
const POLL: Duration = Duration::from_millis(20);
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Point {
    x: i32,
    y: i32,
}
#[repr(C)]
struct Msg {
    hwnd: Hwnd,
    message: u32,
    wparam: usize,
    lparam: isize,
    time: u32,
    pt: Point,
    private_: u32,
}
#[repr(C)]
struct Class {
    style: u32,
    proc: Option<WndProc>,
    cls_extra: i32,
    wnd_extra: i32,
    instance: Handle,
    icon: Handle,
    cursor: Handle,
    background: Handle,
    menu: *const u16,
    name: *const u16,
}
#[repr(C)]
#[derive(Default)]
struct Filetime {
    low: u32,
    high: u32,
}
#[link(name = "user32")]
unsafe extern "system" {
    fn RegisterClassW(class: *const Class) -> u16;
    fn CreateWindowExW(
        ex: u32,
        class: *const u16,
        title: *const u16,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: Hwnd,
        menu: Handle,
        instance: Handle,
        param: Handle,
    ) -> Hwnd;
    fn DefWindowProcW(hwnd: Hwnd, msg: u32, w: usize, l: isize) -> isize;
    fn CallWindowProcW(prev: Option<WndProc>, hwnd: Hwnd, msg: u32, w: usize, l: isize) -> isize;
    fn SetWindowLongPtrW(hwnd: Hwnd, index: i32, value: isize) -> isize;
    fn GetWindowLongW(hwnd: Hwnd, index: i32) -> i32;
    fn GetWindowThreadProcessId(hwnd: Hwnd, pid: *mut u32) -> u32;
    fn GetClassNameW(hwnd: Hwnd, buf: *mut u16, max: i32) -> i32;
    fn GetWindowTextW(hwnd: Hwnd, buf: *mut u16, max: i32) -> i32;
    fn IsWindow(hwnd: Hwnd) -> i32;
    fn IsWindowVisible(hwnd: Hwnd) -> i32;
    fn GetParent(hwnd: Hwnd) -> Hwnd;
    fn GetDlgItem(hwnd: Hwnd, id: i32) -> Hwnd;
    fn GetWindowRect(hwnd: Hwnd, rect: *mut Rect) -> i32;
    fn GetClientRect(hwnd: Hwnd, rect: *mut Rect) -> i32;
    fn ClientToScreen(hwnd: Hwnd, pt: *mut Point) -> i32;
    fn GetDlgCtrlID(hwnd: Hwnd) -> i32;
    fn FindWindowW(class: *const u16, title: *const u16) -> Hwnd;
    fn SetWindowTextW(hwnd: Hwnd, text: *const u16) -> i32;
    fn GetMessageW(msg: *mut Msg, hwnd: Hwnd, min: u32, max: u32) -> i32;
    fn TranslateMessage(msg: *const Msg) -> i32;
    fn DispatchMessageW(msg: *const Msg) -> isize;
    fn PostQuitMessage(code: i32);
    fn ShowWindow(hwnd: Hwnd, cmd: i32) -> i32;
    fn UpdateWindow(hwnd: Hwnd) -> i32;
    fn DestroyWindow(hwnd: Hwnd) -> i32;
    fn SetTimer(hwnd: Hwnd, id: usize, elapse: u32, callback: Handle) -> usize;
    fn KillTimer(hwnd: Hwnd, id: usize) -> i32;
    fn SendMessageTimeoutW(
        hwnd: Hwnd,
        msg: u32,
        w: usize,
        l: isize,
        flags: u32,
        timeout: u32,
        result: *mut usize,
    ) -> isize;
    fn GetDC(hwnd: Hwnd) -> Handle;
    fn ReleaseDC(hwnd: Hwnd, dc: Handle) -> i32;
    fn PrintWindow(hwnd: Hwnd, dc: Handle, flags: u32) -> i32;
    fn LoadCursorW(instance: Handle, name: *const u16) -> Handle;
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(module: *const u16) -> Handle;
    fn GetCurrentProcessId() -> u32;
    fn GetCurrentProcess() -> Handle;
    fn CloseHandle(handle: Handle) -> i32;
    fn QueryFullProcessImageNameW(
        process: Handle,
        flags: u32,
        buf: *mut u16,
        size: *mut u32,
    ) -> i32;
    fn GetProcessTimes(
        process: Handle,
        creation: *mut Filetime,
        exit: *mut Filetime,
        kernel: *mut Filetime,
        user: *mut Filetime,
    ) -> i32;
}
#[link(name = "advapi32")]
unsafe extern "system" {
    fn OpenProcessToken(process: Handle, access: u32, token: *mut Handle) -> i32;
    fn GetTokenInformation(
        token: Handle,
        kind: i32,
        buffer: Handle,
        len: u32,
        needed: *mut u32,
    ) -> i32;
    fn GetSidSubAuthorityCount(sid: Handle) -> *mut u8;
    fn GetSidSubAuthority(sid: Handle, index: u32) -> *mut u32;
}
#[repr(C)]
struct MandatoryLabel {
    sid: Handle,
    attributes: u32,
}
fn standard_process(process: Handle) -> bool {
    let mut token = NULL;
    if unsafe { OpenProcessToken(process, 8, &mut token) } == 0 {
        return false;
    }
    let mut elevation = 1u32;
    let mut needed = 0u32;
    let level = unsafe {
        GetTokenInformation(
            token,
            20,
            (&mut elevation as *mut u32).cast(),
            4,
            &mut needed,
        )
    } != 0
        && elevation == 0;
    // Aligned buffer for TOKEN_MANDATORY_LABEL and the embedded SID.
    let mut aligned = [0usize; 64];
    let mut size = 0;
    let integrity = if unsafe {
        GetTokenInformation(
            token,
            25,
            aligned.as_mut_ptr().cast(),
            std::mem::size_of_val(&aligned) as u32,
            &mut size,
        )
    } != 0
    {
        let label = unsafe { &*aligned.as_ptr().cast::<MandatoryLabel>() };
        let sid = label.sid;
        if sid.is_null() {
            false
        } else {
            let count = unsafe { GetSidSubAuthorityCount(sid) };
            if count.is_null() || unsafe { *count } == 0 {
                false
            } else {
                let rid = unsafe { GetSidSubAuthority(sid, u32::from(*count) - 1) };
                !rid.is_null() && (0x1000..=0x2000).contains(&unsafe { *rid })
            }
        }
    } else {
        false
    };
    unsafe {
        CloseHandle(token);
    }
    level && integrity
}
pub(crate) fn standard_handle(handle: usize) -> bool {
    standard_process(handle as Handle)
}
pub(crate) fn safe_standard() -> bool {
    standard_process(unsafe { GetCurrentProcess() })
}
#[repr(C)]
struct BitmapHeader {
    size: u32,
    width: i32,
    height: i32,
    planes: u16,
    bits: u16,
    compression: u32,
    image_size: u32,
    x: i32,
    y: i32,
    used: u32,
    important: u32,
}
#[repr(C)]
struct BitmapInfo {
    header: BitmapHeader,
    color: u32,
}
#[link(name = "gdi32")]
unsafe extern "system" {
    fn CreateCompatibleDC(dc: Handle) -> Handle;
    fn CreateCompatibleBitmap(dc: Handle, w: i32, h: i32) -> Handle;
    fn SelectObject(dc: Handle, obj: Handle) -> Handle;
    fn DeleteDC(dc: Handle) -> i32;
    fn DeleteObject(obj: Handle) -> i32;
    fn GetDIBits(
        dc: Handle,
        bmp: Handle,
        start: u32,
        lines: u32,
        pixels: Handle,
        info: *mut BitmapInfo,
        usage: u32,
    ) -> i32;
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
fn hash(data: impl AsRef<[u8]>) -> String {
    format!("{:x}", Sha256::digest(data))
}
fn root_id(root: &Path) -> Option<String> {
    Some(hash(root.canonicalize().ok()?.to_str()?.as_bytes()))
}
fn text_of(hwnd: Hwnd, title: bool) -> Option<String> {
    let mut buf = [0u16; 256];
    let n = unsafe {
        if title {
            GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32)
        } else {
            GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32)
        }
    };
    if n <= 0 || n as usize >= buf.len() {
        return None;
    }
    String::from_utf16(&buf[..n as usize]).ok()
}
fn pid_of(hwnd: Hwnd) -> Option<u32> {
    let mut pid = 0;
    if hwnd.is_null()
        || unsafe { IsWindow(hwnd) } == 0
        || unsafe { GetWindowThreadProcessId(hwnd, &mut pid) } == 0
        || pid == 0
    {
        None
    } else {
        Some(pid)
    }
}
fn message(hwnd: Hwnd, msg: u32, w: usize, l: isize) -> Option<usize> {
    let mut result = 0;
    let sent = unsafe {
        SendMessageTimeoutW(
            hwnd,
            msg,
            w,
            l,
            SMTO_BLOCK | SMTO_ABORTIFHUNG | SMTO_ERRORONEXIT,
            100,
            &mut result,
        )
    };
    (sent != 0).then_some(result)
}
fn rect_of(hwnd: Hwnd) -> Option<Rect> {
    let mut r = Rect::default();
    (unsafe { GetWindowRect(hwnd, &mut r) } != 0 && r.right > r.left && r.bottom > r.top)
        .then_some(r)
}
fn token(nonce: &str) -> Option<usize> {
    if nonce.len() != 64 || !nonce.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let n = u64::from_str_radix(&nonce[..16], 16).ok()? as usize;
    (n != 0).then_some(n)
}
fn title(nonce: &str) -> String {
    format!("{LAB} [{}]", &nonce[..12])
}
fn same_executable() -> Option<(PathBuf, String)> {
    if !safe_standard() {
        return None;
    }
    let path = std::env::current_exe().ok()?.canonicalize().ok()?;
    let mut file = std::fs::File::open(&path).ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() || meta.len() > 1024 * 1024 * 1024 {
        return None;
    }
    let mut digest = Sha256::new();
    let mut buf = [0u8; 65536];
    loop {
        let n = file.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        digest.update(&buf[..n]);
    }
    let identity = hash(format!(
        "fixture-launch-v1:{}:{}:{:x}",
        path.to_str()?,
        meta.len(),
        digest.finalize()
    ));
    Some((path, identity))
}
#[cfg(windows)]
fn child_handle(child: &Child) -> Handle {
    use std::os::windows::io::AsRawHandle;
    child.as_raw_handle().cast()
}
#[cfg(not(windows))]
fn child_handle(_: &Child) -> Handle {
    NULL
}
fn image_path(child: &Child) -> Option<PathBuf> {
    let mut buf = vec![0u16; 32768];
    let mut n = buf.len() as u32;
    if unsafe { QueryFullProcessImageNameW(child_handle(child), 0, buf.as_mut_ptr(), &mut n) } == 0
        || n == 0
        || n as usize >= buf.len()
    {
        return None;
    }
    PathBuf::from(String::from_utf16(&buf[..n as usize]).ok()?)
        .canonicalize()
        .ok()
}
fn creation(child: &Child) -> Option<u64> {
    let (mut c, mut e, mut k, mut u) = (
        Filetime::default(),
        Filetime::default(),
        Filetime::default(),
        Filetime::default(),
    );
    if unsafe { GetProcessTimes(child_handle(child), &mut c, &mut e, &mut k, &mut u) } == 0 {
        return None;
    }
    Some((u64::from(c.high) << 32) | u64::from(c.low))
}
/// Dedicated strict kill-on-close Job: no fallback to a detached worker.
struct Job(usize);
impl Job {
    #[cfg(windows)]
    fn attach(child: &Child) -> Option<Self> {
        use windows::Win32::Foundation::{CloseHandle, HANDLE};
        use windows::Win32::System::JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
            JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
            SetInformationJobObject,
        };
        unsafe {
            let h = CreateJobObjectW(None, None).ok()?;
            let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            if SetInformationJobObject(
                h,
                JobObjectExtendedLimitInformation,
                std::ptr::from_ref(&limits).cast(),
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            )
            .is_err()
                || AssignProcessToJobObject(h, HANDLE(child_handle(child))).is_err()
            {
                let _ = CloseHandle(h);
                return None;
            }
            Some(Self(h.0 as usize))
        }
    }
    #[cfg(not(windows))]
    fn attach(_: &Child) -> Option<Self> {
        None
    }
}
impl Drop for Job {
    fn drop(&mut self) {
        #[cfg(windows)]
        unsafe {
            let _ = windows::Win32::Foundation::CloseHandle(windows::Win32::Foundation::HANDLE(
                self.0 as Handle,
            ));
        }
    }
}
struct Worker {
    child: Child,
    _job: Job,
    nonce: String,
    created: u64,
    image: PathBuf,
    root: String,
    origin: Origin,
}
static WORKER: Mutex<Option<Worker>> = Mutex::new(None);
static OWNER: AtomicI64 = AtomicI64::new(-1);
fn kill(slot: &mut Option<Worker>) {
    if let Some(mut w) = slot.take() {
        let _ = w.child.kill(); // Job kills any remaining process, including crash/exit.
        let until = Instant::now() + Duration::from_millis(250);
        while w.child.try_wait().ok().flatten().is_none() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10))
        }
    }
    OWNER.store(-1, Ordering::SeqCst);
}
pub(crate) fn request_stop() {
    if let Ok(mut slot) = WORKER.try_lock() {
        kill(&mut slot)
    }
}
pub(crate) fn is_owner(bot: i64) -> bool {
    OWNER.load(Ordering::SeqCst) == bot
}
pub(crate) fn has_worker(root: &Path) -> bool {
    let Some(id) = root_id(root) else {
        return false;
    };
    WORKER
        .try_lock()
        .map(|mut w| clean(&mut w) && w.as_ref().is_some_and(|x| x.root == id))
        .unwrap_or(true)
}
fn clean(slot: &mut Option<Worker>) -> bool {
    if let Some(w) = slot.as_mut() {
        if w.child
            .try_wait()
            .ok()
            .is_some_and(|status| status.is_none())
        {
            return true;
        }
    }
    kill(slot);
    false
}
fn owner(w: &Worker, r: &str, o: &Origin) -> bool {
    w.root == r && w.origin == *o
}
fn window(w: &mut Worker) -> Option<Hwnd> {
    if w.child.try_wait().ok()?.is_some()
        || creation(&w.child)? != w.created
        || !standard_process(child_handle(&w.child))
        || image_path(&w.child).as_ref() != Some(&w.image)
    {
        return None;
    }
    let hwnd = unsafe { FindWindowW(wide(CLASS).as_ptr(), wide(&title(&w.nonce)).as_ptr()) };
    if pid_of(hwnd)? != w.child.id()
        || text_of(hwnd, false)?.as_str() != CLASS
        || text_of(hwnd, true)? != title(&w.nonce)
        || unsafe { IsWindowVisible(hwnd) } == 0
    {
        return None;
    }
    Some(hwnd)
}
fn child_control(w: &Worker, hwnd: Hwnd, id: i32, class: &str) -> Option<Hwnd> {
    let c = unsafe { GetDlgItem(hwnd, id) };
    if pid_of(c)? != w.child.id()
        || unsafe { GetParent(c) } != hwnd
        || unsafe { GetDlgCtrlID(c) } != id
        || !text_of(c, false)?.eq_ignore_ascii_case(class)
        || unsafe { IsWindowVisible(c) } == 0
    {
        return None;
    }
    if class == "Edit" && unsafe { GetWindowLongW(c, GWL_STYLE) } as u32 & ES_PASSWORD != 0 {
        return None;
    }
    Some(c)
}
fn pack_command(op: usize, geo: [i32; 4]) -> Option<isize> {
    if usize::BITS < 64 || !(1..=3).contains(&op) {
        return None;
    }
    let x = i16::try_from(geo[0]).ok()? as u16 as u64;
    let y = i16::try_from(geo[1]).ok()? as u16 as u64;
    let w = u64::try_from(geo[2].checked_sub(geo[0])?).ok()?;
    let h = u64::try_from(geo[3].checked_sub(geo[1])?).ok()?;
    if w == 0 || h == 0 || w > 4095 || h > 4095 {
        return None;
    }
    Some(((op as u64) | (x << 2) | (y << 18) | (w << 34) | (h << 46)) as isize)
}
fn unpack_command(packed: isize) -> Option<(usize, Rect)> {
    if usize::BITS < 64 || packed < 0 {
        return None;
    }
    let p = packed as u64;
    if p >> 58 != 0 {
        return None;
    }
    let op = (p & 3) as usize;
    let x = ((p >> 2) & 0xffff) as u16 as i16 as i32;
    let y = ((p >> 18) & 0xffff) as u16 as i16 as i32;
    let w = ((p >> 34) & 0xfff) as i32;
    let h = ((p >> 46) & 0xfff) as i32;
    if op == 0 || w == 0 || h == 0 {
        return None;
    }
    Some((
        op,
        Rect {
            left: x,
            top: y,
            right: x + w,
            bottom: y + h,
        },
    ))
}
fn status(w: &Worker, hwnd: Hwnd) -> Option<usize> {
    message(hwnd, STATUS, token(&w.nonce)?, 0)
}
fn proof(w: &mut Worker, action: &Action) -> Option<Proof> {
    let hwnd = window(w)?;
    if !matches!(status(w, hwnd)?, READY | DONE) {
        return None;
    }
    let (target, kind, display) = match action {
        Action::Click { i, j } if (*i, *j) == (120, 100) => (
            child_control(w, hwnd, BUTTON, "Button")?,
            TargetKind::Field,
            "Vestra synthetic lab: increment button",
        ),
        Action::Type(s) if s == SAMPLE => (
            child_control(w, hwnd, EDIT, "Edit")?,
            TargetKind::Field,
            "Vestra synthetic lab: ordinary fixture text field",
        ),
        Action::Screenshot => (
            hwnd,
            TargetKind::Window,
            "Vestra synthetic lab: local window snapshot",
        ),
        _ => return None,
    };
    // Relative fixed named field plus its real HWND, process creation time,
    // current rectangle, window identity and nonce. No arbitrary caller HWND.
    let bounds = rect_of(target)?;
    if let Action::Click { i, j } = action {
        let mut corner = Point::default();
        if unsafe { ClientToScreen(hwnd, &mut corner) } == 0
            || (bounds.left + (bounds.right - bounds.left) / 2 - corner.x - *i).abs() > 1
            || (bounds.top + (bounds.bottom - bounds.top) / 2 - corner.y - *j).abs() > 1
        {
            return None;
        }
    }

    let identity = hash(format!(
        "fixture-target-v1:{}:{}:{}:{}:{}:{:?}",
        w.child.id(),
        w.created,
        w.nonce,
        hwnd as usize,
        target as usize,
        bounds
    ));
    Some(Proof {
        kind,
        identity,
        display: display.into(),
        geometry: Some([bounds.left, bounds.top, bounds.right, bounds.bottom]),
    })
}
pub(crate) fn attest(root: &Path, origin: &Origin, action: &Action) -> Option<Proof> {
    if origin.route != hash("vestra-synthetic-control-host-v1") {
        return None;
    }
    let r = root_id(root)?;
    let mut slot = WORKER.try_lock().ok()?;
    clean(&mut slot);
    if matches!(action,Action::OpenApp(name) if name==LAB) {
        if slot.is_some() {
            return None;
        }
        return Some(Proof {
            kind: TargetKind::App,
            identity: same_executable()?.1,
            display: "Vestra synthetic lab (owned child only)".into(),
            geometry: None,
        });
    }
    let w = slot.as_mut()?;
    if !owner(w, &r, origin) {
        return None;
    }
    proof(w, action)
}
/// A lost acknowledgement or an already-completed action is never reported
/// as stopped-before-effect. Kill always fences future fixture work.
fn cancel_receipt(status: Option<usize>, expired: bool) -> Execution {
    match status {
        Some(CANCELED_BEFORE_ACTION | TAKEN) => {
            if expired {
                Execution::Expired
            } else {
                Execution::Stopped
            }
        }
        Some(DONE | DONE_TAKEN) => Execution::FixtureDoneAfterCancel,
        _ => Execution::Uncertain,
    }
}
fn cancel_dispatched(slot: &mut Option<Worker>, expired: bool) -> Execution {
    let receipt = slot.as_mut().and_then(|w| {
        let hwnd = window(w)?;
        message(hwnd, CANCEL, token(&w.nonce)?, 0)
    });
    kill(slot);
    cancel_receipt(receipt, expired)
}
pub(crate) fn execute(
    root: &Path,
    origin: &Origin,
    action: &Action,
    expected: &Proof,
    nonce: &str,
    cancel: &Cancel,
    valid: &dyn Fn() -> bool,
) -> Execution {
    if origin.route != hash("vestra-synthetic-control-host-v1") {
        return Execution::Failed;
    }
    let Some(r) = root_id(root) else {
        return Execution::Failed;
    };
    let Ok(mut slot) = WORKER.try_lock() else {
        return Execution::Failed;
    };
    clean(&mut slot);
    if cancel.cancelled() || !valid() {
        kill(&mut slot);
        return Execution::Stopped;
    }
    if matches!(action,Action::OpenApp(name) if name==LAB) {
        if slot.is_some() {
            return Execution::Failed;
        }
        let Some((path, id)) = same_executable() else {
            return Execution::Failed;
        };
        if expected.kind != TargetKind::App || expected.identity != id || token(nonce).is_none() {
            return Execution::Failed;
        }
        if cancel.cancelled() || !valid() {
            return Execution::Stopped;
        }
        let Ok(mut child) = Command::new(&path)
            .arg(WORKER_FLAG)
            .arg(nonce)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        else {
            return Execution::Failed;
        };
        if image_path(&child).as_ref() != Some(&path) || !standard_process(child_handle(&child)) {
            let _ = child.kill();
            return Execution::Failed;
        }
        let Some(job) = Job::attach(&child) else {
            let _ = child.kill();
            return Execution::Failed;
        };
        let Some(created) = creation(&child) else {
            let _ = child.kill();
            return Execution::Failed;
        };
        *slot = Some(Worker {
            child,
            _job: job,
            nonce: nonce.into(),
            created,
            image: path,
            root: r,
            origin: origin.clone(),
        });
        OWNER.store(origin.bot, Ordering::SeqCst);
        let begin = Instant::now();
        loop {
            if cancel.cancelled() || !valid() {
                kill(&mut slot);
                return Execution::Stopped;
            }
            if begin.elapsed() > OP_LIMIT {
                kill(&mut slot);
                return Execution::Expired;
            }
            if let Some(w) = slot.as_mut() {
                if let Some(hwnd) = window(w) {
                    if matches!(status(w, hwnd), Some(READY | TAKEN)) {
                        return Execution::Completed;
                    }
                }
            }
            std::thread::sleep(POLL);
        }
    }
    let Some(w) = slot.as_mut() else {
        return Execution::Failed;
    };
    if !owner(w, &r, origin) || proof(w, action).as_ref() != Some(expected) {
        return Execution::Failed;
    }
    let Some(hwnd) = window(w) else {
        return Execution::Failed;
    };
    let Some(tok) = token(&w.nonce) else {
        return Execution::Failed;
    };
    let op = match action {
        Action::Click { .. } => 1,
        Action::Type(_) => 2,
        Action::Screenshot => 3,
        _ => return Execution::Failed,
    };
    if cancel.cancelled() || !valid() {
        kill(&mut slot);
        return Execution::Stopped;
    }
    let Some(command) = expected
        .geometry
        .and_then(|geo| pack_command(op as usize, geo))
    else {
        return Execution::Failed;
    };
    match message(hwnd, CMD, tok, command) {
        Some(ACTIVE) => {}
        Some(FAILED) => {
            kill(&mut slot);
            return Execution::Failed;
        }
        _ => {
            kill(&mut slot);
            return Execution::Uncertain;
        }
    }
    let begin = Instant::now();
    loop {
        if cancel.cancelled() || !valid() {
            return cancel_dispatched(&mut slot, cancel.expired());
        }
        if begin.elapsed() > OP_LIMIT {
            return cancel_dispatched(&mut slot, true);
        }
        let Some(w) = slot.as_mut() else {
            return Execution::Failed;
        };
        let Some(hwnd) = window(w) else {
            kill(&mut slot);
            return Execution::Uncertain;
        };
        match status(w, hwnd) {
            Some(DONE | DONE_TAKEN) => return Execution::Completed,
            Some(TAKEN) => return Execution::Stopped,
            Some(ACTIVE) | None => {} // read-only status timeout; never repeat the command.
            Some(FAILED) => {
                kill(&mut slot);
                return Execution::Failed;
            }
            _ => {
                kill(&mut slot);
                return Execution::Uncertain;
            }
        }
        std::thread::sleep(POLL);
    }
}

// Worker process. No workspace, bot history, provider, external path or browser.
static TOKEN: AtomicUsize = AtomicUsize::new(0);
static STATE: AtomicUsize = AtomicUsize::new(READY);
static ACTIVE_OP: AtomicUsize = AtomicUsize::new(0);
#[derive(Clone, PartialEq, Eq)]
struct WorkerTarget {
    hwnd: usize,
    parent: usize,
    rect: Rect,
    style: i32,
}
static ACTIVE_TARGET: Mutex<Option<WorkerTarget>> = Mutex::new(None);

static MAIN: AtomicUsize = AtomicUsize::new(0);
static PREVIEW: AtomicUsize = AtomicUsize::new(0);
static BITMAP: AtomicUsize = AtomicUsize::new(0);
static BTN_PROC: AtomicUsize = AtomicUsize::new(0);
static EDIT_PROC: AtomicUsize = AtomicUsize::new(0);
static INTERNAL: AtomicBool = AtomicBool::new(false);
static CLICKS: AtomicU32 = AtomicU32::new(0);
fn banner(hwnd: Hwnd, s: &str) {
    let b = unsafe { GetDlgItem(hwnd, BANNER) };
    if !b.is_null() {
        unsafe {
            SetWindowTextW(b, wide(s).as_ptr());
            UpdateWindow(b);
            UpdateWindow(hwnd);
        }
    }
}
fn own_child(hwnd: Hwnd, id: i32, class: &str) -> Option<Hwnd> {
    let c = unsafe { GetDlgItem(hwnd, id) };
    if pid_of(c)? != unsafe { GetCurrentProcessId() }
        || unsafe { GetParent(c) } != hwnd
        || unsafe { GetDlgCtrlID(c) } != id
        || !text_of(c, false)?.eq_ignore_ascii_case(class)
    {
        return None;
    }
    if class == "Edit" && unsafe { GetWindowLongW(c, GWL_STYLE) } as u32 & ES_PASSWORD != 0 {
        return None;
    }
    Some(c)
}
fn worker_target(hwnd: Hwnd, op: usize) -> Option<WorkerTarget> {
    if MAIN.load(Ordering::SeqCst) != hwnd as usize
        || pid_of(hwnd) != Some(unsafe { GetCurrentProcessId() })
        || text_of(hwnd, false).as_deref() != Some(CLASS)
    {
        return None;
    }
    let target = match op {
        1 => own_child(hwnd, BUTTON, "Button")?,
        2 => own_child(hwnd, EDIT, "Edit")?,
        3 => hwnd,
        _ => return None,
    };
    let rect = rect_of(target)?;
    if op == 1 {
        let mut pt = Point::default();
        if unsafe { ClientToScreen(hwnd, &mut pt) } == 0
            || (rect.left + (rect.right - rect.left) / 2 - pt.x - 120).abs() > 1
            || (rect.top + (rect.bottom - rect.top) / 2 - pt.y - 100).abs() > 1
        {
            return None;
        }
    }
    Some(WorkerTarget {
        hwnd: target as usize,
        parent: hwnd as usize,
        rect,
        style: unsafe { GetWindowLongW(target, GWL_STYLE) },
    })
}
fn takeover_state(previous: usize) -> usize {
    match previous {
        DONE | DONE_TAKEN => DONE_TAKEN,
        OUTCOME_UNCERTAIN => OUTCOME_UNCERTAIN,
        CANCELED_BEFORE_ACTION => CANCELED_BEFORE_ACTION,
        _ => TAKEN,
    }
}
fn takeover(hwnd: Hwnd) {
    if INTERNAL.load(Ordering::SeqCst) {
        return;
    }
    STATE.store(
        takeover_state(STATE.load(Ordering::SeqCst)),
        Ordering::SeqCst,
    );
    ACTIVE_OP.store(0, Ordering::SeqCst);
    if let Ok(mut p) = ACTIVE_TARGET.lock() {
        p.take();
    }
    unsafe {
        KillTimer(hwnd, TIMER_ID);
    }
    banner(hwnd, "TAKEN OVER - automation stopped");
}
fn physical(msg: u32) -> bool {
    (matches!(msg, 0x200 | 0xa0) && STATE.load(Ordering::SeqCst) == ACTIVE)
        || matches!(
            msg,
            0x100 | 0x101 | 0x102 | 0x104 | 0x201 | 0x204 | 0x207 | 0x20a | 0xa1 | 0xa4
        )
}
unsafe extern "system" fn child_proc(hwnd: Hwnd, msg: u32, w: usize, l: isize) -> isize {
    if physical(msg) {
        takeover(MAIN.load(Ordering::SeqCst) as Hwnd)
    }
    let old = if unsafe { GetDlgCtrlID(hwnd) } == BUTTON {
        BTN_PROC.load(Ordering::SeqCst)
    } else {
        EDIT_PROC.load(Ordering::SeqCst)
    };
    if old == 0 {
        return unsafe { DefWindowProcW(hwnd, msg, w, l) };
    }
    let proc: WndProc = unsafe { std::mem::transmute(old) };
    unsafe { CallWindowProcW(Some(proc), hwnd, msg, w, l) }
}
fn create_child(
    parent: Hwnd,
    class: &str,
    text: &str,
    style: u32,
    id: i32,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
) -> Hwnd {
    unsafe {
        CreateWindowExW(
            0,
            wide(class).as_ptr(),
            wide(text).as_ptr(),
            WS_CHILD | WS_VISIBLE | style,
            x,
            y,
            w,
            h,
            parent,
            id as usize as Handle,
            GetModuleHandleW(std::ptr::null()),
            NULL,
        )
    }
}
fn clear_preview() {
    let p = PREVIEW.swap(0, Ordering::SeqCst) as Hwnd;
    if !p.is_null() && unsafe { IsWindow(p) } != 0 {
        unsafe {
            DestroyWindow(p);
        }
    }
    let b = BITMAP.swap(0, Ordering::SeqCst) as Handle;
    if !b.is_null() {
        unsafe {
            DeleteObject(b);
        }
    }
}
fn screenshot(hwnd: Hwnd) -> bool {
    if pid_of(hwnd) != Some(unsafe { GetCurrentProcessId() })
        || text_of(hwnd, false).as_deref() != Some(CLASS)
    {
        return false;
    }
    let mut r = Rect::default();
    if unsafe { GetClientRect(hwnd, &mut r) } == 0
        || r.right <= 0
        || r.bottom <= 0
        || r.right > 1000
        || r.bottom > 800
    {
        return false;
    }
    clear_preview();
    // Only the verified owned synthetic client is printed to an in-memory
    // bitmap. No desktop DC, screen copy, disk, model, clipboard or log output.
    let dc = unsafe { GetDC(hwnd) };
    if dc.is_null() {
        return false;
    }
    let mem = unsafe { CreateCompatibleDC(dc) };
    let bmp = unsafe { CreateCompatibleBitmap(dc, r.right, r.bottom) };
    unsafe {
        ReleaseDC(hwnd, dc);
    }
    if mem.is_null() || bmp.is_null() {
        if !mem.is_null() {
            unsafe {
                DeleteDC(mem);
            }
        }
        if !bmp.is_null() {
            unsafe {
                DeleteObject(bmp);
            }
        }
        return false;
    }
    let old = unsafe { SelectObject(mem, bmp) };
    let printed = unsafe { PrintWindow(hwnd, mem, 1) } != 0;
    unsafe {
        SelectObject(mem, old);
    }
    let mut pixels = vec![0u8; (r.right as usize) * (r.bottom as usize) * 4];
    let mut info = BitmapInfo {
        header: BitmapHeader {
            size: 40,
            width: r.right,
            height: -r.bottom,
            planes: 1,
            bits: 32,
            compression: 0,
            image_size: pixels.len() as u32,
            x: 0,
            y: 0,
            used: 0,
            important: 0,
        },
        color: 0,
    };
    let read = unsafe {
        GetDIBits(
            mem,
            bmp,
            0,
            r.bottom as u32,
            pixels.as_mut_ptr().cast(),
            &mut info,
            0,
        )
    };
    // Reject a blank bitmap even when PrintWindow reports success. All pixels
    // are synthetic fixture client pixels only, discarded locally immediately.
    let nonblank = pixels
        .chunks_exact(4)
        .filter(|p| p[..3] != pixels[..3])
        .take(100)
        .count()
        == 100;
    let ok = printed && read == r.bottom && nonblank;
    drop(pixels);
    unsafe {
        DeleteDC(mem);
    }
    if !ok {
        unsafe {
            DeleteObject(bmp);
        }
        return false;
    }
    let p = unsafe {
        CreateWindowExW(
            0,
            wide("STATIC").as_ptr(),
            wide(CAPTION).as_ptr(),
            WS_OVERLAPPEDWINDOW | SS_BITMAP,
            80,
            180,
            r.right + 30,
            r.bottom + 60,
            NULL,
            NULL,
            GetModuleHandleW(std::ptr::null()),
            NULL,
        )
    };
    if p.is_null() {
        unsafe {
            DeleteObject(bmp);
        }
        return false;
    }
    if message(p, STM_SETIMAGE, 0, bmp as isize).is_none() {
        unsafe {
            DestroyWindow(p);
            DeleteObject(bmp);
        }
        return false;
    }
    PREVIEW.store(p as usize, Ordering::SeqCst);
    BITMAP.store(bmp as usize, Ordering::SeqCst);
    unsafe {
        ShowWindow(p, 5);
        UpdateWindow(p);
    }
    true
}
unsafe extern "system" fn wndproc(hwnd: Hwnd, msg: u32, w: usize, l: isize) -> isize {
    if physical(msg) {
        takeover(hwnd)
    }
    match msg {
        WM_CREATE => {
            MAIN.store(hwnd as usize, Ordering::SeqCst);
            let b = create_child(
                hwnd,
                "STATIC",
                "Ready: synthetic lab only",
                0,
                BANNER,
                12,
                12,
                450,
                30,
            );
            let click = create_child(
                hwnd,
                "BUTTON",
                "Increment fixture counter",
                WS_TABSTOP,
                BUTTON,
                20,
                75,
                200,
                50,
            );
            let edit = create_child(
                hwnd,
                "EDIT",
                "",
                WS_BORDER | WS_TABSTOP,
                EDIT,
                20,
                135,
                410,
                32,
            );
            let count = create_child(
                hwnd,
                "STATIC",
                "Fixture count: 0",
                0,
                COUNT,
                20,
                185,
                410,
                26,
            );
            if [b, click, edit, count].iter().any(|x| x.is_null()) {
                return -1;
            }
            BTN_PROC.store(
                unsafe {
                    SetWindowLongPtrW(
                        click,
                        GWLP_WNDPROC,
                        child_proc as *const () as usize as isize,
                    )
                } as usize,
                Ordering::SeqCst,
            );
            EDIT_PROC.store(
                unsafe {
                    SetWindowLongPtrW(
                        edit,
                        GWLP_WNDPROC,
                        child_proc as *const () as usize as isize,
                    )
                } as usize,
                Ordering::SeqCst,
            );
            if BTN_PROC.load(Ordering::SeqCst) == 0 || EDIT_PROC.load(Ordering::SeqCst) == 0 {
                return -1;
            }
            0
        }
        STATUS if w == TOKEN.load(Ordering::SeqCst) => STATE.load(Ordering::SeqCst) as isize,
        CANCEL if w == TOKEN.load(Ordering::SeqCst) => {
            let prior = STATE.load(Ordering::SeqCst);
            if prior == ACTIVE {
                unsafe {
                    KillTimer(hwnd, TIMER_ID);
                }
                ACTIVE_OP.store(0, Ordering::SeqCst);
                if let Ok(mut p) = ACTIVE_TARGET.lock() {
                    p.take();
                }
                STATE.store(CANCELED_BEFORE_ACTION, Ordering::SeqCst);
                banner(hwnd, "Stopped before fixture action");
                CANCELED_BEFORE_ACTION as isize
            } else {
                prior as isize
            }
        }

        CMD if w == TOKEN.load(Ordering::SeqCst) => {
            let Some((op, reviewed_rect)) = unpack_command(l) else {
                return FAILED as isize;
            };
            if !matches!(STATE.load(Ordering::SeqCst), READY | DONE) {
                return FAILED as isize;
            }
            let Some(target) = worker_target(hwnd, op) else {
                return FAILED as isize;
            };
            if target.rect != reviewed_rect {
                return FAILED as isize;
            }
            if let Ok(mut p) = ACTIVE_TARGET.lock() {
                *p = Some(target)
            } else {
                return FAILED as isize;
            }
            ACTIVE_OP.store(op, Ordering::SeqCst);
            STATE.store(ACTIVE, Ordering::SeqCst);
            banner(
                hwnd,
                "CONTROL ACTIVE - synthetic lab. Click or type to take over.",
            );
            if unsafe { SetTimer(hwnd, TIMER_ID, DELAY_MS, NULL) } == 0 {
                STATE.store(FAILED, Ordering::SeqCst);
                return FAILED as isize;
            }
            ACTIVE as isize
        }
        WM_TIMER if w == TIMER_ID => {
            unsafe {
                KillTimer(hwnd, TIMER_ID);
            }
            if STATE.load(Ordering::SeqCst) != ACTIVE {
                return 0;
            }
            let op = ACTIVE_OP.swap(0, Ordering::SeqCst);
            let previous = ACTIVE_TARGET.lock().ok().and_then(|mut p| p.take());
            if previous.is_none() || previous != worker_target(hwnd, op) {
                STATE.store(FAILED, Ordering::SeqCst);
                banner(hwnd, "Stopped: fixture target changed");
                return 0;
            }

            INTERNAL.store(true, Ordering::SeqCst);
            let ok = match op {
                1 => own_child(hwnd, BUTTON, "Button").is_some_and(|c| {
                    let before = CLICKS.load(Ordering::SeqCst);
                    message(c, BM_CLICK, 0, 0).is_some()
                        && CLICKS.load(Ordering::SeqCst) == before.saturating_add(1)
                }),
                2 => own_child(hwnd, EDIT, "Edit").is_some_and(|c| {
                    message(c, WM_SETTEXT, 0, wide(SAMPLE).as_ptr() as isize) == Some(1)
                        && text_of(c, true).as_deref() == Some(SAMPLE)
                }),
                3 => screenshot(hwnd),
                _ => false,
            };
            INTERNAL.store(false, Ordering::SeqCst);
            STATE.store(if ok { DONE } else { OUTCOME_UNCERTAIN }, Ordering::SeqCst);
            banner(
                hwnd,
                if ok {
                    "Complete: synthetic lab only"
                } else {
                    "Stopped: synthetic fixture action failed"
                },
            );
            0
        }
        WM_COMMAND if (w & 0xffff) == BUTTON as usize => {
            let n = CLICKS.fetch_add(1, Ordering::SeqCst) + 1;
            let c = unsafe { GetDlgItem(hwnd, COUNT) };
            unsafe {
                SetWindowTextW(c, wide(&format!("Fixture count: {n}")).as_ptr());
            }
            0
        }
        WM_CLOSE => {
            unsafe {
                DestroyWindow(hwnd);
            }
            0
        }
        WM_DESTROY => {
            clear_preview();
            unsafe {
                PostQuitMessage(0);
            }
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, w, l) },
    }
}
pub(crate) fn run_worker(nonce: &str) {
    if !safe_standard() {
        return;
    }
    let Some(tok) = token(nonce) else { return };
    TOKEN.store(tok, Ordering::SeqCst);
    let name = wide(CLASS);
    let caption = wide(&title(nonce));
    let instance = unsafe { GetModuleHandleW(std::ptr::null()) };
    let class = Class {
        style: 0,
        proc: Some(wndproc),
        cls_extra: 0,
        wnd_extra: 0,
        instance,
        icon: NULL,
        cursor: unsafe { LoadCursorW(NULL, 32512usize as *const u16) },
        background: 6usize as Handle,
        menu: std::ptr::null(),
        name: name.as_ptr(),
    };
    if unsafe { RegisterClassW(&class) } == 0 {
        return;
    }
    let hwnd = unsafe {
        CreateWindowExW(
            0,
            name.as_ptr(),
            caption.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            140,
            140,
            500,
            300,
            NULL,
            NULL,
            instance,
            NULL,
        )
    };
    if hwnd.is_null() {
        return;
    }
    unsafe {
        ShowWindow(hwnd, 5);
        UpdateWindow(hwnd);
    }
    let mut msg: Msg = unsafe { std::mem::zeroed() };
    while unsafe { GetMessageW(&mut msg, NULL, 0, 0) } > 0 {
        unsafe {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cancellation_and_late_takeover_never_relabel_an_already_applied_action() {
        assert_eq!(takeover_state(ACTIVE), TAKEN);
        assert_eq!(takeover_state(DONE), DONE_TAKEN);
        assert_eq!(takeover_state(DONE_TAKEN), DONE_TAKEN);
        assert_eq!(takeover_state(OUTCOME_UNCERTAIN), OUTCOME_UNCERTAIN);
        assert_eq!(
            cancel_receipt(Some(CANCELED_BEFORE_ACTION), false),
            Execution::Stopped
        );
        assert_eq!(
            cancel_receipt(Some(CANCELED_BEFORE_ACTION), true),
            Execution::Expired
        );
        assert_eq!(cancel_receipt(Some(TAKEN), false), Execution::Stopped);
        for status in [Some(DONE), Some(DONE_TAKEN)] {
            assert_eq!(
                cancel_receipt(status, false),
                Execution::FixtureDoneAfterCancel
            );
            assert_eq!(
                cancel_receipt(status, true),
                Execution::FixtureDoneAfterCancel
            );
        }
        for status in [None, Some(ACTIVE), Some(OUTCOME_UNCERTAIN), Some(FAILED)] {
            assert_eq!(cancel_receipt(status, false), Execution::Uncertain);
            assert_eq!(cancel_receipt(status, true), Execution::Uncertain);
        }
    }
    #[test]
    fn command_geometry_roundtrip_is_exact_and_bounded() {
        for op in 1..=3 {
            let geo = [-120, 55, 80, 105];
            let packed = pack_command(op, geo).unwrap();
            let (decoded, rect) = unpack_command(packed).unwrap();
            assert_eq!(decoded, op);
            assert_eq!(
                rect,
                Rect {
                    left: -120,
                    top: 55,
                    right: 80,
                    bottom: 105
                }
            );
        }
        assert!(pack_command(4, [0, 0, 20, 20]).is_none());
        assert!(pack_command(1, [40000, 0, 40020, 20]).is_none());
        assert!(pack_command(1, [0, 0, 5000, 20]).is_none());
        assert!(pack_command(1, [10, 10, 10, 20]).is_none());
        assert!(unpack_command(-1).is_none());
        assert!(unpack_command(0).is_none());
    }
}
