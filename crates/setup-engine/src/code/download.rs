// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Functions that download files.

use pascal_script::vm::{ObjectRef, ProcRef, Value};
use setup_format::{
    issig,
    model::{Verification, VerificationKind},
};

use super::{
    call::{Answer, Call, DONE, Function, answer},
    classes::strings_of,
};
use crate::{
    Error, Result,
    app::Cx,
    download::{Login, Received, mask_password, signature_url},
    throttle::Throttle,
};

/// Tells a function of the script about the progress. It returns false to stop.
fn report(
    cx: &mut Cx<'_>,
    proc: ProcRef,
    throttle: &mut Throttle,
    texts: [&str; 2],
    received: Option<Received>,
) -> Result<bool> {
    let Some(Received { progress, maximum }) = received else {
        return Ok(true);
    };
    if proc == ProcRef::Nil || !throttle.accepts(progress, maximum) {
        return Ok(true);
    }
    super::report_progress(cx, proc, texts, progress, maximum)
}

fn download(
    call: &mut Call<'_>,
    url: &str,
    name: &str,
    verification: &Verification,
    proc: ProcRef,
) -> Result<i64> {
    let mut throttle = Throttle::default();
    call.download_temporary_file(url, name, verification, &mut |cx, url, received| {
        report(cx, proc, &mut throttle, [url, name], received)
    })
}

fn file(call: &mut Call<'_>) -> Answer {
    let verification = match call.text(2).as_str() {
        "" => Verification::default(),
        hash => Verification {
            kind: VerificationKind::Hash,
            hash: issig::parse_hash(hash).map_err(Error::from)?,
            ..Verification::default()
        },
    };
    let (url, name, proc) = (call.text(0), call.text(1), call.proc(3));
    answer(download(call, &url, &name, &verification, proc)?)
}

fn signed_file(call: &mut Call<'_>) -> Answer {
    let (url, name, proc) = (call.text(0), call.text(2), call.proc(4));
    let verification = Verification {
        kind: VerificationKind::IsSig,
        allowed_keys: allowed_keys(call, 3)?,
        ..Verification::default()
    };
    let signature = signature_url(&url, &call.text(1))?;
    let none = Verification::default();
    download(call, &signature, &format!("{name}.issig"), &none, proc)?;
    answer(download(call, &url, &name, &verification, proc)?)
}

/// The keys that a list of the script names. All keys are allowed when it is empty.
pub(super) fn allowed_keys(call: &mut Call<'_>, index: usize) -> Result<Vec<u32>> {
    let list = call
        .args
        .get(index)
        .and_then(Value::as_object)
        .unwrap_or(ObjectRef::NIL);
    if list == ObjectRef::NIL {
        return Ok(Vec::new());
    }
    let setup = call.setup.clone();
    let mut keys = Vec::new();
    for id in strings_of(call, list)? {
        if id.is_empty() {
            return Err(call.internal_error("RuntimeID cannot be empty"));
        }
        let key = setup
            .issig_keys
            .iter()
            .position(|key| key.runtime_id.eq_ignore_ascii_case(&id))
            .ok_or_else(|| call.internal_error(format!("Unknown RuntimeID '{id}'")))?;
        keys.push(key as u32);
    }
    Ok(keys)
}

/// The address that a function wants to know something about.
fn asked_url(call: &mut Call<'_>, what: &str) -> Result<String> {
    let url = call.text(0);
    if url.is_empty() {
        return Err(call.internal_error(format!("{}: Invalid Url value", call.name)));
    }
    let masked = mask_password(&url)?;
    call.log(format!("Getting {what} of {masked}."));
    Ok(url)
}

pub(super) const TABLE: &[(&str, Function)] = &[
    ("downloadtemporaryfile", file),
    ("downloadtemporaryfilewithissigverify", signed_file),
    ("downloadtemporaryfilesize", |c| {
        let url = asked_url(c, "size")?;
        let length = c.download_headers(&url)?.length;
        answer(length.map_or(-1, |length| length as i64))
    }),
    ("downloadtemporaryfiledate", |c| {
        let url = asked_url(c, "last modified date")?;
        answer(c.download_headers(&url)?.last_modified)
    }),
    ("setdownloadcredentials", |c| {
        c.download_login = Login {
            user: c.text(0),
            password: c.text(1),
        };
        DONE
    }),
];
