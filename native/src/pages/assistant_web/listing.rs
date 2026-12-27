//! Reads one job advertisement from a page: first from the data that sites add for search
//! engines, otherwise from its heading and text.

use super::text;
use super::watch::written_date;
use crate::bots::hunt::{Listing, iso_day};
use chrono::{Local, NaiveDate};
use scraper::{Html, Selector};
use serde_json::Value;
use url::Url;

/// Sites that show the advertisements of others.
const PORTALS: &[&str] = &[
    "jobstreet", "jobsdb", "glints", "kalibrr", "karir", "loker", "indeed", "linkedin", "topkarir", "dealls", "kitalulus",
    "jora", "talent", "jooble", "glassdoor", "urbanhire", "techinasia", "monster", "careerjet", "adzuna", "lokerid", "seek",
    "foundit", "jobindo", "bebee", "trovit", "mitula", "whatjobs", "facebook", "instagram",
];
/// Systems that employers run their own openings with.
const SYSTEMS: &[&str] = &[
    "greenhouse.io", "lever.co", "ashbyhq.com", "myworkdayjobs.com", "smartrecruiters.com", "workable.com", "bamboohr.com",
    "recruitee.com", "teamtailor.com", "icims.com", "successfactors.com", "oraclecloud.com", "personio.com", "breezy.hr",
];

fn labels(host: &str) -> Vec<&str> {
    host.split(['.', '-']).collect()
}

/// Whether the employer itself speaks on this page.
pub(super) fn official(host: &str, org: &str, given: bool) -> bool {
    if labels(host).iter().any(|label| PORTALS.contains(label)) {
        return false;
    }
    if given || SYSTEMS.iter().any(|system| host == *system || host.ends_with(&format!(".{system}"))) {
        return true;
    }
    let org = org.to_lowercase();
    let words: Vec<&str> = org.split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty()).collect();
    const COMMON: &[&str] = &["bank", "group", "indonesia", "persero", "company", "digital", "solutions", "teknologi", "technology"];
    let bare: String = host.chars().filter(|c| c.is_alphanumeric()).collect();
    words.iter().any(|word| word.len() >= 3 && !COMMON.contains(word) && bare.contains(word))
        || words.windows(2).any(|pair| bare.contains(&pair.concat()))
}

fn select(selector: &str) -> Selector {
    Selector::parse(selector).unwrap()
}

/// Text of a value that may be a name, a list of names or a thing with a name.
fn named(value: &Value) -> String {
    match value {
        Value::String(text) => tidy(text),
        Value::Number(number) => number.to_string(),
        Value::Array(list) => {
            let mut parts: Vec<String> = Vec::new();
            for part in list.iter().map(named).filter(|part| !part.is_empty()) {
                if !parts.contains(&part) {
                    parts.push(part);
                }
            }
            parts.join(", ")
        }
        Value::Object(_) => ["name", "value", "@id"].iter().map(|key| named(&value[*key])).find(|text| !text.is_empty()).unwrap_or_default(),
        _ => String::new(),
    }
}

fn tidy(text: &str) -> String {
    let text: String = Html::parse_fragment(text).root_element().text().collect();
    text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(200).collect()
}

/// The number an employer gives an opening. Sites also put a company's name there, which would
/// make all of its openings one.
fn number(job: &Value, org: &str) -> Option<String> {
    let held = match &job["identifier"] {
        Value::Array(list) => list.first().cloned().unwrap_or_default(),
        one => one.clone(),
    };
    let id = match &held {
        Value::Object(_) => named(&held["value"]),
        other => named(other),
    };
    let fits = id.chars().any(|c| c.is_ascii_digit()) && id.chars().count() <= 60 && !id.eq_ignore_ascii_case(org);
    fits.then_some(id)
}

/// Every advertisement in the data of a page.
fn postings(value: &Value, found: &mut Vec<Value>, depth: usize) {
    if depth > 6 || found.len() > 40 {
        return;
    }
    match value {
        Value::Array(list) => list.iter().for_each(|part| postings(part, found, depth + 1)),
        Value::Object(held) => {
            let kind = named(&held.get("@type").cloned().unwrap_or_default());
            if kind.split(", ").any(|kind| kind == "JobPosting") {
                found.push(value.clone());
                return;
            }
            for key in ["@graph", "itemListElement", "item", "mainEntity", "about", "hasPart"] {
                if let Some(inner) = held.get(key) {
                    postings(inner, found, depth + 1);
                }
            }
        }
        _ => {}
    }
}

fn places(job: &Value) -> (String, String) {
    let list = match &job["jobLocation"] {
        Value::Array(list) => list.clone(),
        Value::Null => Vec::new(),
        one => vec![one.clone()],
    };
    let mut names: Vec<String> = Vec::new();
    let mut country = String::new();
    for place in &list {
        let address = &place["address"];
        if country.is_empty() {
            country = named(&address["addressCountry"]);
        }
        let name = match address {
            Value::String(text) => tidy(text),
            _ => {
                let mut parts: Vec<String> = Vec::new();
                for part in ["addressLocality", "addressRegion"].iter().map(|key| named(&address[*key])) {
                    if !part.is_empty() && !parts.iter().any(|held| held.to_lowercase().contains(&part.to_lowercase())) {
                        parts.push(part);
                    }
                }
                parts.join(", ")
            }
        };
        if !name.is_empty() && !names.contains(&name) {
            names.push(name);
        }
    }
    if named(&job["jobLocationType"]).eq_ignore_ascii_case("telecommute") {
        names.push("Remote".into());
    }
    names.truncate(3);
    (names.join(" / "), country)
}

fn contract(raw: &str) -> String {
    let word = |part: &str| match part.trim().to_uppercase().replace(['-', ' '], "_").as_str() {
        "FULL_TIME" => "Full-time".to_owned(),
        "PART_TIME" => "Part-time".to_owned(),
        "CONTRACTOR" | "CONTRACT" => "Contract".to_owned(),
        "TEMPORARY" => "Temporary".to_owned(),
        "INTERN" | "INTERNSHIP" => "Internship".to_owned(),
        "OTHER" | "" => String::new(),
        _ => part.trim().to_owned(),
    };
    raw.split(',').map(word).filter(|part| !part.is_empty()).collect::<Vec<_>>().join(", ")
}

/// Requirements in the page's own words, at most eight of them.
fn needs(lines: &[String]) -> Vec<String> {
    const HEAD: &[&str] = &[
        "kualifikasi", "persyaratan", "syarat", "requirement", "qualification", "what you'll need", "what you need", "who you are",
        "kriteria", "must have",
    ];
    const OVER: &[&str] = &[
        "benefit", "tanggung jawab", "responsibilit", "deskripsi", "about", "tentang", "cara melamar", "how to apply", "what we offer",
        "tunjangan", "fasilitas", "lamar", "batas", "deadline", "apply", "tenggat", "kirim",
    ];
    let mut found = Vec::new();
    let mut inside = false;
    for line in lines {
        let low = line.to_lowercase();
        let short = line.chars().count() <= 60;
        if short && HEAD.iter().any(|head| low.contains(head)) {
            inside = true;
            continue;
        }
        if short && OVER.iter().any(|head| low.starts_with(head)) {
            inside = false;
        }
        if inside && line.chars().count() >= 12 {
            let line = line.trim_start_matches(|c: char| !c.is_alphanumeric());
            found.push(line.chars().take(220).collect());
        }
        if found.len() == 8 {
            break;
        }
    }
    found
}

/// What a page says when an opening is over. Words about the future, like "ditutup pada", are
/// left out, because they say when it will be.
fn over(lines: &[String]) -> Option<String> {
    const SHUT: &[&str] = &[
        "lowongan ini sudah ditutup", "lowongan ini telah ditutup", "lowongan sudah ditutup", "lowongan telah ditutup",
        "lowongan ini sudah tidak tersedia", "lowongan ini tidak lagi tersedia", "lowongan sudah berakhir", "lowongan telah berakhir",
        "lowongan ini sudah berakhir", "lowongan ini telah berakhir", "posisi ini sudah terisi", "posisi ini telah terisi",
        "posisi ini sudah ditutup", "posisi ini telah ditutup", "tidak lagi menerima lamaran", "sudah tidak menerima lamaran",
        "lamaran sudah ditutup", "lamaran telah ditutup", "iklan ini sudah berakhir", "iklan ini telah berakhir",
        "no longer accepting applications", "not accepting applications", "applications are closed", "applications have closed",
        "applications for this job are closed", "this job is closed", "this job has been closed", "this position is closed",
        "this position has been filled", "position has been filled", "job has been filled", "this job has expired",
        "this job is no longer available", "this position is no longer available", "job posting has expired",
        "this job is no longer open", "this position is no longer open", "this requisition is closed", "vacancy is closed",
    ];
    let said = lines.iter().find(|line| {
        let low = line.to_lowercase();
        line.chars().count() <= 240 && SHUT.iter().any(|words| low.contains(words))
    });
    // Portals put a bare "Ditutup" or "Berakhir 4 bulan lalu" near the name of the job.
    let marked = || {
        lines.iter().take(40).find(|line| {
            let low = line.to_lowercase();
            let bare = |part: &str| ["ditutup", "closed", "expired", "lowongan ditutup", "job closed", "position closed"].contains(&part);
            let past = |part: &str| {
                ["berakhir ", "ditutup ", "closed ", "expired ", "ended "].iter().any(|word| part.starts_with(word))
                    && [" ago", " lalu"].iter().any(|word| part.ends_with(word))
            };
            line.chars().count() <= 60 && low.split(['.', '·', '|']).map(str::trim).any(|part| bare(part) || past(part))
        })
    };
    said.or_else(marked).cloned()
}

/// The last day to apply, when a line names it and only one date.
fn closing(lines: &[String]) -> Option<String> {
    let about = ["batas", "tenggat", "deadline", "closing date", "close date", "apply before", "apply by", "ditutup pada", "lamar sebelum"];
    let day = |line: &String| -> Option<String> {
        let low = line.to_lowercase();
        if line.chars().count() > 200 || !about.iter().any(|word| low.contains(word)) {
            return None;
        }
        let words: Vec<&str> = low.split(|c: char| !c.is_alphanumeric() && c != '-').filter(|word| !word.is_empty()).collect();
        let written = words.windows(3).filter_map(written_date);
        let mut days: Vec<NaiveDate> = words.iter().filter_map(|word| NaiveDate::parse_from_str(word, "%Y-%m-%d").ok()).chain(written).collect();
        days.dedup();
        (days.len() == 1).then(|| days[0].to_string())
    };
    lines.iter().find_map(day)
}

/// The advertisement on a page, or `None` when it shows a list, a form or something else.
/// `given` says that the user named this address.
pub(super) fn read(url: &Url, html: &str, given: bool) -> Option<Listing> {
    let doc = Html::parse_document(html);
    let mut found = Vec::new();
    for script in doc.select(&select("script[type='application/ld+json']")).take(20) {
        let raw: String = script.text().collect();
        if let Ok(value) = serde_json::from_str::<Value>(raw.trim().trim_end_matches(';')) {
            postings(&value, &mut found, 0);
        }
    }
    let host = url.domain().unwrap_or_default().trim_start_matches("www.").to_owned();
    let page = text::read(html).ok();
    let lines = page.as_ref().map(|page| page.lines.clone()).unwrap_or_default();
    let today = Local::now().date_naive().to_string();
    // Several advertisements make a list. Their own pages are read one by one.
    if let [job] = found.as_slice() {
        let title = named(&job["title"]);
        if title.is_empty() {
            return None;
        }
        let described = job["description"].as_str().unwrap_or_default();
        let inner = described.replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&");
        let told = text::read(&format!("<main>{inner}</main>")).map(|page| page.lines).unwrap_or_default();
        let org = named(&job["hiringOrganization"]);
        let (place, country) = places(job);
        let closes = job["validThrough"].as_str().and_then(iso_day).or_else(|| closing(&lines));
        let shut = over(&lines).or_else(|| {
            let day = closes.as_ref().filter(|day| **day < today)?;
            Some(crate::i18n::t("The last day to apply was {0}.").replace("{0}", day))
        });
        let needs = [needs(&told), needs(&lines)].into_iter().find(|list| !list.is_empty()).unwrap_or_default();
        let mut text = told.join("\n");
        for key in ["skills", "qualifications", "responsibilities", "experienceRequirements", "industry", "occupationalCategory"] {
            text.push('\n');
            text.push_str(&named(&job[key]));
        }
        if told.is_empty() {
            text.push_str(&lines.join("\n"));
        }
        return Some(Listing {
            official: official(&host, &org, given),
            ids: number(job, &org).into_iter().collect(),
            url: url.to_string(),
            contract: contract(&named(&job["employmentType"])),
            published: job["datePosted"].as_str().and_then(iso_day),
            apply: None,
            title,
            org,
            place,
            country,
            closes,
            needs,
            shut,
            text,
        });
    }
    if !found.is_empty() {
        return None;
    }
    // Without such data only a page that plainly is one advertisement counts.
    let heads: Vec<String> = doc.select(&select("h1")).map(|head| head.text().collect::<String>()).collect();
    let [title] = heads.as_slice() else { return None };
    let title = tidy(title);
    let all = lines.join("\n");
    let low = all.to_lowercase();
    let shut = over(&lines);
    let needs = needs(&lines);
    let applies = ["lamar", "apply", "kirim cv", "submit your cv"].iter().any(|word| low.contains(word));
    if title.is_empty() || title.chars().count() > 120 || (needs.is_empty() && shut.is_none()) || !(applies || shut.is_some()) {
        return None;
    }
    let closes = closing(&lines);
    let shut = shut.or_else(|| {
        let day = closes.as_ref().filter(|day| **day < today)?;
        Some(crate::i18n::t("The last day to apply was {0}.").replace("{0}", day))
    });
    let meta = |name: &str| doc.select(&select(name)).find_map(|meta| meta.attr("content")).map(tidy).unwrap_or_default();
    let site = meta("meta[property='og:site_name']");
    let official = official(&host, &site, given);
    // A portal names the employer in its share title: "IT Business Analyst at PT Contoh".
    let shared = meta("meta[property='og:title']");
    let employer = shared
        .strip_prefix(title.as_str())
        .and_then(|rest| [" at ", " di ", " - "].iter().find_map(|word| rest.strip_prefix(word)))
        .map(|rest| rest.split(" | ").next().unwrap_or(rest).trim().to_owned())
        .filter(|org| !org.is_empty() && org.chars().count() <= 80);
    Some(Listing {
        url: url.to_string(),
        org: if official { site } else { employer.unwrap_or_default() },
        published: page.as_ref().and_then(|page| page.date()).and_then(iso_day),
        title,
        needs,
        closes,
        shut,
        official,
        text: all,
        ..Listing::default()
    })
}

/// Links on a list of openings that lead to one that may fit, in the order they stand.
pub(super) fn links(page: &Url, html: &str, fits: &dyn Fn(&str) -> bool) -> Vec<Url> {
    let doc = Html::parse_document(html);
    let mut found: Vec<Url> = Vec::new();
    let own = super::reading::site(page.domain().unwrap_or_default());
    for anchor in doc.select(&select("a[href]")).take(1500) {
        let Some(mut url) = anchor.attr("href").and_then(|to| page.join(to).ok()).and_then(|url| super::network::public_url(url.as_str())) else {
            continue;
        };
        url.set_fragment(None);
        let host = url.domain().unwrap_or_default();
        let near = super::reading::site(host) == own || SYSTEMS.iter().any(|system| host.ends_with(system));
        let words: String = anchor.text().collect::<Vec<_>>().join(" ");
        let slug = url.path().replace(['-', '_', '/', '+'], " ");
        if !near || url == *page || !(fits(&words) || fits(&slug)) || found.contains(&url) {
            continue;
        }
        found.push(url);
    }
    found
}

#[cfg(test)]
#[path = "listing_tests.rs"]
mod tests;
