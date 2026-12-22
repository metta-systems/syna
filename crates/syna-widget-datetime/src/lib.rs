//! A bounded ISO date/time picker built from keyed Syna buttons and labels.
use {
    chrono::{DateTime, NaiveDate, NaiveDateTime, NaiveTime, TimeDelta},
    syna_declarative::{
        controls::{button, group, label},
        syntax::{Expr, Node},
    },
};

#[derive(Clone, Copy, Debug)]
pub struct DateTimeInput {
    pub date: bool,
    pub time: bool,
}

impl DateTimeInput {
    fn parse(self, value: &str) -> Option<NaiveDateTime> {
        match (self.date, self.time) {
            (true, true) => DateTime::parse_from_rfc3339(value)
                .map(|timestamp| timestamp.naive_utc())
                .ok()
                .or_else(|| value.parse().ok()),
            (true, false) => Some(value.parse::<NaiveDate>().ok()?.and_time(NaiveTime::MIN)),
            (false, true) => Some(NaiveDate::default().and_time(value.parse::<NaiveTime>().ok()?)),
            _ => None,
        }
    }

    /// The caller connects each enabled step button to the returned ISO value.
    pub fn build(
        self,
        key: &str,
        current: &str,
        min: &str,
        max: &str,
        command: &str,
    ) -> Result<(Node, Vec<(String, String)>), String> {
        let bound = |text: &str| {
            if text.is_empty() {
                Ok(None)
            } else {
                self.parse(text).map(Some).ok_or("invalid date/time bound")
            }
        };
        let lower = bound(min)?;
        let upper = bound(max)?;
        if lower.zip(upper).is_some_and(|(min, max)| min > max) || !(self.date || self.time) {
            return Err("invalid date/time range".into());
        }
        let value = if current.is_empty() {
            let now = DateTime::<chrono::Utc>::from(std::time::SystemTime::now()).naive_utc();
            lower
                .or(upper)
                .unwrap_or_else(|| match (self.date, self.time) {
                    (true, false) => now.date().and_time(NaiveTime::MIN),
                    (false, true) => NaiveDate::default().and_time(now.time()),
                    _ => now,
                })
        } else {
            self.parse(current).ok_or("invalid ISO date/time")?
        };
        let format = match (self.date, self.time) {
            (true, true) => "%Y-%m-%dT%H:%M:%SZ",
            (true, false) => "%Y-%m-%d",
            _ => "%H:%M:%S",
        };
        let mut row = group(key, true, 6.);
        row.children.push(label(
            "current",
            Expr::Text(value.format(format).to_string()),
        ));
        let mut actions = vec![];
        for (enabled, unit, delta) in [
            (self.date, "day", TimeDelta::days(1)),
            (self.time, "hour", TimeDelta::hours(1)),
            (self.time, "minute", TimeDelta::minutes(1)),
        ] {
            if !enabled {
                continue;
            }
            for (sign, change) in [("−", -delta), ("+", delta)] {
                let name = format!("{sign}{unit}");
                let next = value.checked_add_signed(change).filter(|next| {
                    (self.date || next.date() == value.date())
                        && lower.is_none_or(|min| *next >= min)
                        && upper.is_none_or(|max| *next <= max)
                });
                row.children.push(button(
                    &name,
                    Expr::Text(name.clone()),
                    next.is_some(),
                    command,
                ));
                if let Some(next) = next {
                    actions.push((name, next.format(format).to_string()));
                }
            }
        }
        Ok((row, actions))
    }
}

#[test]
fn steps_over_leap_day_and_stops_at_bound() {
    let picker = DateTimeInput {
        date: true,
        time: false,
    };
    let (_, actions) = picker
        .build("date", "2024-02-28", "2024-02-28", "2024-03-01", "change")
        .unwrap();
    assert_eq!(
        actions,
        vec![("+day".to_string(), "2024-02-29".to_string())]
    );
    assert!(
        picker
            .build("date", "2023-02-29", "", "", "change")
            .is_err()
    );
}
