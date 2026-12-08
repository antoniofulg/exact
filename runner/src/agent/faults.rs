//! Driver fault operations (`prefer` with `faults`, LLP 1103 / LLP 1158.000).
use crate::json::{after_key, after_member, error, field_num, field_str};
use crate::runner::{DataSource, Runner};

/// `prefer` with `faults` (LLP 1103 D3, D5a; LLP 1158.000): arms or passes fetch,
/// hold, stream, or source faults; either way, and with neither, the reply is
/// the session's table as `state.faults` shows it.
pub(super) fn faults<D: DataSource>(runner: &Runner<D>, request: &str) -> String {
    if let Some(e) = hold_conflict(request) {
        return error(e);
    }
    let table = runner.faults();
    let full_request = request;
    if let Some((f, key)) = hold_op(request) {
        if key != "holdSource" {
            return error("release source is unavailable on this host");
        }
        let src = source_name(full_request, f, key, "hold source");
        if let Err(e) = src.and_then(|s| table.hold_source(&s)) {
            return error(&e);
        }
        return format!("{{\"faults\":{}}}", runner.faults_json());
    }
    let request = after_key(request, "faults").unwrap_or("{}");
    if after_key(request, "dropStream").is_some() {
        return error("drop stream is unavailable on this host");
    }
    if after_key(request, "release").is_some() {
        return error("release fetch is unavailable on this host");
    }
    if after_key(request, "hold").is_some() {
        let value: serde_json::Value = match serde_json::from_str(full_request) {
            Ok(v) => v,
            Err(e) => return error(&e.to_string()),
        };
        let Some(prefix) = value["faults"].get("hold").and_then(|v| v.as_str()) else {
            return error("hold fetch needs a URL prefix");
        };
        let method = match value["faults"].get("method") {
            None | Some(serde_json::Value::Null) => None,
            Some(serde_json::Value::String(s)) => Some(s.as_str()),
            Some(_) => return error("hold fetch needs a method name"),
        };
        if let Err(e) = table.hold_method(prefix, method) {
            return error(&e);
        }
    } else if let Some(source) = field_str(request, "answerSource") {
        let value = match crate::json::parse_value(full_request) {
            Ok(v) => v,
            Err(e) => return error(&e),
        };
        let Some(answer) = value["faults"].get("value") else {
            return error("answer source needs a JSON value");
        };
        let Some(row) = runner
            .plan()
            .sources
            .iter()
            .find(|s| runner.plan().str(s.name) == source)
        else {
            return error(&format!(
                "answer source {source}: the app has no source `{source}`"
            ));
        };
        if let Err(e) = crate::entry::decode_source_answer(runner.plan(), row.ty, answer) {
            return error(&format!("answer source {source}: {e}"));
        }
        if let Err(e) = table.answer_source(&source, answer.clone()) {
            return error(&e);
        }
        runner.supersede_source(&source);
        runner.announce_source(&source);
    } else if let Some(source) = field_str(request, "failSource") {
        let value: serde_json::Value = match serde_json::from_str(full_request) {
            Ok(v) => v,
            Err(e) => return error(&e.to_string()),
        };
        let message = match value["faults"].get("message") {
            None | Some(serde_json::Value::Null) => None,
            Some(serde_json::Value::String(s)) => Some(s.as_str()),
            Some(_) => return error("fail source: message must be a string"),
        };
        let times = match value["faults"].get("times") {
            None | Some(serde_json::Value::Null) => None,
            Some(v) => match v.as_u64().and_then(|n| u32::try_from(n).ok()) {
                Some(n) if n >= 1 => Some(n),
                _ => return error("fail source: `times` is a positive integer"),
            },
        };
        if let Err(e) = table.arm_source(&source, message, times) {
            return error(&e);
        }
    } else if let Some(source) = field_str(request, "passSource") {
        if !table.pass_source(&source) {
            return error(&format!(
                "pass source \"{source}\": no source fault was armed for it"
            ));
        }
    } else if let Some(prefix) = field_str(request, "answerStream") {
        let value: serde_json::Value = match serde_json::from_str(full_request) {
            Ok(v) => v,
            Err(e) => return error(&e.to_string()),
        };
        let method = match value["faults"].get("method") {
            Some(serde_json::Value::String(s)) => Some(s.as_str()),
            Some(_) => return error("answer stream needs a method name"),
            None => None,
        };
        if let Err(e) = table.answer_stream_method(&prefix, method, &value["faults"]["stream"]) {
            return error(&e);
        }
    } else if let Some(prefix) = field_str(request, "passStream") {
        if !table.pass_stream(&prefix) {
            return error(&format!(
                "pass stream \"{prefix}\": no stream fixture was armed for it"
            ));
        }
    } else if let Some(prefix) = field_str(request, "answer") {
        let value: serde_json::Value = match serde_json::from_str(full_request) {
            Ok(v) => v,
            Err(e) => return error(&e.to_string()),
        };
        let method = match value["faults"].get("method") {
            Some(serde_json::Value::String(s)) => Some(s.as_str()),
            Some(_) => return error("answer fetch needs a method name"),
            None => None,
        };
        if let Err(e) = table.answer_method(&prefix, method, &value["faults"]["response"]) {
            return error(&e);
        }
    } else if let Some(prefix) = field_str(request, "fail") {
        let times = match after_key(request, "times") {
            None => None,
            Some(_) => match field_num(request, "times") {
                Some(n) if n >= 1.0 && n == n.trunc() && n <= u32::MAX as f64 => Some(n as u32),
                _ => return error("fail fetch: `times` is a positive integer"),
            },
        };
        if let Err(e) = table.arm(&prefix, times) {
            return error(&e);
        }
    } else if let Some(prefix) = field_str(request, "pass") {
        if !table.pass(&prefix) {
            return error(&format!(
                "pass fetch \"{prefix}\": no fault was armed for it"
            ));
        }
    }
    format!("{{\"faults\":{}}}", runner.faults_json())
}

/// Handle an immediate stream fault before the host's read-only agent operations.
/// The host publishes the returned commits and cancels the retired transports.
pub fn drop_stream<D: DataSource>(
    runner: &mut Runner<D>,
    request: &str,
) -> Option<Result<crate::Advanced, String>> {
    if hold_op(request).is_some() || field_str(request, "op").as_deref() != Some("prefer") {
        return None;
    }
    let faults = after_key(request, "faults")?;
    after_key(faults, "dropStream")?;
    let prefix = field_str(faults, "dropStream").filter(|s| !s.is_empty());
    Some(match prefix {
        Some(prefix) => runner.drop_streams(&prefix),
        None => Err("drop stream needs a URL prefix".into()),
    })
}

/// Handle `release fetch "<prefix>" [method <M>]` before the host's read-only
/// agent operations (LLP 1158.000, #2899). The host commits any expired
/// receipts and pumps released requests to the executor.
pub fn release_fetch<D: DataSource>(
    runner: &mut Runner<D>,
    request: &str,
) -> Option<Result<crate::Advanced, String>> {
    if hold_op(request).is_some() || field_str(request, "op").as_deref() != Some("prefer") {
        return None;
    }
    let faults = after_key(request, "faults")?;
    after_key(faults, "release")?;
    let value: serde_json::Value = match serde_json::from_str(request) {
        Ok(v) => v,
        Err(e) => return Some(Err(e.to_string())),
    };
    let Some(prefix) = value["faults"].get("release").and_then(|v| v.as_str()) else {
        return Some(Err("release fetch needs a URL prefix".into()));
    };
    let method = match value["faults"].get("method") {
        None | Some(serde_json::Value::Null) => None,
        Some(serde_json::Value::String(s)) => Some(s.as_str()),
        Some(_) => return Some(Err("release fetch needs a method name".into())),
    };
    Some(runner.release_held_fetches(prefix, method))
}

/// Handle `release source <name>` (LLP 1103 D5a); the host commits and pumps.
pub fn release_source<D: DataSource>(
    runner: &mut Runner<D>,
    request: &str,
) -> Option<Result<crate::Advanced, String>> {
    let (f, _) = hold_op(request).filter(|&(_, key)| key == "releaseSource")?;
    let src = source_name(request, f, "releaseSource", "release source");
    Some(src.and_then(|source| runner.release_source(&source)))
}

/// Refusal for a host that cannot hold or release a source.
pub fn source_hold_refusal(request: &str) -> Option<&'static str> {
    Some(match hold_op(request)?.1 {
        "holdSource" => "hold source is unavailable on this host",
        _ => "release source is unavailable on this host",
    })
}

/// A source hold or release beside another `prefer` group, a stream drop or a
/// fetch release, which the carriers route apart.
pub fn hold_conflict(request: &str) -> Option<&'static str> {
    let (f, _) = hold_op(request)?;
    let names = |json, keys: &str| keys.split(' ').any(|k| after_member(json, k).is_some());
    let groups = "extension permission midi media page fold mode";
    (names(f, "dropStream release") || names(request, groups)).then_some(
        "hold source and release source cannot be combined with another prefer group, drop stream or release fetch",
    )
}

fn json_str(rest: &str) -> Option<String> {
    let mut de = serde_json::Deserializer::from_str(rest).into_iter();
    de.next()?.ok()
}

/// A source hold's or release's first `faults` object and the member that names
/// it, read as `Agent.swift` reads them, which routes a release first.
fn hold_op(request: &str) -> Option<(&str, &'static str)> {
    let op = after_member(request, "op").and_then(json_str);
    let f = (op.as_deref() == Some("prefer")).then(|| after_member(request, "faults"))??;
    let key = ["releaseSource", "holdSource"]
        .into_iter()
        .find(|k| after_member(f, k).is_some());
    Some((f, key?))
}

fn source_name(request: &str, faults: &str, key: &str, verb: &str) -> Result<String, String> {
    hold_conflict(request).map_or(Ok(()), Err)?;
    serde_json::from_str::<serde_json::Value>(request).map_err(|e| e.to_string())?;
    let given = |k| after_member(faults, k).is_some_and(|v| !v.starts_with("null"));
    match after_member(faults, key).and_then(json_str) {
        None => Err(format!("{verb} needs a source name")),
        Some(_) if given("times") => Err(format!("{verb} does not take a count")),
        Some(_) if given("method") => Err(format!("{verb} does not take a method")),
        Some(source) => Ok(source),
    }
}
