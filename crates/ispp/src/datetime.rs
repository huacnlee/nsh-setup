//! Date and time values, and Delphi's `FormatDateTime`.

/// A local date and time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DateTime {
    /// The year.
    pub year: i32,
    /// The month, 1 to 12.
    pub month: u32,
    /// The day, 1 to 31.
    pub day: u32,
    /// The hour, 0 to 23.
    pub hour: u32,
    /// The minute.
    pub minute: u32,
    /// The second.
    pub second: u32,
    /// The millisecond.
    pub millisecond: u32,
}

impl DateTime {
    /// Number of the day, where January 1 of year 1 is 1 (`DateTimeToTimeStamp(...).Date`).
    pub fn day_number(&self) -> i64 {
        let y = i64::from(self.year) - 1;
        const CUM: [i64; 12] = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];
        let leap = (self.year % 4 == 0 && self.year % 100 != 0) || self.year % 400 == 0;
        let m = self.month.clamp(1, 12) as usize - 1;
        y * 365 + y / 4 - y / 100
            + y / 400
            + CUM[m]
            + i64::from(leap && m > 1)
            + i64::from(self.day)
    }

    /// Milliseconds since midnight.
    pub fn milliseconds(&self) -> i64 {
        i64::from((self.hour * 60 + self.minute) * 60 + self.second) * 1000
            + i64::from(self.millisecond)
    }
}

/// Locale settings for `FormatDateTime`. The default is that of English (United States) on Windows.
#[derive(Clone, Debug)]
#[allow(missing_docs)]
pub struct FormatSettings {
    pub date_separator: char,
    pub time_separator: char,
    pub short_date_format: String,
    pub long_date_format: String,
    pub short_time_format: String,
    pub long_time_format: String,
    pub time_am: String,
    pub time_pm: String,
    pub short_month_names: [String; 12],
    pub long_month_names: [String; 12],
    /// Starts with Sunday.
    pub short_day_names: [String; 7],
    /// Starts with Sunday.
    pub long_day_names: [String; 7],
}

impl Default for FormatSettings {
    fn default() -> Self {
        let months = [
            "January",
            "February",
            "March",
            "April",
            "May",
            "June",
            "July",
            "August",
            "September",
            "October",
            "November",
            "December",
        ];
        let days = [
            "Sunday",
            "Monday",
            "Tuesday",
            "Wednesday",
            "Thursday",
            "Friday",
            "Saturday",
        ];
        FormatSettings {
            date_separator: '/',
            time_separator: ':',
            short_date_format: "M/d/yyyy".into(),
            long_date_format: "dddd, MMMM d, yyyy".into(),
            short_time_format: "h:mm AMPM".into(),
            long_time_format: "h:mm:ss AMPM".into(),
            time_am: "AM".into(),
            time_pm: "PM".into(),
            short_month_names: months.map(|m| m[..3].to_owned()),
            long_month_names: months.map(str::to_owned),
            short_day_names: days.map(|d| d[..3].to_owned()),
            long_day_names: days.map(str::to_owned),
        }
    }
}

pub(crate) fn format_date_time(fmt: &str, dt: &DateTime, fs: &FormatSettings) -> String {
    let mut out = String::new();
    append(&mut out, if fmt.is_empty() { "C" } else { fmt }, dt, fs, 0);
    out
}

fn starts_ci(f: &[char], s: &str) -> bool {
    f.len() >= s.len()
        && f.iter()
            .zip(s.chars())
            .all(|(a, b)| a.eq_ignore_ascii_case(&b))
}

/// Whether an am/pm specifier follows the hour (not within quotes, and only up to the next hour specifier).
fn uses_12_hour(f: &[char]) -> bool {
    let mut quote = None;
    for (i, &c) in f.iter().enumerate() {
        match (quote, c) {
            (Some(q), _) if q == c => quote = None,
            (Some(_), _) => {}
            (None, '\'' | '"') => quote = Some(c),
            (None, 'h' | 'H') => return false,
            (None, 'a' | 'A') => {
                let r = &f[i..];
                if starts_ci(r, "AM/PM") || starts_ci(r, "A/P") || starts_ci(r, "AMPM") {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

fn append(out: &mut String, fmt: &str, dt: &DateTime, fs: &FormatSettings, depth: u32) {
    if depth > 2 {
        return;
    }
    let f: Vec<char> = fmt.chars().collect();
    let num = |out: &mut String, v: i64, w: usize| out.push_str(&format!("{v:0w$}"));
    let weekday = dt.day_number().rem_euclid(7) as usize;
    let month = dt.month.clamp(1, 12) as usize - 1;
    let mut last = ' ';
    let mut i = 0;
    while i < f.len() {
        let c = f[i];
        let mut token = c.to_ascii_uppercase();
        if token.is_ascii_uppercase() {
            if token == 'M' && last == 'H' {
                token = 'N';
            }
            last = token;
        }
        let run = f[i..]
            .iter()
            .take_while(|x| x.eq_ignore_ascii_case(&c))
            .count();
        let two = run.min(2);
        let mut used = run;
        match token {
            'Y' if run <= 2 => num(out, i64::from(dt.year % 100), 2),
            'Y' => num(out, i64::from(dt.year), 4),
            // Era specifiers give nothing in a locale without eras
            'G' | 'E' => {}
            'M' => match run {
                1 | 2 => num(out, dt.month.into(), run),
                3 => out.push_str(&fs.short_month_names[month]),
                _ => out.push_str(&fs.long_month_names[month]),
            },
            'D' => match run {
                1 | 2 => num(out, dt.day.into(), run),
                3 => out.push_str(&fs.short_day_names[weekday]),
                4 => out.push_str(&fs.long_day_names[weekday]),
                5 => append(out, &fs.short_date_format, dt, fs, depth + 1),
                _ => append(out, &fs.long_date_format, dt, fs, depth + 1),
            },
            'H' => {
                let mut h = dt.hour;
                if uses_12_hour(&f[i + run..]) {
                    h = if h.is_multiple_of(12) { 12 } else { h % 12 };
                }
                num(out, h.into(), two);
            }
            'N' => num(out, dt.minute.into(), two),
            'S' => num(out, dt.second.into(), two),
            'T' if run == 1 => append(out, &fs.short_time_format, dt, fs, depth + 1),
            'T' => append(out, &fs.long_time_format, dt, fs, depth + 1),
            'Z' => num(out, dt.millisecond.into(), run.min(3)),
            'A' => {
                let r = &f[i..];
                let pm = dt.hour >= 12;
                if starts_ci(r, "AM/PM") {
                    out.extend(if pm { &r[3..5] } else { &r[..2] });
                    used = 5;
                } else if starts_ci(r, "A/P") {
                    out.push(if pm { r[2] } else { r[0] });
                    used = 3;
                } else if starts_ci(r, "AMPM") {
                    out.push_str(if pm { &fs.time_pm } else { &fs.time_am });
                    used = 4;
                } else if starts_ci(r, "AAAA") {
                    out.push_str(&fs.long_day_names[weekday]);
                    used = 4;
                } else if starts_ci(r, "AAA") {
                    out.push_str(&fs.short_day_names[weekday]);
                    used = 3;
                } else {
                    out.push(c);
                    used = 1;
                }
            }
            'C' => {
                append(out, &fs.short_date_format, dt, fs, depth + 1);
                if (dt.hour, dt.minute, dt.second) != (0, 0, 0) {
                    out.push(' ');
                    append(out, &fs.long_time_format, dt, fs, depth + 1);
                }
            }
            '/' => {
                out.push(fs.date_separator);
                used = 1;
            }
            ':' => {
                out.push(fs.time_separator);
                used = 1;
            }
            '\'' | '"' => {
                let body = &f[i + 1..];
                let n = body.iter().position(|&x| x == c).unwrap_or(body.len());
                out.extend(&body[..n]);
                used = (n + 2).min(f.len() - i);
            }
            _ => {
                out.push(c);
                used = 1;
            }
        }
        i += used;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: DateTime = DateTime {
        year: 2026,
        month: 2,
        day: 7,
        hour: 15,
        minute: 4,
        second: 9,
        millisecond: 56,
    };

    fn f(s: &str) -> String {
        format_date_time(s, &T, &FormatSettings::default())
    }

    #[test]
    fn day_numbers() {
        let d = |year, month, day| {
            DateTime {
                year,
                month,
                day,
                ..T
            }
            .day_number()
        };
        assert_eq!(d(1, 1, 1), 1);
        assert_eq!(d(1899, 12, 30), 693594);
        assert_eq!(d(2024, 3, 1) - d(2024, 2, 28), 2);
        assert_eq!(T.milliseconds(), 54249056);
    }

    #[test]
    fn specifiers() {
        assert_eq!(f("yyyy/mm/dd hh:nn:ss"), "2026/02/07 15:04:09");
        assert_eq!(f("dd-mm-yy h:mm:ss"), "07-02-26 15:04:09");
        assert_eq!(f("ddd dddd mmm mmmm d m"), "Sat Saturday Feb February 7 2");
        assert_eq!(f("h:nn am/pm"), "3:04 pm");
        assert_eq!(f("hh a/p"), "03 p");
        assert_eq!(f("ddddd|dddddd"), "2/7/2026|Saturday, February 7, 2026");
        assert_eq!(f("t|tt"), "3:04 PM|3:04:09 PM");
        assert_eq!(f("c"), "2/7/2026 3:04:09 PM");
        assert_eq!(f(""), f("c"));
        assert_eq!(f("'yyyy' \"mm\" zzz"), "yyyy mm 056");
        assert_eq!(f("yyyymmddhhnnss"), "20260207150409");
    }
}
