//! What can go wrong with a provider, in one plain sentence each. The sentences are the
//! English sources for `t()`.

use crate::i18n::t;

pub const NO_NODE: &str = "This needs Node.js. Install it, then press Connect again.";
pub const OFFLINE: &str =
    "There is no internet connection. Check it, then press Connect to continue.";
pub const INCOMPLETE: &str = "The download did not finish. Press Connect to try again.";
pub const NO_SPACE: &str = "This computer is out of space. Free up about 1 GB, then press Connect.";
pub const LOGIN_CANCELLED: &str = "Sign-in was cancelled. Press Connect to try again.";
pub const LOGIN_LATE: &str = "Sign-in took too long. Press Connect to try again.";
pub const LOGIN_UNFINISHED: &str = "Sign-in did not finish. Press Connect to try again.";
pub const REGISTRY: &str =
    "Could not check for new models. Check the internet connection, then try again.";
pub const KEPT: &str = "The newer version did not work, so the current one stays in use.";
pub const BUSY: &str = "Another download is still running. Try again in a moment.";
pub const SLOW: &str = "The provider took too long to respond. Try again in a moment.";
pub const UNKNOWN: &str = "Something went wrong. Press Connect to try again.";
/// The user's own Cancel. Cards show nothing for it.
pub const CANCELLED: &str = "Cancelled";
/// The agent process ended before it answered.
pub const STOPPED: &str = "The AI agent stopped unexpectedly";
pub const LATE: &str = "The AI agent took too long to answer";
pub const MISSING: &str = "Install this provider first";

/// The model has no room for another request right now. Asking again later helps.
pub const FULL: &str = "The AI is full right now and did not answer. Your message and its files are kept, so you can try again in a moment.";

const KNOWN: [&str; 12] = [
    NO_NODE,
    OFFLINE,
    INCOMPLETE,
    NO_SPACE,
    LOGIN_CANCELLED,
    LOGIN_LATE,
    LOGIN_UNFINISHED,
    REGISTRY,
    KEPT,
    BUSY,
    SLOW,
    UNKNOWN,
];

fn has(words: &str, any: &[&str]) -> bool {
    any.iter().any(|part| words.contains(part))
}

/// The connection broke, as Node, npm, Rust and Windows word it.
pub fn offline(raw: &str) -> bool {
    has(
        &raw.to_lowercase(),
        &[
            "enotfound",
            "eai_again",
            "econnrefused",
            "econnreset",
            "enetunreach",
            "ehostunreach",
            "etimedout",
            "err_socket_timeout",
            "network error",
            "network request",
            "dns failed",
            "fetch failed",
            "failed to lookup address",
            "connection failed",
            "error sending request",
        ],
    )
}

/// The provider turned the request away because too many others are asking. An account that ran
/// out of credit says something alike, but waiting does not help there.
pub fn full(raw: &str) -> bool {
    let low = raw.to_lowercase();
    let spent = ["quota", "billing", "credit", "usage limit", "insufficient", "balance"];
    !has(&low, &spent)
        && has(
            &low,
            &[
                "at capacity", "over capacity", "overloaded", "too busy", "is busy", "high demand", "too many requests",
                "rate limit", "http 429", "http 503", "http 529", "error 429", "error 503", "error 529", "error: 429",
                "error: 503", "error: 529",
            ],
        )
}

/// Whether this is the sentence about a full model. An answer speaks the language of its
/// question, which need not be the one of the window.
pub fn says_full(words: &str) -> bool {
    [true, false].into_iter().any(|indonesian| crate::i18n::speaking(Some(indonesian), || t(FULL) == words))
}

/// Whether the words an agent sent as its answer are the error of its provider. Only a short
/// text that opens like one counts, so an answer about errors stays an answer.
pub fn posing(answer: &str) -> bool {
    let low = answer.trim().to_lowercase();
    let opens = |any: &[&str]| any.iter().any(|part| low.starts_with(part));
    low.len() <= 600
        && (opens(&["api error:", "{\"error\":", "{\"type\":\"error\"", "selected model is at capacity"])
            || full(&low)
                && low.len() <= 300
                && opens(&["error:", "error 4", "error 5", "the model is", "this model is", "model is", "upstream"]))
}

/// Another program, such as a virus scanner, had a file open at that moment.
pub fn in_use(raw: &str) -> bool {
    has(raw, &["EBUSY", "EPERM", "ENOTEMPTY"])
}

/// One sentence for the reader, and what the program said when nothing better is known.
pub fn plain(raw: &str) -> (&'static str, Option<String>) {
    if let Some(known) = KNOWN.iter().find(|known| **known == raw) {
        return (known, None);
    }
    let low = raw.to_lowercase();
    let sentence = if low.contains("enospc") || low.contains("os error 112") {
        NO_SPACE
    } else if offline(raw) {
        OFFLINE
    } else if raw == MISSING || low.contains("missing optional dependency") {
        INCOMPLETE
    } else if raw == LATE {
        SLOW
    } else {
        return (UNKNOWN, detail(raw));
    };
    (sentence, None)
}

/// The first readable lines of an unknown error, without the program's own trace.
pub fn detail(raw: &str) -> Option<String> {
    let kept: Vec<&str> = raw
        .lines()
        .map(str::trim)
        .filter(|line| {
            !line.is_empty()
                && !line.starts_with("at ")
                && !line.starts_with("node:")
                && !line.starts_with("file:")
                && !line.starts_with("Node.js v")
                && !line.contains("A complete log of this run")
                && !line.chars().all(|c| matches!(c, '^' | '~' | '{' | '}'))
        })
        .take(3)
        .collect();
    let words: String = kept.join("\n").chars().take(300).collect();
    (!words.is_empty() && words != "Internal error").then_some(words)
}

/// The same failures inside a chat, where there is no Connect button to press.
pub fn in_chat(raw: &str) -> String {
    let fixed = "The AI connection needs attention. Open Settings, AI provider and press Connect.";
    match raw {
        super::SIGN_IN_FIRST => return t(raw).to_owned(),
        MISSING | STOPPED | INCOMPLETE => return t(fixed).to_owned(),
        LATE => return t(SLOW).to_owned(),
        _ => {}
    }
    if offline(raw) {
        return t("There is no internet connection. Check it, then send again.").to_owned();
    }
    if raw.to_lowercase().contains("missing optional dependency") {
        return t(fixed).to_owned();
    }
    // Providers explain limits and outages in their own words, which are worth reading.
    detail(raw).map_or_else(
        || t("The provider could not answer. Send again in a moment.").to_owned(),
        |words| t(&words).to_owned(),
    )
}

pub fn gone(model: &str) -> String {
    t("The model {0} is no longer offered. Choose another model.").replace("{0}", model)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_model_is_told_from_an_empty_account_and_from_an_answer() {
        for words in [
            "Selected model is at capacity. Please try a different model.",
            "Overloaded",
            "Service is too busy. (HTTP 503)",
            "Rate limit reached for requests (HTTP 429)",
            "Provider returned HTTP 529",
        ] {
            assert!(full(words), "{words}");
        }
        for words in ["Insufficient Balance (HTTP 429)", "You exceeded your current quota", "Usage limit reached", "Invalid API key"] {
            assert!(!full(words), "{words}");
        }
        for words in ["API Error: 529 Overloaded", "{\"error\":{\"message\":\"busy\"}}", "Error: the server is busy"] {
            assert!(posing(words), "{words}");
        }
        for words in [
            "HTTP 429 berarti terlalu banyak permintaan.",
            "Selected colours suit the logo.",
            "Kalimat itu berarti \u{201c}the model is overloaded\u{201d}.",
            "The model is a small train set.",
        ] {
            assert!(!posing(words), "{words}");
        }
    }
}
