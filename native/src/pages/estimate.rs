//! Bare numbers in the legacy estimate field are Scrum points.
use crate::i18n::t;
use vestra_core::Task;

pub(super) fn points(value: &str) -> Option<f64> {
    value
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite() && *v >= 0.)
}

pub(super) fn minutes(value: &str) -> Option<i64> {
    let value = value.trim().to_lowercase().replace(',', ".");
    let split = value
        .find(|c: char| !c.is_ascii_digit() && c != '.')
        .unwrap_or(value.len());
    let unit = value[split..].trim();
    let scale = match unit {
        "h" | "hr" | "hrs" | "hour" | "hours" | "jam" => 60.,
        "" | "m" | "min" | "mins" | "minute" | "minutes" | "mnt" | "menit" => 1.,
        _ => return None,
    };
    let total = value[..split].parse::<f64>().ok()? * scale;
    (total >= 1. && total <= i32::MAX as f64 && (total.round() - total).abs() < 1e-7)
        .then_some(total.round() as i64)
}

pub(super) fn duration(task: &Task) -> Option<i64> {
    task.duration_minutes.or_else(|| {
        if points(&task.estimate).is_none() {
            minutes(&task.estimate)
        } else {
            None
        }
    })
}

/// Keep unrecognized legacy text and unchanged duration strings on unrelated edits.
pub(super) fn stored_estimate(old: &str, input: &str, duration: Option<i64>) -> String {
    if input.is_empty() && points(old).is_none() && minutes(old).is_none_or(|v| Some(v) == duration)
    {
        old.to_owned()
    } else {
        input.to_owned()
    }
}

pub(super) fn format_minutes(value: i64) -> String {
    if value % 60 == 0 && value > 0 {
        format!(
            "{} {}",
            value / 60,
            if value == 60 { t("hour") } else { t("hours") }
        )
    } else {
        format!("{value} {}", t("min"))
    }
}

pub(super) fn summary(task: &Task) -> String {
    let mut parts = Vec::new();
    if let Some(value) = points(&task.estimate) {
        parts.push(format!(
            "{value} {}",
            if value == 1.0 { t("point") } else { t("points") }
        ));
    } else if !task.estimate.is_empty() && minutes(&task.estimate).is_none() {
        parts.push(task.estimate.clone());
    }
    if let Some(value) = duration(task) {
        parts.push(format_minutes(value));
    }
    parts.join(" · ")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cleared_points_and_legacy_durations_stay_cleared() {
        assert_eq!(stored_estimate("5", "", None), "");
        assert_eq!(stored_estimate("5 hours", "", None), "");
        assert_eq!(stored_estimate("5 hours", "", Some(300)), "5 hours");
        assert_eq!(stored_estimate("XL", "", None), "XL");
        assert_eq!(stored_estimate("5 hours", "3", Some(300)), "3");
    }

    #[test]
    fn units_stay_separate() {
        for (value, want) in [
            ("5 hours", 300),
            ("1,5 jam", 90),
            ("15min", 15),
            ("0.25h", 15),
        ] {
            let task = Task {
                estimate: value.into(),
                ..Default::default()
            };
            assert_eq!(duration(&task), Some(want));
            assert_eq!(points(value), None);
        }
        let mut task = Task {
            estimate: "5".into(),
            ..Default::default()
        };
        assert_eq!(duration(&task), None);
        task.duration_minutes = Some(120);
        assert_eq!(duration(&task), Some(120));
        assert_eq!(points("5"), Some(5.));
        assert_eq!(minutes("-1"), None);
        assert_eq!(points("NaN"), None);
        assert_eq!(
            summary(&Task {
                estimate: "XL".into(),
                ..Default::default()
            }),
            "XL"
        );
    }
}
