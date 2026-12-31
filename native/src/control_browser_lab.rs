//! #313 dedicated browser fixture only. No generic URL/JS/model surface.
use crate::bots::control::{BrowserOp, Cancel, Execution, Origin};
use crate::control_fixture::Proof;
use std::path::Path;
#[cfg(any(windows, test))]
#[path = "control/browser_lab_proxy.rs"]
mod browser_lab_proxy;
#[cfg(all(windows, not(feature = "store")))]
#[path = "control/browser_lab.rs"]
mod platform;
#[cfg(all(windows, not(feature = "store")))]
pub(crate) use platform::{attest, execute, has_worker, is_owner, recover_orphans, request_stop};
#[cfg(not(all(windows, not(feature = "store"))))]
pub(crate) fn attest(_: &Path, _: &Origin, _: BrowserOp) -> Option<Proof> {
    None
}
#[cfg(not(all(windows, not(feature = "store"))))]
pub(crate) fn execute(
    _: &Path,
    _: &Origin,
    _: BrowserOp,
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
pub(crate) fn recover_orphans() {}
