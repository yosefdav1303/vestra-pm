//! Explicit experimental loopback capture. The sidecar-like socket owns no DB or model;
//! the native Notch presents an exact short manually entered draft, and the main window
//! alone commits one new local task/note plus receipt after live checks and physical Accept.
use super::{island, notch, phone_capture_wire as wire, settings};
use crate::{App, i18n::t};
use rune::{El, TextEdit, Tx, col, el, row, text};
use rune_kit::{Kit, TextInput};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use std::{
    path::PathBuf,
    sync::{
        Mutex,
        atomic::{AtomicI64, Ordering},
    },
    time::{Duration, Instant},
};
use wire::{Kind, Offer, Role, Service};

const SETTLE: Duration = Duration::from_millis(700);
static NEXT: AtomicI64 = AtomicI64::new(1);
static REVIEW: Mutex<Option<Review>> = Mutex::new(None);
#[derive(Clone, Debug, PartialEq, Eq)]
struct Scope {
    root: PathBuf,
    profile: String,
    generation: u64,
}
impl Scope {
    fn from(s: &App) -> Option<Self> {
        if s.store.reader().is_none() || s.store.location_changed() {
            return None;
        }
        let root = s.store.root.as_ref()?.canonicalize().ok()?;
        root.to_str()?;
        Some(Self {
            root,
            profile: s.store.setting("native.name").unwrap_or_default(),
            generation: crate::store::location_generation(),
        })
    }
    fn valid(&self, s: &App) -> bool {
        Self::from(s).as_ref() == Some(self)
    }
    fn binding(&self) -> String {
        wire::sha(
            &serde_json::to_vec(&(self.root.to_string_lossy(), &self.profile, self.generation))
                .expect("fixed scope"),
        )
    }
    // Role-independent replay domain; deliberately separate from the role-bound
    // ownership principal, so re-pairing as Member neither replays nor inherits Owner tasks.
    fn device_scope(&self, device: &str) -> String {
        wire::sha(
            &serde_json::to_vec(&(self.root.to_string_lossy(), &self.profile, device))
                .expect("fixed device scope"),
        )
    }
    fn principal(&self, device: &str, role: Role) -> String {
        wire::sha(
            &serde_json::to_vec(&(self.root.to_string_lossy(), &self.profile, device, role))
                .expect("fixed principal"),
        )
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Ticket {
    pub id: i64,
    pub hash: [u8; 64],
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Decision {
    Waiting,
    Accepted,
    Rejected,
    Finished(&'static str),
}
struct Review {
    ticket: Ticket,
    scope: Scope,
    offer: Option<Offer>,
    at: i64,
    opened: Option<(String, Instant)>,
    decision: Decision,
}
struct Pending {
    ticket: Ticket,
    scope: Scope,
    offer: Offer,
}
impl Pending {
    fn offer(scope: Scope, offer: Offer) -> Option<Self> {
        if !scope.binding().eq(&offer.binding) || Instant::now() >= offer.expires {
            return None;
        }
        let ticket = Ticket {
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            hash: offer.action().into_bytes().try_into().ok()?,
        };
        let mut lock = REVIEW.lock().ok()?;
        if lock.as_ref().is_some_and(|r| {
            matches!(r.decision, Decision::Waiting | Decision::Accepted)
                && r.offer.as_ref().is_some_and(|o| Instant::now() < o.expires)
        }) {
            return None;
        }
        *lock = Some(Review {
            ticket,
            scope: scope.clone(),
            offer: Some(offer.clone()),
            at: vestra_core::now_unix(),
            opened: None,
            decision: Decision::Waiting,
        });
        drop(lock);
        super::focus::wake_windows();
        Some(Self {
            ticket,
            scope,
            offer,
        })
    }
    fn decision(&self) -> Option<bool> {
        let lock = REVIEW.lock().ok()?;
        match lock.as_ref().filter(|r| r.ticket == self.ticket)?.decision {
            Decision::Accepted => Some(true),
            Decision::Rejected => Some(false),
            _ => None,
        }
    }
    fn finish(&self, words: &'static str) {
        if let Ok(mut lock) = REVIEW.lock() {
            if let Some(r) = lock.as_mut().filter(|r| r.ticket == self.ticket) {
                r.decision = Decision::Finished(words);
                r.opened = None;
                r.offer = None;
            }
        }
        super::focus::wake_windows();
    }
}
fn receipt_exists(db: &Connection, offer: &Offer) -> Result<bool, String> {
    let exists:bool=db.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type='table' AND name='phone_capture_receipts')",[],|r|r.get(0)).map_err(|_|"Capture unavailable".to_owned())?;
    if !exists {
        return Ok(false);
    }
    db.query_row(
        "SELECT 1 FROM phone_capture_receipts WHERE device_scope=?1 AND message=?2",
        params![offer.device_scope, offer.message],
        |r| r.get::<_, i64>(0),
    )
    .optional()
    .map(|r| r.is_some())
    .map_err(|_| "Capture unavailable".into())
}
fn commit(db: &mut Connection, p: &Pending) -> Result<(), String> {
    // Commit only after main verified the live service, root/profile/device/role and local
    // expanded decision. Re-check time, generation, exact action and durable replay in tx.
    let o = &p.offer;
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| "Capture not saved".to_owned())?;
    if Instant::now() >= o.expires
        || crate::store::location_generation() != p.scope.generation
        || o.binding != p.scope.binding()
        || o.action().as_bytes() != p.ticket.hash
        || receipt_exists(&tx, o)?
        || (o.role == Role::Member && o.draft.kind != Kind::Task)
    {
        return Err("Capture not saved".into());
    }
    let at = vestra_core::now_unix();
    let target = match o.draft.kind {
        Kind::Note => {
            vestra_core::create_note(
                &tx,
                o.draft.title.clone(),
                "Inbox".into(),
                String::new(),
                o.draft.body.clone(),
                None,
                None,
            )?
            .id
        }
        Kind::Task => {
            tx.execute("INSERT INTO tasks(title,description,status,priority,project_id,sprint_id,needs_triage,created_at,updated_at) VALUES(?1,?2,'backlog','medium',NULL,NULL,1,?3,?3)",params![o.draft.title,o.draft.body,at]).map_err(|_|"Capture not saved".to_owned())?;
            let id = tx.last_insert_rowid();
            vestra_core::add_task_activity(&tx, id, "Task created")?;
            id
        }
    };
    // Metadata from the exact admitted bytes, never raw media, token, code, path or inferred OCR.
    tx.execute_batch("CREATE TABLE IF NOT EXISTS phone_capture_receipts(principal TEXT NOT NULL,device_scope TEXT NOT NULL,message TEXT NOT NULL,binding TEXT NOT NULL,session TEXT NOT NULL,action TEXT NOT NULL,device TEXT NOT NULL,role TEXT NOT NULL,media_kind TEXT NOT NULL,media_bytes INTEGER NOT NULL,source_digest TEXT NOT NULL,width INTEGER,height INTEGER,duration_ms INTEGER,kind TEXT NOT NULL,target INTEGER NOT NULL,title_digest TEXT NOT NULL,body_digest TEXT NOT NULL,at INTEGER NOT NULL,PRIMARY KEY(device_scope,message))").map_err(|_|"Capture not saved".to_owned())?;
    tx.execute("INSERT INTO phone_capture_receipts(principal,device_scope,message,binding,session,action,device,role,media_kind,media_bytes,source_digest,width,height,duration_ms,kind,target,title_digest,body_digest,at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19)",params![o.principal,o.device_scope,o.message,o.binding,o.session,o.action(),o.device,o.role.word(),o.media.format.word(),o.media.bytes as i64,o.media.digest,o.media.dimensions.map(|v|v.0),o.media.dimensions.map(|v|v.1),o.media.duration_ms,o.draft.kind.word(),target,wire::sha(o.draft.title.as_bytes()),wire::sha(o.draft.body.as_bytes()),at]).map_err(|_|"Capture not saved".to_owned())?;
    if o.draft.kind == Kind::Task {
        tx.execute_batch("CREATE TABLE IF NOT EXISTS phone_capture_own_tasks(task INTEGER PRIMARY KEY REFERENCES tasks(id) ON DELETE CASCADE,principal TEXT NOT NULL)").map_err(|_|"Capture not saved".to_owned())?;
        tx.execute(
            "INSERT INTO phone_capture_own_tasks(task,principal) VALUES(?1,?2)",
            params![target, o.principal],
        )
        .map_err(|_| "Capture not saved".to_owned())?;
    }
    if Instant::now() >= o.expires || crate::store::location_generation() != p.scope.generation {
        return Err("Capture not saved".into());
    }
    tx.commit().map_err(|_| "Capture not saved".into())
}

pub(super) struct Form {
    enabled: bool,
    role: Option<Role>,
    device: TextEdit,
    scope: Option<Scope>,
    service: Option<Service>,
    qr: Option<rune::Image>,
    cache: Option<rune::ImageCache>,
    pending: Option<Pending>,
    status: Option<&'static str>,
}
impl Default for Form {
    fn default() -> Self {
        Self {
            enabled: false,
            role: None,
            device: TextEdit::new("fixture-device"),
            scope: None,
            service: None,
            qr: None,
            cache: None,
            pending: None,
            status: None,
        }
    }
}
impl Form {
    fn stop(&mut self, words: &'static str) {
        if let Some(service) = self.service.take() {
            service.stop();
        }
        if let Some(p) = self.pending.take() {
            p.finish("Phone capture review canceled");
        }
        self.scope = None;
        self.qr = None;
        self.cache = None;
        self.status = Some(words);
        super::focus::wake_windows();
    }
    fn disable(&mut self) {
        self.stop("Phone capture stopped");
        self.enabled = false;
        self.role = None;
    }
}
impl Drop for Form {
    fn drop(&mut self) {
        self.stop("Phone capture stopped");
    }
}
fn qr_png(payload: &str) -> Option<Vec<u8>> {
    let qr = qrcode::QrCode::new(payload.as_bytes()).ok()?;
    let w = qr.width();
    let colors = qr.to_colors();
    let quiet = 4usize;
    let scale = 5usize;
    let side = ((w + quiet * 2) * scale) as u32;
    let img = image::RgbImage::from_fn(side, side, |x, y| {
        let x = x as usize / scale;
        let y = y as usize / scale;
        let dark = x >= quiet
            && y >= quiet
            && x < quiet + w
            && y < quiet + w
            && colors[(y - quiet) * w + (x - quiet)] == qrcode::Color::Dark;
        image::Rgb([if dark { 0 } else { 255 }; 3])
    });
    let mut output = std::io::Cursor::new(Vec::new());
    img.write_to(&mut output, image::ImageFormat::Png).ok()?;
    Some(output.into_inner())
}
fn start(s: &mut App) {
    if !s.set.phone.enabled || s.set.phone.service.is_some() {
        return;
    }
    let Some(scope) = Scope::from(s) else {
        s.set.phone.status = Some("Pairing unavailable");
        return;
    };
    let Some(role) = s.set.phone.role else { return };
    let device = s.set.phone.device.text.clone();
    let result = (|| {
        let service = Service::start(
            scope.binding(),
            scope.principal(&device, role),
            scope.device_scope(&device),
            device,
            role,
        )?;
        let c = service.challenge().ok_or("Pairing unavailable")?;
        let png = qr_png(&service.descriptor(&c)).ok_or("Pairing unavailable")?;
        Ok::<_, String>((service, png))
    })();
    match result {
        Ok((service, png)) => {
            let cache = rune::ImageCache::new(std::sync::Arc::new(super::focus::wake_windows));
            let qr = cache.load(png);
            s.set.phone.scope = Some(scope);
            s.set.phone.service = Some(service);
            s.set.phone.qr = Some(qr);
            s.set.phone.cache = Some(cache);
            s.set.phone.status = Some("Waiting for local fixture");
        }
        Err(_) => s.set.phone.status = Some("Pairing unavailable"),
    }
}
pub(crate) fn poll(s: &mut App, tx: &mut Tx) -> bool {
    if s.notch || s.set.phone.service.is_none() {
        return false;
    }
    tx.wake_after(Duration::from_millis(100));
    if !s.set.phone.enabled
        || !s
            .set
            .phone
            .scope
            .as_ref()
            .is_some_and(|scope| scope.valid(s))
        || !s.set.phone.service.as_ref().is_some_and(Service::living)
    {
        s.set.phone.stop("Phone capture stopped or expired");
        return true;
    }
    let mut changed = false;
    if s.set.phone.service.as_ref().is_some_and(Service::paired) && s.set.phone.qr.is_some() {
        s.set.phone.qr = None;
        s.set.phone.cache = None;
        s.set.phone.status = Some("Local fixture paired");
        changed = true;
    }
    if let Some(offer) = s.set.phone.service.as_ref().and_then(Service::take) {
        // Never surface already committed replay from a fresh session and never read any
        // target Note, Task, workspace file, prior chat or user model/provider settings.
        let new = s
            .store
            .read(|db| receipt_exists(db, &offer))
            .map(|v| !v)
            .unwrap_or(false);
        if new
            && s.set.phone.pending.is_none()
            && s.set
                .phone
                .service
                .as_ref()
                .is_some_and(|service| service.live(&offer))
        {
            let scope = s.set.phone.scope.as_ref().expect("validated").clone();
            s.set.phone.pending = Pending::offer(scope, offer);
        }
        if s.set.phone.pending.is_none() {
            if let Some(service) = &s.set.phone.service {
                service.finish();
            }
        }
        changed = true;
    }
    if let Some(p) = s.set.phone.pending.take() {
        let valid = p.scope.valid(s)
            && s.set
                .phone
                .service
                .as_ref()
                .is_some_and(|service| service.live(&p.offer));
        let mut done = None;
        if !valid {
            done = Some("Phone capture review canceled");
        } else {
            match p.decision() {
                Some(false) => done = Some("Phone capture rejected"),
                Some(true) => {
                    // Hold the service gate across the short atomic local transaction: revoke/expiry
                    // cannot be overtaken by a copied or stale device offer.
                    let result = s
                        .set
                        .phone
                        .service
                        .as_ref()
                        .and_then(|svc| {
                            svc.consuming(&p.offer, || s.store.write(|db| commit(db, &p)))
                        })
                        .flatten();
                    done = Some(if result.is_some() {
                        "Phone capture saved"
                    } else {
                        "Phone capture not saved"
                    });
                }
                None => {}
            }
        }
        if let Some(words) = done {
            p.finish(words);
            if let Some(svc) = &s.set.phone.service {
                svc.finish();
            }
            s.set.phone.status = Some(words);
            changed = true;
        } else {
            s.set.phone.pending = Some(p);
        }
    }
    changed
}

// The local Notch may only record a fresh exact decision. No model, remote request, or Notch
// itself can create a Task/Note. The main service owns all commit and authorization checks.
pub(super) fn alert(s: &App) -> Option<(Ticket, i64)> {
    let lock = REVIEW.lock().ok()?;
    let r = lock.as_ref()?;
    (r.decision == Decision::Waiting
        && r.scope.valid(s)
        && r.offer.as_ref().is_some_and(|o| Instant::now() < o.expires))
    .then_some((r.ticket, r.at))
}
pub(super) fn open(s: &mut App, tx: &mut Tx, ticket: Ticket) {
    if !s.notch {
        return;
    }
    let mut lock = match REVIEW.lock() {
        Ok(l) => l,
        Err(_) => return,
    };
    let Some(r) = lock.as_mut().filter(|r| {
        r.ticket == ticket
            && r.decision == Decision::Waiting
            && r.scope.valid(s)
            && r.offer.as_ref().is_some_and(|o| Instant::now() < o.expires)
    }) else {
        return;
    };
    r.opened = Some((s.island.key.clone(), Instant::now()));
    drop(lock);
    if !s.island.shell.open() {
        island::toggle_panel(s, tx);
    }
    s.island.detail = Some(notch::Detail::PhoneCaptureApproval(ticket.id, ticket.hash));
    island::fit(s, tx);
}
pub(super) fn reject(s: &App, ticket: Ticket) {
    if !s.notch {
        return;
    }
    if let Ok(mut lock) = REVIEW.lock() {
        if let Some(r) = lock
            .as_mut()
            .filter(|r| r.ticket == ticket && r.decision == Decision::Waiting && r.scope.valid(s))
        {
            r.decision = Decision::Rejected;
            r.opened = None;
        }
    }
    super::focus::wake_windows();
}
fn accept(s: &App, ticket: Ticket) {
    if !s.notch
        || s.island.detail != Some(notch::Detail::PhoneCaptureApproval(ticket.id, ticket.hash))
        || !s.island.shell.open()
        || s.island.shell.expansion() < 1.0
        || super::notch_alert::panel_alert(s).is_some()
        || s.store.error.is_some()
    {
        return;
    }
    if let Ok(mut lock) = REVIEW.lock() {
        if let Some(r) = lock.as_mut().filter(|r| {
            r.ticket == ticket
                && r.decision == Decision::Waiting
                && r.scope.valid(s)
                && r.offer.as_ref().is_some_and(|o| Instant::now() < o.expires)
                && r.opened.as_ref().is_some_and(|(window, when)| {
                    window == &s.island.key && when.elapsed() >= SETTLE
                })
        }) {
            r.decision = Decision::Accepted;
            r.opened = None;
        }
    }
    super::focus::wake_windows();
}
pub(super) fn panel(s: &App, ticket: Ticket) -> El {
    let snapshot = REVIEW.lock().ok().and_then(|lock| {
        lock.as_ref()
            .filter(|r| r.ticket == ticket && r.scope.valid(s))
            .map(|r| (r.decision, r.offer.clone()))
    });
    let mut result = col()
        .w(590.)
        .h_full()
        .gap(5.)
        .child(notch::heading(t("Review phone capture draft")));
    let Some((decision, offer)) = snapshot else {
        return result.child(notch::hint(t("Phone capture review canceled")));
    };
    if let Decision::Finished(words) = decision {
        return result.child(notch::hint(t(words)));
    }
    if decision != Decision::Waiting {
        return result.child(notch::hint(t("Waiting for local desktop result")));
    }
    let Some(o) = offer.filter(|o| Instant::now() < o.expires) else {
        return result.child(notch::hint(t("Phone capture review canceled")));
    };
    if super::notch_alert::panel_alert(s).is_some() || s.store.error.is_some() {
        return result
            .child(notch::hint(t("Clear other Notch alerts before reviewing capture")).wrap());
    }
    let media_detail = if let Some((w, h)) = o.media.dimensions {
        format!("{w}×{h}")
    } else {
        format!("{} ms", o.media.duration_ms.unwrap_or(0))
    };
    result = result
        .child(
            notch::hint(format!(
                "{}: {} ({})",
                t("Verified fixture device"),
                o.device,
                t(o.role.label())
            ))
            .wrap()
            .key("phone-review-device"),
        )
        .child(
            notch::hint(format!(
                "{} · {} · {} bytes · {}",
                t(o.draft.kind.label()),
                o.media.format.word().to_uppercase(),
                o.media.bytes,
                media_detail
            ))
            .wrap(),
        )
        .child(
            notch::hint(format!("SHA-256: {}", o.media.digest))
                .wrap()
                .key("phone-review-digest"),
        )
        .child(
            notch::hint(t(
                "Manual draft only; raw media discarded, no OCR or transcription",
            ))
            .wrap(),
        )
        .child(
            notch::hint(format!("{}: {}", t("Title"), wire::literal(&o.draft.title)))
                .wrap()
                .key("phone-review-title"),
        )
        .child(
            notch::hint(format!("{}: {}", t("Body"), wire::literal(&o.draft.body)))
                .wrap()
                .key("phone-review-body"),
        );
    result.child(
        row()
            .gap(7.)
            .child(
                notch::button(None, t("Accept"), true)
                    .key("phone-review-accept")
                    .on_press(move |s: &mut App| accept(s, ticket)),
            )
            .child(
                notch::button(None, t("Reject"), false)
                    .key("phone-review-reject")
                    .on_press(move |s: &mut App| reject(s, ticket)),
            ),
    )
}

pub(super) fn view(s: &App, k: &Kit) -> El {
    let f = &s.set.phone;
    let mut out = col().w_full().gap(12.).child(settings::head(
        t("Phone capture Beta"),
        t("Disposable local fixture only. No mobile account, LAN or Internet connection. No OCR or transcription."), k,
    ).key("phone-capture-head"));
    out = out.child(settings::board(col().child(settings::line(
        t("Phone capture Beta"),
        t("Off by default on every desktop restart. Enable only to test localhost pairing."),
        Some(settings::toggle(f.enabled,t("Phone capture Beta"),k).key("phone-capture-enable").on_press(|s:&mut App| {
            if s.set.phone.enabled {s.set.phone.disable()} else {s.set.phone.enabled=true;}
        })),k,
    )),k).key("phone-capture-opt-in"));
    if !f.enabled {
        return out;
    }
    if f.service.is_none() {
        let role = f.role;
        let mut controls=col().child(settings::line(t("Fixture device ID"),t("Use a short ASCII device ID for this local fixture."),Some(TextInput::new(&f.device).label(t("Fixture device ID")).on_edit(|s:&mut App|&mut s.set.phone.device).width(Some(180.)).build(k).key("phone-device")),k))
        .child(settings::line(t("Choose device role"),t("Owner can propose a new note or task. Member can propose only their own new task."),Some(row().gap(6.)
            .child(settings::chip(t("Owner"),role==Some(Role::Owner),k).key("phone-role-owner").on_press(|s:&mut App|s.set.phone.role=Some(Role::Owner)))
            .child(settings::chip(t("Member"),role==Some(Role::Member),k).key("phone-role-member").on_press(|s:&mut App|s.set.phone.role=Some(Role::Member)))),k));
        if role.is_some() && wire::ident(&f.device.text, 32) {
            controls=controls.child(settings::line(t("Start local fixture pairing"),t("Generate a new loopback QR and one-time code. No real phone connects in this beta."),Some(settings::chip(t("Start pairing"),false,k).key("phone-capture-start").on_press(start)),k).key("phone-pair-start-row"));
        }
        out = out.child(settings::board(controls, k).key("phone-pair-controls"));
    } else if let Some(service) = &f.service {
        out = out.child(
            settings::board(
                col().child(settings::line(
                    t("Fixture session"),
                    t("Stop or revoke immediately ends the volatile pairing and review."),
                    Some(
                        row()
                            .gap(6.)
                            .child(
                                settings::chip(t("Stop"), false, k)
                                    .key("phone-capture-stop")
                                    .on_press(|s: &mut App| {
                                        s.set.phone.stop("Phone capture stopped")
                                    }),
                            )
                            .child(
                                settings::chip(t("Revoke"), false, k)
                                    .key("phone-capture-revoke")
                                    .on_press(|s: &mut App| {
                                        s.set.phone.stop("Phone capture revoked")
                                    }),
                            ),
                    ),
                    k,
                )),
                k,
            )
            .key("phone-session-controls"),
        );
        if let Some(c) = service.challenge() {
            if let Some(qr) = &f.qr {
                out = out.child(
                    el().size(190., 190.)
                        .pixels_fit(qr.pixels(), rune::SurfaceFit::Fit)
                        .role("img")
                        .label(t("Local fixture QR only"))
                        .key("phone-capture-qr"),
                );
            }
            out=out.child(text(format!("{}: 127.0.0.1:{}",t("Local endpoint"),service.port)).key("phone-endpoint"))
                .child(text(format!("{}: {}",t("Challenge nonce"),c.nonce)).wrap().key("phone-nonce"))
                .child(text(format!("{}: {}",t("Pairing code"),c.code)).key("phone-code"))
                .child(text(t("Code expires after 10 minutes or five failed attempts. The QR does not contain the code.")).wrap().color(k.c.text_muted).key("phone-code-limits"));
        }
    }
    if let Some(status) = f.status {
        out = out.child(
            text(t(status))
                .wrap()
                .color(k.c.text_muted)
                .key("phone-status"),
        );
    }
    out.child(text(t("PNG/JPEG up to 512 KiB and 1024 pixels per side; PCM WAV 16 kHz mono up to 30 seconds. Only metadata and manually entered short draft are retained after Accept; no raw media saved.")).wrap().color(k.c.text_muted).key("phone-media-limits"))
}

#[cfg(test)]
#[path = "phone_capture_tests.rs"]
mod tests;
