// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Functions for texts and numbers.

use iss::color;
use pascal_script::{
    base::BaseType,
    vm::{self, Value},
};
use setup_win::system::{self, Time};

use super::call::{Answer, Call, DONE, Function, answer, text_of, texts};
use crate::{
    delphi::{
        self, Omit,
        date::{self, Moment},
        format::{self, Argument},
    },
    messages,
};

fn argument(value: &Value) -> Argument {
    let Value::Any(any) = value else {
        return Argument::Other;
    };
    let value = &any.value;
    match any.base {
        BaseType::S64 | BaseType::U64 => Argument::Int64(value.as_int().unwrap_or_default()),
        BaseType::Char | BaseType::WideChar => {
            let unit = value.as_int().unwrap_or_default() as u16;
            Argument::Text(String::from_utf16_lossy(&[unit]))
        }
        BaseType::Currency => match value {
            Value::Currency(value) => Argument::Currency(*value),
            _ => Argument::Other,
        },
        BaseType::Single | BaseType::Double | BaseType::Extended => {
            Argument::Real(value.as_real().unwrap_or_default())
        }
        base if base.is_int() => Argument::Integer(value.as_int().unwrap_or_default() as i32),
        _ if value.as_string().is_some() => Argument::Text(text_of(value)),
        _ => Argument::Other,
    }
}

fn format(call: &Call<'_>) -> Result<String, vm::Error> {
    let arguments: Vec<Argument> = call.items(1).iter().map(argument).collect();
    format::format(&call.text(0), &arguments, &system::number_style().into())
        .map_err(vm::Error::exception)
}

impl From<system::NumberStyle> for format::Separators {
    fn from(style: system::NumberStyle) -> Self {
        Self {
            decimal: style.decimal,
            thousand: style.thousand,
            currency: style.currency,
            currency_format: style.currency_format,
            negative_currency_format: style.negative_currency_format,
            currency_decimals: style.currency_decimals as usize,
        }
    }
}

fn change(call: &mut Call<'_>) -> Answer {
    let (text, from, to) = (call.text(0), call.text(1), call.text(2));
    if from.is_empty() {
        return answer(0);
    }
    let count = text.matches(from.as_str()).count();
    if count > 0 {
        call.set(0, text.replace(from.as_str(), &to));
    }
    answer(count as i32)
}

fn split(call: &mut Call<'_>, quote: Option<char>, omit: usize) -> Answer {
    let omit = match call.int(omit) {
        0 => Omit::Nothing,
        1 => Omit::Empty,
        _ => Omit::LastEmpty,
    };
    Ok(texts(delphi::split(
        &call.text(0),
        &call.texts(1),
        quote,
        omit,
    )))
}

fn date_text(call: &mut Call<'_>) -> Answer {
    let mut style = system::date_style();
    if let Some(separator) = call.character(1) {
        style.date_separator = separator.into();
    }
    if let Some(separator) = call.character(2) {
        style.time_separator = separator.into();
    }
    let now = Time::now();
    let now = Moment {
        year: now.year,
        month: now.month,
        day: now.day,
        day_of_week: now.day_of_week,
        hour: now.hour,
        minute: now.minute,
        second: now.second,
        millisecond: now.millisecond,
    };
    let style = date::DateStyle {
        date_separator: style.date_separator,
        time_separator: style.time_separator,
        short_date: style.short_date,
        long_date: style.long_date,
        short_time: style.short_time,
        long_time: style.long_time,
        am: style.am,
        pm: style.pm,
        short_months: style.short_months,
        long_months: style.long_months,
        short_days: style.short_days,
        long_days: style.long_days,
    };
    answer(date::format(&call.text(0), &now, &style))
}

fn to_color(call: &mut Call<'_>) -> Answer {
    let text = call.text(0);
    color::parse(&text)
        .map(Value::from)
        .ok_or_else(|| vm::Error::exception(format!("'{text}' is not a valid Delphi color value")))
}

fn last_position(call: &mut Call<'_>) -> Answer {
    let (part, text) = (call.units(0), call.units(1));
    let at = match part.is_empty() {
        true => None,
        false => text
            .windows(part.len())
            .rposition(|window| window == part.as_slice()),
    };
    answer(at.map_or(0, |at| at as i32 + 1))
}

/// The nearest integer, or the lowest one for what does not fit.
fn to_integer(value: f64) -> i64 {
    match value.abs() < 9_223_372_036_854_775_808.0 {
        true => value as i64,
        false => i64::MIN,
    }
}

pub(super) const TABLE: &[(&str, Function)] = &[
    ("addperiod", |c| answer(delphi::add_period(&c.text(0)))),
    ("addquotes", |c| answer(delphi::add_quotes(&c.text(0)))),
    ("removequotes", |c| {
        answer(iss::text::remove_quotes(&c.text(0)))
    }),
    ("stringchange", change),
    ("stringchangeex", change),
    ("convertpercentstr", |c| {
        let (text, is_complete) = delphi::decode_percent(&c.text(0));
        c.set(0, text);
        answer(is_complete)
    }),
    ("charlength", |_| answer(1)),
    ("trimleft", |c| {
        let text = c.text(0);
        answer(text.trim_start_matches(|character| character <= ' '))
    }),
    ("trimright", |c| {
        let text = c.text(0);
        answer(text.trim_end_matches(|character| character <= ' '))
    }),
    ("comparestr", |c| {
        answer(delphi::compare_str(&c.text(0), &c.text(1)))
    }),
    ("comparetext", |c| {
        answer(delphi::compare_text(&c.text(0), &c.text(1)))
    }),
    ("samestr", |c| {
        answer(delphi::compare_str(&c.text(0), &c.text(1)) == 0)
    }),
    ("sametext", |c| {
        answer(delphi::compare_text(&c.text(0), &c.text(1)) == 0)
    }),
    ("getdatetimestring", date_text),
    ("format", |c| answer(format(c)?)),
    ("logfmt", |c| {
        let text = format(c)?;
        c.log(text);
        DONE
    }),
    ("log", |c| {
        let text = c.text(0);
        c.log(text);
        DONE
    }),
    ("fmtmessage", |c| {
        let arguments = c.texts(1);
        let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
        answer(messages::format(&c.text(0), &arguments))
    }),
    ("stringjoin", |c| answer(c.texts(1).join(&c.text(0)))),
    ("stringsplit", |c| split(c, None, 2)),
    ("stringsplitex", |c| {
        let quote = c.character(2);
        split(c, quote, 3)
    }),
    ("utf8encode", |c| Ok(Value::ansi(c.text(0).into_bytes()))),
    ("utf8decode", |c| {
        answer(String::from_utf8_lossy(&c.bytes(0)).into_owned())
    }),
    ("oemtocharbuff", |c| {
        let bytes = system::oem_to_ansi(&c.bytes(0));
        c.set(0, Value::ansi(bytes));
        DONE
    }),
    ("chartooembuff", |c| {
        let bytes = system::ansi_to_oem(&c.bytes(0));
        c.set(0, Value::ansi(bytes));
        DONE
    }),
    ("round", |c| answer(to_integer(c.real(0).round_ties_even()))),
    ("trunc", |c| answer(to_integer(c.real(0)))),
    ("muldiv", |c| {
        answer(delphi::mul_div(c.int(0), c.int(1), c.int(2)))
    }),
    ("strtocolor", to_color),
    ("rpos", last_position),
    ("iswildcard", |c| {
        answer(crate::path::name(&c.text(0)).contains(['*', '?']))
    }),
    ("wildcardmatch", |c| {
        answer(iss::text::wildcard_match(&c.text(0), &c.text(1)))
    }),
];
