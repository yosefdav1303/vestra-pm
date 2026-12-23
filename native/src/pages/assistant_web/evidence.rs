use super::{CURRENT_WORDS, Issue, mentions, t, word};
use scraper::{ElementRef, Html, Selector};
use url::Url;

struct Passage {
    url: Url,
    title: String,
    quote: String,
    published: Option<String>,
    score: usize,
}

fn visible(element: ElementRef<'_>) -> String {
    element
        .descendants()
        .filter_map(|node| {
            let text = node.value().as_text()?;
            let hidden = node.ancestors().filter_map(ElementRef::wrap).any(|parent| {
                matches!(
                    parent.value().name(),
                    "script"
                        | "style"
                        | "noscript"
                        | "template"
                        | "nav"
                        | "footer"
                        | "form"
                        | "aside"
                ) || parent.attr("hidden").is_some()
                    || parent.attr("aria-hidden") == Some("true")
                    || parent
                        .attr("style")
                        .is_some_and(|style| style.replace(' ', "").contains("display:none"))
            });
            (!hidden).then_some(text.text.as_ref())
        })
        .collect::<Vec<&str>>()
        .join(" ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
}

fn subjects(question: &str) -> Vec<&str> {
    words(question)
        .filter(|w| {
            !matches!(
                *w,
                "dan"
                    | "and"
                    | "di"
                    | "yang"
                    | "untuk"
                    | "dari"
                    | "ke"
                    | "sampai"
                    | "pada"
                    | "berapa"
                    | "apa"
                    | "kapan"
                    | "bagaimana"
                    | "apakah"
                    | "masih"
                    | "cari"
                    | "cek"
                    | "terbaru"
                    | "terkini"
                    | "hari"
                    | "ini"
                    | "saat"
                    | "sekarang"
                    | "bandingkan"
                    | "dengan"
                    | "atau"
                    | "berikut"
                    | "resmi"
                    | "soal"
                    | "tentang"
                    | "the"
                    | "of"
                    | "in"
                    | "is"
                    | "on"
                    | "at"
                    | "to"
                    | "by"
                    | "a"
                    | "an"
                    | "how"
                    | "when"
                    | "what"
                    | "latest"
                    | "current"
                    | "official"
                    | "today"
                    | "now"
                    | "compare"
                    | "with"
                    | "versus"
                    | "vs"
                    | "for"
                    | "this"
                    | "that"
                    | "search"
                    | "web"
                    | "online"
                    | "check"
                    | "about"
                    | "please"
                    | "through"
                    | "from"
                    | "batas"
                    | "tanggal"
                    | "diperpanjang"
                    | "extended"
                    | "acara"
                    | "event"
                    | "may"
                    | "mei"
            ) && w.chars().any(char::is_alphabetic)
        })
        .collect()
}

fn score(terms: &[&str], title: &str, quote: &str, year: &str, question: &str) -> usize {
    let text = quote.to_lowercase();
    if !year.is_empty() && !word(&text, year) {
        return 0;
    }
    if terms.is_empty() || quote.len() < 12 || quote.contains("](") || quote.contains("://") {
        return 0;
    }
    let count = terms.iter().filter(|term| word(&text, term)).count();
    if count == 0
        || !terms
            .iter()
            .all(|term| word(&text, term) || word(title, term))
    {
        return 0;
    }
    if mentions(
        question,
        &[
            "pendaftaran",
            "registration",
            "deadline",
            "harga",
            "price",
            "versi",
            "version",
            "tarif",
            "rate",
        ],
    ) && !quote.chars().any(|c| c.is_ascii_digit())
    {
        return 0;
    }
    count * 10 + usize::from(quote.chars().any(|c| c.is_ascii_digit()))
}

pub(super) struct Page {
    title: String,
    published: Option<String>,
    pub(super) quotes: Vec<String>,
}

impl Page {
    pub(super) fn citation(&self, url: &Url, quote: &str) -> String {
        cite(
            &Passage {
                url: url.clone(),
                title: self.title.clone(),
                quote: quote.to_owned(),
                published: self.published.clone(),
                score: 0,
            },
            false,
        )
    }
}

pub(super) fn page(html: &str) -> Result<Page, Issue> {
    let document = Html::parse_document(html);
    let select = |selector| Selector::parse(selector).unwrap();
    let title = document
        .select(&select("title, h1"))
        .map(visible)
        .find(|s| !s.is_empty())
        .unwrap_or_default();
    let published = document.select(&select("meta[property='article:published_time'], meta[name='date'], meta[itemprop='datePublished']"))
        .filter_map(|e| e.attr("content")).filter_map(|value| value.get(..10))
        .find(|s| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").is_ok()).map(str::to_owned);
    let mut quotes = Vec::new();
    let mut restricted = false;
    let nested = select("p, li, tr, dd, blockquote, div");
    for element in document.select(&nested).take(2500) {
        if element.value().name() == "div" && element.select(&nested).next().is_some() {
            continue;
        }
        let text = visible(element);
        if text.is_empty() {
            continue;
        }
        if mentions(
            &text.to_lowercase(),
            &[
                "sign in to continue",
                "log in to continue",
                "subscribe to read",
                "masuk untuk melanjutkan",
                "verify you are human",
            ],
        ) {
            restricted = true;
            continue;
        }
        for chunk in text.split(". ") {
            if chunk.len() <= 500 {
                quotes.push(chunk.to_owned());
            }
        }
    }
    if restricted
        || mentions(
            &title.to_lowercase(),
            &[
                "captcha",
                "access denied",
                "just a moment",
                "sign in to continue",
            ],
        )
    {
        return Err(Issue::Locked);
    }
    Ok(Page {
        title,
        published,
        quotes,
    })
}

fn extract(url: &Url, html: &str, query: &str, years: &[&str]) -> Result<Vec<Passage>, Issue> {
    let Page {
        title,
        published,
        quotes,
    } = page(html)?;
    let subject = subjects(query);
    let lower_title = format!(
        "{} {}",
        title.to_lowercase(),
        url.domain().unwrap_or_default()
    );
    let mut selected = Vec::new();
    for period in years {
        let best = quotes
            .iter()
            .map(|s| (score(&subject, &lower_title, s, period, query), s))
            .filter(|(value, _)| *value > 0)
            .max_by_key(|(value, _)| *value);
        if let Some((score, quote)) = best {
            let publisher = url.domain().is_some_and(|host| {
                subject
                    .iter()
                    .any(|term| term.len() >= 3 && host.split('.').any(|part| part == *term))
            });
            selected.push(Passage {
                url: url.clone(),
                title: title.clone(),
                quote: quote.clone(),
                published: published.clone(),
                score: score + usize::from(publisher) * 100,
            })
        }
    }
    if selected.is_empty() {
        return Err(Issue::Irrelevant);
    }
    Ok(selected)
}

fn markdown_text(text: &str) -> String {
    let mut escaped = String::new();
    for c in text.chars() {
        if matches!(c, '[' | ']' | '*' | '_' | '<' | '>' | '\\' | '\u{60}' | '|') {
            escaped.push('\\');
        }
        escaped.push(c);
    }
    escaped
}

pub(super) fn link(url: &Url, title: &str, plain: bool) -> String {
    let host = url.domain().unwrap_or_default();
    let name = markdown_text(&title.chars().take(100).collect::<String>());
    let label = if name.is_empty() {
        host.to_owned()
    } else {
        format!("{name} · {host}")
    };
    if plain {
        return format!("{label}\n{url}");
    }
    let dest = url.as_str().replace('(', "%28").replace(')', "%29");
    format!("[{label}]({dest})")
}

fn cite(passage: &Passage, plain: bool) -> String {
    let mut url = passage.url.clone();
    if !plain {
        let encoded = url::form_urlencoded::byte_serialize(passage.quote.as_bytes())
            .collect::<String>()
            .replace('+', "%20")
            .replace('-', "%2D");
        url.set_fragment(Some(&format!(":~:text={encoded}")));
    }
    let source = link(&url, &passage.title, plain);
    let date = passage
        .published
        .as_ref()
        .map(|d| format!(" · {} {d}", t("Published")))
        .unwrap_or_default();
    let quote = if plain {
        passage.quote.clone()
    } else {
        markdown_text(&passage.quote)
    };
    format!("“{quote}”  \n{source}{date}")
}

fn normal(text: &str) -> String {
    words(&text.to_lowercase()).collect::<Vec<_>>().join(" ")
}

fn differs(left: &str, right: &str) -> bool {
    let a = normal(left);
    let b = normal(right);
    let numbers = |text: &str| {
        words(text)
            .filter(|w| w.chars().all(|c| c.is_numeric()))
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    let one = numbers(&a);
    let two = numbers(&b);
    !one.is_empty()
        && !two.is_empty()
        && one != two
        && words(&a)
            .filter(|w| w.chars().any(char::is_alphabetic) && word(&b, w))
            .count()
            >= 2
}

pub(super) fn report(
    terms: &str,
    sources: Vec<Url>,
    read: &impl Fn(Url) -> Result<(Url, String), Issue>,
    plain: bool,
) -> Result<String, Issue> {
    let question = terms.to_lowercase();
    let mut periods = words(&question)
        .filter(|w| w.parse::<u16>().is_ok_and(|y| (1900..=2100).contains(&y)))
        .collect::<Vec<_>>();
    periods.dedup();
    if periods.is_empty() {
        periods.push("");
    }
    let mut found = Vec::new();
    let mut failure = None;
    for source in sources {
        match read(source).and_then(|(url, body)| extract(&url, &body, &question, &periods)) {
            Ok(passages) => found.extend(passages),
            Err(Issue::Cancelled) => return Err(Issue::Cancelled),
            Err(issue) => failure = Some(issue),
        }
    }
    if found.is_empty() {
        return Err(failure.unwrap_or(Issue::Irrelevant));
    }
    found.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| b.published.cmp(&a.published))
    });
    let mut output = Vec::new();
    for year in &periods {
        let mut used: Vec<&Passage> = Vec::new();
        for passage in &found {
            if !year.is_empty() && !word(&passage.quote, year) {
                continue;
            }
            if used.iter().any(|prior| {
                prior.url.domain() == passage.url.domain()
                    || normal(&prior.quote) == normal(&passage.quote)
            }) {
                continue;
            }
            used.push(passage);
            if used.len() == 3 {
                break;
            }
        }
        if used.is_empty() {
            output.push(format!("{year} · {}", t("Could not verify")));
            continue;
        }
        let conflict = used
            .iter()
            .any(|a| used.iter().any(|b| differs(&a.quote, &b.quote)));
        output.extend(used.iter().map(|p| cite(p, plain)));
        if conflict {
            output.push(
                t("The sources disagree. I could not confirm which value applies.").to_owned(),
            );
        } else if used.len() == 1
            && mentions(
                &question,
                &[
                    "benar", "hoaks", "hoax", "verify", "true", "claim", "berita", "news",
                ],
            )
        {
            output.push(t("I could not find independent confirmation.").to_owned());
        }
    }
    if mentions(&question, CURRENT_WORDS) {
        output.push(t("I could not confirm a current value.").to_owned());
    }
    if found.len() == 1
        && let Some(problem @ (Issue::Offline | Issue::Locked | Issue::Unreadable)) = failure
    {
        output.push(problem.message().to_owned());
    }
    Ok(output.join("\n\n"))
}
