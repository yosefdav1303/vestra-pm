use super::intent::{local_only, mentions, sensitive};
use super::{Issue, evidence, network, t, text};
use chrono::{Local, NaiveDate};
use std::time::{Duration, Instant};
use url::Url;

pub struct Deadline {
    pub date: String,
    pub evidence: String,
    pub changed: bool,
}

pub fn watch_url(request: &str) -> Option<String> {
    if local_only(request) || request.matches("://").count() != 1 {
        return None;
    }
    let (before, rest) = request.split_once("https://")?;
    let (path, after) = rest
        .split_once(|c: char| c.is_whitespace() || c == ')')
        .unwrap_or((rest, ""));
    if !before.ends_with("](") && sensitive(&format!("{before} {after}")) {
        return None;
    }
    let target = path
        .split_once("#:~:text=")
        .map_or(path, |(target, _)| target);
    let raw = format!("https://{}", target.trim_end_matches([',', '.']));
    if sensitive(&raw) {
        return None;
    }
    network::public_url(&raw).map(String::from)
}

pub fn deadline(url: &str, previous: Option<&str>) -> Result<Deadline, String> {
    let approved = watch_url(url)
        .filter(|target| target == url)
        .and_then(|target| network::public_url(&target))
        .ok_or_else(|| Issue::Private.message().to_owned())?;
    let expiry = Instant::now() + Duration::from_secs(12);
    let (page, body) = network::fetch(&network::agent(), approved.clone(), expiry, &|| false)
        .map_err(|e| e.message().to_owned())?;
    if page != approved {
        return Err(Issue::Unreadable.message().to_owned());
    }
    observe_deadline(&page, &body, previous)
}

fn month(value: &str) -> Option<u32> {
    let names = [
        ["january", "januari", "jan"],
        ["february", "februari", "feb"],
        ["march", "maret", "mar"],
        ["april", "april", "apr"],
        ["may", "mei", "may"],
        ["june", "juni", "jun"],
        ["july", "juli", "jul"],
        ["august", "agustus", "aug"],
        ["september", "september", "sep"],
        ["october", "oktober", "oct"],
        ["november", "november", "nov"],
        ["december", "desember", "dec"],
    ];
    names
        .iter()
        .position(|forms| forms.contains(&value))
        .map(|n| n as u32 + 1)
}

pub(super) fn written_date(parts: &[&str]) -> Option<NaiveDate> {
    let [one, two, yr] = parts else { return None };
    if yr.len() != 4 {
        return None;
    }
    let (day, m) = month(one).map_or((*one, month(two)), |m| (*two, Some(m)));
    NaiveDate::from_ymd_opt(yr.parse().ok()?, m?, day.parse().ok()?)
}

fn closing_date(line: &str) -> Option<NaiveDate> {
    let lower = line.to_lowercase();
    if !mentions(
        &lower,
        &[
            "pendaftaran",
            "registrasi",
            "registration",
            "applications",
            "deadline",
            "tenggat",
        ],
    ) || !mentions(
        &lower,
        &[
            "batas",
            "tenggat",
            "ditutup",
            "penutupan",
            "berakhir",
            "diperpanjang",
            "hingga",
            "sampai",
            "deadline",
            "extended",
            "closes",
            "ends",
            "until",
        ],
    ) || mentions(
        &lower,
        &[
            "proposed",
            "draft",
            "usulan",
            "belum",
            "cancelled",
            "dibatalkan",
        ],
    ) {
        return None;
    }
    let last = [
        " hingga ",
        " sampai ",
        " menjadi ",
        " until ",
        " extended to ",
        " to ",
    ]
    .iter()
    .filter_map(|marker| lower.rfind(marker).map(|i| i + marker.len()))
    .max()
    .unwrap_or(0);
    let tokens: Vec<_> = lower[last..]
        .split(|c: char| !c.is_alphanumeric() && c != '-')
        .filter(|s| !s.is_empty())
        .collect();
    let mut dates = tokens
        .iter()
        .filter_map(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok())
        .chain(tokens.windows(3).filter_map(written_date));
    let date = dates.next()?;
    dates.next().is_none().then_some(date)
}

pub(crate) fn observe_deadline(
    url: &Url,
    body: &str,
    previous: Option<&str>,
) -> Result<Deadline, String> {
    let page = text::read(body).map_err(|issue| issue.message().to_owned())?;
    let unknown =
        || t("Could not confirm a single registration deadline. Check the public page.").to_owned();
    let mut matches = page
        .lines
        .iter()
        .filter_map(|text| closing_date(text).map(|date| (date, text)));
    let (new, quote) = matches.next().ok_or_else(unknown)?;
    if matches.any(|(other, _)| other != new) {
        return Err(unknown());
    }
    let date = new.to_string();
    let old = previous
        .map(|day| NaiveDate::parse_from_str(day, "%Y-%m-%d"))
        .transpose()
        .map_err(|_| unknown())?;
    let changed = old.is_some_and(|old| old != new);
    let evidence = format!(
        "{}\n\n{} · {}",
        evidence::cite(url, &page, quote, false),
        t("Checked"),
        crate::pages::date_picker::stamp(Local::now())
    );
    Ok(Deadline {
        date,
        evidence,
        changed,
    })
}
