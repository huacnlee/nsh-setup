// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! `FormatDateTime`.

/// A date and a time of day.
#[derive(Clone, Copy, Debug, Default)]
#[allow(missing_docs, reason = "each field is the part of its name")]
pub struct Moment {
    pub year: u16,
    pub month: u16,
    pub day: u16,
    /// 0 is Sunday.
    pub day_of_week: u16,
    pub hour: u16,
    pub minute: u16,
    pub second: u16,
    pub millisecond: u16,
}

/// How dates are written in the user's country.
#[derive(Clone, Debug)]
pub struct DateStyle {
    /// What `/` stands for.
    pub date_separator: String,
    /// What `:` stands for.
    pub time_separator: String,
    /// The format `ddddd`.
    pub short_date: String,
    /// The format `dddddd`.
    pub long_date: String,
    /// The format `t`.
    pub short_time: String,
    /// The format `tt`.
    pub long_time: String,
    /// The text for the morning.
    pub am: String,
    /// The text for the afternoon.
    pub pm: String,
    /// The short names of the months.
    pub short_months: Vec<String>,
    /// The names of the months.
    pub long_months: Vec<String>,
    /// The short names of the days, from Sunday.
    pub short_days: Vec<String>,
    /// The names of the days, from Sunday.
    pub long_days: Vec<String>,
}

fn name(names: &[String], index: u16) -> &str {
    names.get(usize::from(index)).map_or("", String::as_str)
}

fn starts_with_ignore_case(text: &str, start: &str) -> bool {
    text.get(..start.len())
        .is_some_and(|text| text.eq_ignore_ascii_case(start))
}

/// Whether an `am/pm` comes later, so that hours count to 12.
fn has_12_hours(mut format: &str) -> bool {
    while let Some(first) = format.chars().next() {
        match first {
            'a' | 'A' => {
                if ["a/p", "am/pm", "ampm"]
                    .iter()
                    .any(|mark| starts_with_ignore_case(format, mark))
                {
                    return true;
                }
                format = &format[1..];
            }
            'h' | 'H' => return false,
            '\'' | '"' => {
                let rest = &format[1..];
                format = rest.find(first).map_or("", |end| &rest[end + 1..]);
            }
            other => format = &format[other.len_utf8()..],
        }
    }
    false
}

fn append(out: &mut String, format: &str, time: &Moment, style: &DateStyle, depth: u32) {
    // The formats of a country could contain themselves.
    if depth > 2 {
        return;
    }
    let mut rest = format;
    let mut last = ' ';
    while let Some(first) = rest.chars().next() {
        let token = first.to_ascii_uppercase();
        if first == '\'' || first == '"' {
            let text = &rest[1..];
            let end = text.find(first);
            out.push_str(&text[..end.unwrap_or(text.len())]);
            rest = end.map_or("", |end| &text[end + 1..]);
            last = first;
            continue;
        }
        if first == '/' || first == ':' {
            out.push_str(match first {
                '/' => &style.date_separator,
                _ => &style.time_separator,
            });
            rest = &rest[1..];
            continue;
        }
        if !token.is_ascii_uppercase() {
            out.push(first);
            rest = &rest[first.len_utf8()..];
            continue;
        }
        let count = rest
            .bytes()
            .take_while(|byte| byte.to_ascii_uppercase() == token as u8)
            .count();
        let after = &rest[count..];
        let number = |out: &mut String, value: u16, most: usize| {
            out.push_str(&format!("{value:0width$}", width = count.min(most)));
        };
        match token {
            'Y' if count <= 2 => out.push_str(&format!("{:02}", time.year % 100)),
            'Y' => out.push_str(&format!("{:04}", time.year)),
            // After an hour it is the minute.
            'M' if last == 'H' => number(out, time.minute, 2),
            'M' => match count {
                1 | 2 => number(out, time.month, 2),
                3 => out.push_str(name(&style.short_months, time.month.wrapping_sub(1))),
                _ => out.push_str(name(&style.long_months, time.month.wrapping_sub(1))),
            },
            'D' => match count {
                1 | 2 => number(out, time.day, 2),
                3 => out.push_str(name(&style.short_days, time.day_of_week)),
                4 => out.push_str(name(&style.long_days, time.day_of_week)),
                5 => append(out, &style.short_date, time, style, depth + 1),
                _ => append(out, &style.long_date, time, style, depth + 1),
            },
            'H' => {
                let hour = match (has_12_hours(after), time.hour) {
                    (true, 0) => 12,
                    (true, 13..) => time.hour - 12,
                    (_, hour) => hour,
                };
                number(out, hour, 2);
            }
            'N' => number(out, time.minute, 2),
            'S' => number(out, time.second, 2),
            'Z' => number(out, time.millisecond, 3),
            'T' if count == 1 => append(out, &style.short_time, time, style, depth + 1),
            'T' => append(out, &style.long_time, time, style, depth + 1),
            'A' => {
                let is_pm = time.hour >= 12;
                if starts_with_ignore_case(rest, "am/pm") {
                    out.push_str(&rest[if is_pm { 3..5 } else { 0..2 }]);
                    rest = &rest[5..];
                } else if starts_with_ignore_case(rest, "a/p") {
                    out.push_str(&rest[if is_pm { 2..3 } else { 0..1 }]);
                    rest = &rest[3..];
                } else if starts_with_ignore_case(rest, "ampm") {
                    out.push_str(if is_pm { &style.pm } else { &style.am });
                    rest = &rest[4..];
                } else if starts_with_ignore_case(rest, "aaaa") {
                    out.push_str(name(&style.long_days, time.day_of_week));
                    rest = &rest[4..];
                } else if starts_with_ignore_case(rest, "aaa") {
                    out.push_str(name(&style.short_days, time.day_of_week));
                    rest = &rest[3..];
                } else {
                    out.push(first);
                    rest = &rest[1..];
                }
                last = token;
                continue;
            }
            'C' => {
                append(out, &style.short_date, time, style, depth + 1);
                if (time.hour, time.minute, time.second, time.millisecond) != (0, 0, 0, 0) {
                    out.push(' ');
                    append(out, &style.long_time, time, style, depth + 1);
                }
            }
            // Eras only exist in formats for East Asia, and there are no names for them.
            'G' => {}
            'E' => number(out, time.year, 4),
            _ => out.push_str(&rest[..count]),
        }
        rest = after;
        last = token;
    }
}

/// Writes a time in a format of Delphi. An empty format means `C`.
pub fn format(format: &str, time: &Moment, style: &DateStyle) -> String {
    let mut out = String::new();
    append(
        &mut out,
        if format.is_empty() { "C" } else { format },
        time,
        style,
        0,
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats() {
        let names = |text: &str| text.split(' ').map(str::to_owned).collect::<Vec<_>>();
        let style = DateStyle {
            date_separator: "-".to_owned(),
            time_separator: ":".to_owned(),
            short_date: "dd/mm/yyyy".to_owned(),
            long_date: "d mmmm yyyy".to_owned(),
            short_time: "hh:mm".to_owned(),
            long_time: "hh:mm:ss".to_owned(),
            am: "vorm.".to_owned(),
            pm: "nachm.".to_owned(),
            short_months: names("Jan Feb"),
            long_months: names("January February"),
            short_days: names("Sun Mon"),
            long_days: names("Sunday Monday"),
        };
        let time = Moment {
            year: 2026,
            month: 2,
            day: 3,
            day_of_week: 1,
            hour: 14,
            minute: 5,
            second: 9,
            millisecond: 7,
        };
        for (text, expected) in [
            ("yyyy/mm/dd hh:nn:ss.zzz", "2026-02-03 14:05:09.007"),
            ("h:mm am/pm", "2:05 pm"),
            ("h a/p", "2 p"),
            ("hh ampm", "02 nachm."),
            ("ddd d mmm yy", "Mon 3 Feb 26"),
            ("dddd mmmm", "Monday February"),
            ("'at' \"h\" h", "at h 14"),
            ("dddddd tt", "3 February 2026 14:05:09"),
            ("", "03-02-2026 14:05:09"),
            ("m n s z", "2 5 9 7"),
        ] {
            assert_eq!(format(text, &time, &style), expected, "{text}");
        }
    }
}
