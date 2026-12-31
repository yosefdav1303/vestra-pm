//! #312: app-owned synthetic Windows fixture only. No general desktop target,
//! shell, external browser, credentials, or model action is installed here.
use crate::bots::control::{Action, Cancel, Execution, Origin, TargetKind};
use std::path::Path;

pub(crate) const LAB: &str = "Vestra synthetic lab";
pub(crate) const SAMPLE: &str = "QA synthetic text";
pub(crate) const WORKER_FLAG: &str = "--vestra-control-lab-worker";
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Proof {
    pub kind: TargetKind,
    pub identity: String,
    pub display: String,
    pub geometry: Option<[i32; 4]>,
}
#[cfg(all(windows, not(feature = "store")))]
#[path = "control/fixture_window.rs"]
mod platform;
#[cfg(all(windows, not(feature = "store")))]
pub(crate) use platform::{
    attest, execute, has_worker, is_owner, request_stop, run_worker, safe_standard, standard_handle,
};

#[cfg(not(all(windows, not(feature = "store"))))]
pub(crate) fn attest(_: &Path, _: &Origin, _: &Action) -> Option<Proof> {
    None
}
#[cfg(not(all(windows, not(feature = "store"))))]
pub(crate) fn execute(
    _: &Path,
    _: &Origin,
    _: &Action,
    _: &Proof,
    _: &str,
    _: &Cancel,
    _: &dyn Fn() -> bool,
) -> Execution {
    Execution::Failed
}
#[cfg(not(all(windows, not(feature = "store"))))]
pub(crate) fn has_worker(_: &Path) -> bool {
    false
}
#[cfg(not(all(windows, not(feature = "store"))))]
pub(crate) fn is_owner(_: i64) -> bool {
    false
}
#[cfg(not(all(windows, not(feature = "store"))))]
pub(crate) fn request_stop() {}
#[cfg(not(all(windows, not(feature = "store"))))]
pub(crate) fn run_worker(_: &str) {}

#[cfg(not(all(windows, not(feature = "store"))))]
pub(crate) fn safe_standard() -> bool {
    false
}

#[cfg(not(all(windows, not(feature = "store"))))]
pub(crate) fn standard_handle(_: usize) -> bool {
    false
}
