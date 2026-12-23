use super::{
    Fleet, Job,
    jobs::{DAILY, DAYS, Output, Trigger, WEEKDAYS},
    t,
};
use chrono::{DateTime, Duration, Local};
use vestra_core::{Project, Task};

const ID_DAYS: [&str; 7] = [
    "senin", "selasa", "rabu", "kamis", "jumat", "sabtu", "minggu",
];

fn normalize(words: &str) -> String {
    words
        .to_lowercase()
        .replace([',', '?', '!', ';', '"', '“', '”'], " ")
        .replace("jum'at", "jumat")
        .split_whitespace()
        .map(|w| w.trim_end_matches('.'))
        .collect::<Vec<_>>()
        .join(" ")
}

fn contains(words: &str, phrases: &[&str]) -> bool {
    phrases.iter().any(|p| {
        words.match_indices(p).any(|(at, s)| {
            (at == 0 || words[..at].ends_with(' '))
                && (at + s.len() == words.len() || words[at + s.len()..].starts_with(' '))
        })
    })
}

fn weekday(words: &str) -> Option<u8> {
    (0..7)
        .find(|i| contains(words, &[ID_DAYS[*i], &DAYS[*i].to_lowercase()]))
        .map(|i| 1 << i)
}

fn project<'a>(text: &str, projects: &'a [Project]) -> Result<Option<&'a Project>, String> {
    let Some(rest) = ["proyek ", "project ", "projek "]
        .iter()
        .find_map(|p| text.split_once(p).map(|(_, s)| s))
    else {
        if contains(text, &["proyek", "project", "projek"]) {
            return Err(t("Which project should I use?").into());
        }
        return Ok(None);
    };
    let mut options: Vec<_> = projects
        .iter()
        .filter(|p| {
            let name = normalize(&p.name);
            rest.strip_prefix(&name)
                .is_some_and(|tail| tail.is_empty() || tail.starts_with(' '))
        })
        .collect();
    options.sort_by_key(|p| std::cmp::Reverse(p.name.len()));
    match options.as_slice() {
        [] => Err(t("Which project should I use?").into()),
        [a, b, ..] if a.name.len() == b.name.len() => Err(t("Which project should I use?").into()),
        [p, ..] => Ok(Some(*p)),
    }
}

fn clock(text: &str, ask: bool) -> Result<Option<u32>, String> {
    let tokens: Vec<_> = text.split_whitespace().collect();
    let pm = contains(text, &["pm", "malam", "sore", "siang"]);
    let am = contains(text, &["am", "pagi", "morning"]);
    for (index, word) in tokens.iter().copied().enumerate().rev() {
        let token = word
            .strip_suffix("am")
            .or_else(|| word.strip_suffix("pm"))
            .unwrap_or(word);
        let explicit = word != token;
        let (h, m) = token
            .split_once(['.', ':'])
            .map_or((token, None), |(h, m)| (h, Some(m)));
        let Ok(mut hour) = h.parse::<u32>() else {
            continue;
        };
        if m.is_none()
            && !explicit
            && !tokens
                .get(index + 1)
                .is_some_and(|v| matches!(*v, "am" | "pm"))
            && (index == 0 || !matches!(tokens[index - 1], "at" | "jam" | "pukul" | "ke" | "to"))
        {
            continue;
        }
        let minute = m.unwrap_or("0").parse::<u32>().unwrap_or(99);
        if hour > 23 || minute > 59 || m.is_some_and(|m| m.len() != 2) {
            return Err(t("Invalid local time").into());
        }
        if word.ends_with("pm") || pm {
            if hour < 12 {
                hour += 12;
            }
        } else if word.ends_with("am") || am {
            if hour == 12 {
                hour = 0;
            }
        } else if ask && m.is_none() && !h.starts_with('0') && (1..=12).contains(&hour) {
            return Err(t("Which time do you mean, {0} or {1}?")
                .replace("{0}", &format!("{:02}:00", hour % 12))
                .replace("{1}", &format!("{:02}:00", hour % 12 + 12)));
        }
        return Ok(Some(hour * 60 + minute));
    }
    Ok(None)
}

fn interval(text: &str) -> Result<Option<u32>, String> {
    if contains(text, &["every hour", "hourly", "tiap jam", "setiap jam"]) {
        return Ok(Some(60));
    }
    let words = text.split_whitespace().collect::<Vec<_>>();
    for triple in words.windows(3) {
        if !matches!(triple[0], "every" | "tiap" | "setiap") {
            continue;
        }
        let Ok(n) = triple[1].parse::<u32>() else {
            continue;
        };
        let unit = match triple[2] {
            "menit" | "minute" | "minutes" => 1,
            "jam" | "hour" | "hours" => 60,
            _ => continue,
        };
        return n
            .checked_mul(unit)
            .filter(|m| (1..=10080).contains(m))
            .map(Some)
            .ok_or_else(|| t("Invalid local time").into());
    }
    Ok(None)
}

fn watch_target(job: &mut Job, text: &str, tasks: &[Task]) -> Result<(), String> {
    if contains(
        text,
        &[
            "semua tugas",
            "semua task",
            "all tasks",
            "all deadlines",
            "all due dates",
            "semua tenggat",
        ],
    ) {
        job.task = None;
        job.task_name.clear();
        return Ok(());
    }
    let candidates: Vec<_> = tasks
        .iter()
        .filter(|v| {
            v.deleted_at.is_none()
                && !matches!(v.status.as_str(), "done" | "cancelled")
                && job.project.is_none_or(|p| v.project_id == Some(p))
        })
        .collect();
    let named: Vec<_> = candidates
        .iter()
        .filter(|v| {
            let title = normalize(&v.title);
            contains(
                text,
                &[&title, &format!("#{}", v.id), &format!("tsk-{:03}", v.id)],
            ) || title.split_whitespace().any(|w| {
                w.len() >= 4
                    && !matches!(
                        w,
                        "kirim"
                            | "send"
                            | "buat"
                            | "task"
                            | "tugas"
                            | "date"
                            | "tanggal"
                            | "review"
                            | "cek"
                            | "deadline"
                            | "tenggat"
                            | "check"
                            | "saya"
                            | "pesan"
                            | "draf"
                            | "draft"
                            | "klien"
                    )
                    && contains(text, &[w])
            })
        })
        .collect();
    let selected = match named.as_slice() {
        [v] => Some(**v),
        [] if job.project.is_some() && contains(text, &["proyek", "project", "projek"]) => {
            job.task = None;
            job.task_name.clear();
            return Ok(());
        }
        [] => candidates
            .iter()
            .find(|v| Some(v.id) == job.task.or(job.reference))
            .copied(),
        _ => None,
    };
    let task = selected.ok_or_else(|| t("Which task or project should I monitor?").to_owned())?;
    job.task = Some(task.id);
    job.task_name = task.title.clone();
    Ok(())
}

pub fn parse(
    words: &str,
    bot: i64,
    projects: &[Project],
    tasks: &[Task],
    previous: Option<&Job>,
) -> Option<Result<Job, String>> {
    parse_at(words, bot, projects, tasks, previous, Local::now())
}

pub(super) fn parse_at(
    words: &str,
    bot: i64,
    projects: &[Project],
    tasks: &[Task],
    previous: Option<&Job>,
    now: DateTime<Local>,
) -> Option<Result<Job, String>> {
    let previous = previous.filter(|j| j.bot == bot && j.web_url().is_none());
    let text = normalize(words);
    let has = |p: &[&str]| contains(&text, p);
    if [
        "buat tugas ",
        "buatkan tugas ",
        "tambah tugas ",
        "buat task ",
        "create a task ",
        "create task ",
        "add task ",
        "add a task ",
        "/task ",
        "jadwalkan tugas ",
        "schedule task ",
        "pecah tugas ",
        "split task ",
    ]
    .iter()
    .any(|prefix| text.starts_with(prefix))
    {
        return None;
    }
    if has(&[
        "web",
        "situs",
        "website",
        "email",
        "rapat",
        "meeting",
        "notes",
        "catatan",
        "file",
        "dokumen",
        "document",
        "stop",
        "jeda",
        "pause",
        "batalkan",
        "cancel",
        "cari keputusan",
        "search",
        "cari di",
        "bot baru",
        "buat bot",
        "create bot",
    ]) {
        return None;
    }
    let tomorrow = has(&["besok", "tomorrow"]);
    let first = has(&[
        "mulai kerja",
        "first open",
        "open vestra",
        "buka vestra",
        "membuka vestra",
        "start work",
    ]);
    let recurring = has(&[
        "tiap",
        "setiap",
        "seterusnya",
        "every",
        "each",
        "daily",
        "hourly",
        "weekdays",
        "rutin",
        "ulangi",
        "repeat",
        "harian",
        "tiap kali",
    ]);
    let deadline = has(&[
        "tenggat",
        "deadline",
        "deadlines",
        "due dates",
        "due date",
        "tanggal",
        "date",
        "jatuh tempo",
    ]);
    let monitoring = deadline
        && has(&[
            "pantau",
            "monitor",
            "awasi",
            "if",
            "when the deadline changes",
            "kalau",
            "jika",
            "watch",
            "kabarin",
            "beri tahu",
            "alert",
            "notify",
            "berubah",
            "mundur",
            "changes",
            "postponed",
            "moves later",
        ]);
    let priority = has(&[
        "prioritas",
        "prioritasnya",
        "priorities",
        "priority",
        "terpenting",
        "paling penting",
        "most important",
        "mulai dari mana",
        "where should i start",
        "what should i do first",
        "what should i start",
        "what should i work on",
        "apa yang perlu aku kerjakan",
        "apa yang harus aku kerjakan",
        "what to do first",
        "top three",
        "top 3",
    ]);
    let overdue = has(&["telat", "terlambat", "overdue", "late", "lewat tenggat"]);
    let tasks_asked = has(&[
        "tugas",
        "task",
        "tasks",
        "daily review",
        "tinjauan harian",
        "jatuh tempo",
        "due today",
        "due tomorrow",
    ]);
    let report = has(&[
        "ringkas",
        "ringkasan",
        "laporan",
        "summary",
        "report",
        "review",
        "siapin",
        "siapkan",
        "show",
        "list",
        "tampilkan",
        "cek",
        "periksa",
        "check",
        "ada",
        "what",
        "apa",
        "lihat",
        "pilih",
        "apa saja",
        "give me",
        "apa yang",
        "kapan",
        "deadline",
        "tenggat",
    ]);
    let adjusting = previous.is_some()
        && (recurring
            || first
            || has(&[
                "geser",
                "ganti",
                "ubah",
                "pindah",
                "reschedule",
                "move",
                "change",
                "shift",
                "instead",
                "hari kerja",
                "weekday",
                "hanya",
                "saja",
                "aja",
                "seperti tadi",
                "kayak tadi",
                "like before",
                "same as before",
                "like last time",
                "only",
            ])
            || text.chars().next().is_some_and(|c| c.is_ascii_digit()));
    let once_like_before = !recurring
        && !first
        && has(&[
            "seperti tadi",
            "kayak tadi",
            "like before",
            "like last time",
            "same as before",
        ]);
    let routine = !once_like_before
        && (recurring
            || first
            || (adjusting
                && (previous.is_some_and(|job| !job.immediate())
                    || has(&["hari kerja", "weekday", "jam", "pukul", "at"])
                    || weekday(&text).is_some())));
    let later = tomorrow
        && has(&[
            "tolong cek",
            "tolong periksa",
            "please check",
            "remind me",
            "ingatkan",
            "check which",
            "check for",
            "please review",
            "please tell me",
        ]);
    if !(monitoring
        || adjusting
        || priority
        || overdue
        || (tasks_asked && (routine || report || tomorrow))
        || (routine && (report || has(&["tiga poin", "three points", "briefing"]))))
    {
        return None;
    }
    Some((|| {
        let mut job = if adjusting || monitoring {
            previous.cloned().unwrap_or_else(|| Job::new(bot, words))
        } else {
            Job::new(bot, words)
        };
        job.request = words.to_owned();
        job.english |= has(&[
            "in english",
            "use english",
            "bahasa inggris",
            "pakai inggris",
        ]);
        if once_like_before {
            job.id = 0;
            job.trigger = Trigger::Now;
            job.last = None;
            job.original = job.request.clone();
        }
        if monitoring && !job.monitoring() {
            job.id = 0;
            job.enabled = true;
            job.last = None;
            job.original = job.request.clone();
            job.filter.clear();
        }
        if let Some(p) = project(&text, projects)? {
            if job.project != Some(p.id) {
                job.task = None;
                job.reference = None;
                job.task_name.clear();
            }
            job.restrict(p);
        }
        if monitoring || (adjusting && job.monitoring() && !recurring) {
            watch_target(&mut job, &text, tasks)?;
            let postponed = has(&[
                "mundur",
                "diundur",
                "ditunda",
                "postponed",
                "postpone",
                "delayed",
                "moves later",
                "pushed back",
                "slips",
                "gets later",
            ]);
            job.trigger = Trigger::Watch(
                postponed
                    || (job.trigger == Trigger::Watch(true) && !has(&["semua", "all", "any"])),
            );
            job.output = Output::Brief;
            job.draft = has(&[
                "draf", "draft", "pesan", "message", "balasan", "response", "reply",
            ]) || job.draft;
            return Ok(job);
        }
        let minute = clock(&text, routine || later)?;
        for (zone, offset) in [("wib", 420), ("wita", 480), ("wit", 540), ("utc", 0)] {
            if has(&[zone]) {
                job.zone = Some(offset);
            }
        }
        let day = job.local(now).date() + Duration::days(i64::from(tomorrow));
        if has(&["invoice", "invoices"]) {
            job.filter = "invoice".into();
        }
        if overdue {
            job.output = Output::Overdue;
        } else if priority || has(&["tiga poin", "three points"]) {
            job.output = Output::Priorities;
        } else if !routine
            && (tomorrow || minute.is_some() || has(&["due today", "jatuh tempo hari ini"]))
        {
            job.output = Output::Due(day.to_string(), minute);
        } else if !adjusting && (tasks_asked || report) {
            job.output = Output::Brief;
        }
        if later && !recurring {
            job.trigger = Trigger::Once(
                day.to_string(),
                minute.ok_or_else(|| t("What time should I check?").to_owned())?,
            );
        } else if routine {
            if let Some(minutes) = interval(&text)? {
                job.trigger = Trigger::Interval(minutes);
            } else {
                let (old_days, old_time) = match job.trigger {
                    Trigger::Regular(days, minute) => (days, minute),
                    _ => (DAILY, None),
                };
                let days = if has(&["hari kerja", "weekday", "weekdays", "workdays", "workday"]) {
                    WEEKDAYS
                } else if has(&["setiap hari", "tiap hari", "every day", "daily"]) {
                    DAILY
                } else {
                    weekday(&text).unwrap_or(old_days)
                };
                let time = if first { None } else { minute.or(old_time) };
                job.trigger = Trigger::Regular(days, time);
            }
            job.plan_start(now, tomorrow);
        }
        Ok(job)
    })())
}

impl Fleet {
    pub fn pause_match(&self, words: &str, bot: i64) -> Option<Result<i64, String>> {
        let text = normalize(words);
        if !contains(&text, &["stop", "pause", "jeda", "hentikan", "berhenti"]) {
            return None;
        }
        let monitor = contains(
            &text,
            &[
                "pantau",
                "pemantauan",
                "monitor",
                "monitoring",
                "tenggat",
                "deadline",
            ],
        );
        let report = contains(
            &text,
            &["laporan", "ringkasan", "report", "summary", "prioritas"],
        );
        let day = weekday(&text);
        if !monitor && !report && day.is_none() {
            return None;
        }
        let result: Vec<_> = self
            .jobs
            .iter()
            .filter(|j| j.bot == bot && j.enabled)
            .filter(|j| !monitor || j.monitoring())
            .filter(|j| !report || !j.monitoring())
            .filter(|j| day.is_none_or(|day| matches!(j.trigger,Trigger::Regular(d,_) if day==d)))
            .filter(|j| {
                !contains(&text, &["project", "proyek"])
                    || (!j.project_name.is_empty()
                        && contains(&text, &[&normalize(&j.project_name)]))
            })
            .collect();
        Some(match result.as_slice() {
            [job] => Ok(job.id),
            _ => Err(t("Which job should I pause?").to_owned()),
        })
    }
}
