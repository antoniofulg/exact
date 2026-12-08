//! Bake the first frame through the exact candidate Rust Wasm artifact.
//! No compiler or bake implementation is linked into an app. LLP 1029.000.
mod ts_proxy;

use exact_logic::exact_plan::Plan;
use exact_runner::{DataError, DataSource, Value};
use sha2::{Digest, Sha256};
use std::cell::RefCell;
use std::io::{BufRead, Read, Write};
use std::path::Path;
use std::rc::Rc;

struct Admitted {
    app: String,
    grants: String,
}
impl DataSource for Admitted {
    fn app_id(&self) -> &str {
        &self.app
    }
    fn grants(&self) -> &str {
        &self.grants
    }
    fn query(&mut self, _: &str, _: &[Value]) -> Result<Value, DataError> {
        Err(DataError::Unavailable(
            "the candidate module must be active at bake".into(),
        ))
    }
}
fn card(file: &str, bytes: &[u8]) -> serde_json::Value {
    serde_json::json!({"file":file,"bytes":bytes.len(),"sha256":format!("{:x}",Sha256::digest(bytes))})
}
fn write_web_output(
    mut baked: contract::web_bake::WebBaked,
    original_app_id: String,
    out: &str,
    answers_out: Option<&Path>,
) -> Result<(), String> {
    if let Some(path) = answers_out {
        if baked.answers.is_empty() {
            let _ = std::fs::remove_file(path);
        } else {
            std::fs::write(path, baked.answers.encode()).map_err(|e| e.to_string())?;
        }
    }
    // Preserve the unbaked plan's app_id so `.gen/nodes.json` matches the
    // unbaked `app.plan` consumed by the Rust renderer even under variants or
    // `--resolved-app-id`.
    baked.plan.app_id = original_app_id;
    std::fs::write(out, baked.plan.encode()).map_err(|e| e.to_string())
}
/// A web JS build's bake (expo/exact#3608): run a fresh module session for
/// each static client route and locale, retaining launch answers by row and
/// arguments and refusing any `else source()` row the build cannot answer
/// deterministically.
fn bake_web(
    plan: Plan,
    original_app_id: String,
    delivery: exact_runner::Delivery,
    fresh: impl Fn() -> Result<exact_logic::Swappable<Admitted>, String>,
    out: &str,
    answers_out: Option<&Path>,
) -> Result<(), String> {
    let else_rows = contract::web_bake::rust_else_rows(&plan, None);
    if else_rows.is_empty() && contract::web_bake::exceeds_pass_bound(&plan) {
        eprintln!("warning: the first frame shows none of the Rust module's answers, which the page asks once it loads: route×locale passes exceed the web-bake bound");
        return Ok(());
    }
    // The page's engine runs what this interpreter may refuse: with no row that
    // must answer now, the page asks every row once the module loads.
    let first = match fresh() {
        Ok(module) => module,
        Err(error) => {
            let why = format!("the build cannot run the module ({error})");
            contract::web_bake::refuse(&else_rows, &why)?;
            eprintln!("warning: the first frame shows none of the Rust module's answers, which the page asks once it loads: {why}");
            return Ok(());
        }
    };
    let mut first = Some(first);
    let baked = contract::web_bake::bake_with_options(
        plan,
        || match first.take() {
            Some(module) => Ok(module),
            None => fresh().map_err(|error| {
                let why = format!("the build cannot run the module ({error})");
                contract::web_bake::refuse(&else_rows, &why)
                    .err()
                    .unwrap_or(why)
            }),
        },
        contract::web_bake::BakeOptions {
            delivery,
            ..contract::web_bake::BakeOptions::default()
        },
    )?;
    write_web_output(baked, original_app_id, out, answers_out)
}
/// Validate Rust-owned `else source()` rows for a mixed (`app.ts` + Rust) web
/// JS build through `exact_data::Mixed` and `ts_proxy::TsProxy` without baking
/// them into the plan, since the mixed page already loads Wasm before mounting
/// and executes them live against the provider (expo/exact#3608).
#[allow(clippy::too_many_arguments)]
fn bake_web_mixed(
    plan: Plan,
    plan_path: &Path,
    delivery: exact_runner::Delivery,
    fresh: impl Fn() -> Result<exact_logic::Swappable<Admitted>, String>,
    compat: &serde_json::Value,
    script: &Path,
    ts_runner: &Path,
) -> Result<(), String> {
    let rust_sources: Vec<String> = compat["inputs"]["rustSources"]
        .as_array()
        .ok_or("compat has no rustSources")?
        .iter()
        .map(|v| {
            v.as_str()
                .map(str::to_owned)
                .ok_or_else(|| "rustSources entries must be strings".to_string())
        })
        .collect::<Result<_, _>>()?;
    let else_rows = contract::web_bake::rust_else_rows(&plan, Some(&rust_sources));
    if else_rows.is_empty() {
        return Ok(());
    }
    let first_rust = match fresh() {
        Ok(source) => source,
        Err(error) => {
            let why = format!("the build cannot run the module ({error})");
            contract::web_bake::refuse(&else_rows, &why)?;
            return Ok(());
        }
    };
    let fatal = Rc::new(RefCell::new(None));
    let proxy = Rc::new(RefCell::new(ts_proxy::TsProxy::spawn(
        ts_runner,
        script,
        plan_path,
        Rc::clone(&fatal),
    )?));
    let js_secrets = contract::web_bake::secret_names(proxy.borrow().grants());
    let rust_secrets = contract::web_bake::secret_names(first_rust.grants());
    let ts_sources = contract::typescript_sources(&plan, &rust_sources);
    let ts_refs: Vec<&str> = ts_sources.iter().map(String::as_str).collect();
    let rust_refs: Vec<&str> = rust_sources.iter().map(String::as_str).collect();
    let mut first_rust = Some(first_rust);
    let mut pass_index = 0usize;
    let _ = contract::web_bake::bake_with_options(
        plan,
        || {
            let rust = match first_rust.take() {
                Some(source) => source,
                None => fresh().map_err(|error| {
                    let why = format!("the build cannot run the module ({error})");
                    contract::web_bake::refuse(&else_rows, &why)
                        .err()
                        .unwrap_or(why)
                })?,
            };
            if pass_index > 0 {
                proxy.borrow_mut().reset()?;
            }
            pass_index += 1;
            let js = ts_proxy::TsProxyHandle::new(Rc::clone(&proxy));
            exact_data::Mixed::new(js, rust, &ts_refs, &rust_refs)
                .map_err(|e| format!("mixed composition: {e}"))
        },
        contract::web_bake::BakeOptions {
            rust_sources: Some(&rust_sources),
            js_secrets: Some(js_secrets),
            rust_secrets: Some(rust_secrets),
            validate_only: true,
            delivery,
            fatal: Some(fatal),
        },
    )?;
    Ok(())
}
fn bake(args: &[String]) -> Result<(), String> {
    const USAGE: &str = "usage: exact-logic-bake <app.contract|app.plan> <app.module.wasm> <compat.json> <output.plan> [--map] [--answers <out.answers>] [--ts <script.js> --ts-runner <exact-js-bake>]";
    if args.len() < 4 {
        return Err(USAGE.into());
    }
    let mut mapped = false;
    let mut answers_out: Option<&Path> = None;
    let mut ts_script: Option<&Path> = None;
    let mut ts_runner: Option<&Path> = None;
    let mut i = 4;
    while i < args.len() {
        match args[i].as_str() {
            "--map" => {
                mapped = true;
                i += 1;
            }
            "--answers" if i + 1 < args.len() => {
                answers_out = Some(Path::new(&args[i + 1]));
                i += 2;
            }
            "--ts" if i + 1 < args.len() => {
                ts_script = Some(Path::new(&args[i + 1]));
                i += 2;
            }
            "--ts-runner" if i + 1 < args.len() => {
                ts_runner = Some(Path::new(&args[i + 1]));
                i += 2;
            }
            _ => return Err(USAGE.into()),
        }
    }
    let web = args[0].ends_with(".plan");
    if ts_script.is_some() != ts_runner.is_some() {
        return Err("--ts and --ts-runner must be given together".into());
    }
    if (ts_script.is_some() || answers_out.is_some()) && !web {
        return Err("--ts and --answers require a compiled <app.plan> input".into());
    }
    if mapped && web {
        return Err("--map requires an <app.contract> input".into());
    }
    // Every independent refusal, one after another as `contract build`
    // prints them: the Rust producer relays them to the dev overlay.
    let (mut plan, map) = if web {
        let bytes = std::fs::read(&args[0]).map_err(|e| e.to_string())?;
        (Plan::decode(&bytes).map_err(|e| e.to_string())?, None)
    } else {
        contract::compile_path_all(Path::new(&args[0]), mapped).map_err(|errors| {
            errors
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("\n")
        })?
    };
    let bytes = std::fs::read(&args[1]).map_err(|e| e.to_string())?;
    let compat_text = std::fs::read_to_string(&args[2]).map_err(|e| e.to_string())?;
    let compat: serde_json::Value =
        serde_json::from_str(&compat_text).map_err(|e| e.to_string())?;
    let delivery = exact_runner::Delivery::default().with_compat(&compat_text);
    let app = compat["inputs"]["app"]
        .as_str()
        .ok_or("compat has no app")?
        .to_owned();
    let grants = compat["inputs"]["rustGrants"]
        .as_str()
        .ok_or("compat has no Rust source grants")?
        .to_owned();
    let ceiling = compat["inputs"]["grantCeiling"]
        .as_str()
        .ok_or("compat has no grant ceiling")?;
    let admitted: Vec<_> = ceiling
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    if grants
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .any(|line| !admitted.contains(&line))
    {
        return Err("Rust source grants exceed the app ceiling".into());
    }
    let original_app_id = plan.app_id.clone();
    plan.app_id.clone_from(&app);
    let encoded = plan.encode();
    let receipt = serde_json::json!({"version":1,"kind":"rust","abi":exact_logic::ABI,"appId":app,"grants":grants,"target":"wasm32-unknown-unknown","executor":"wasm","plan":card("app.plan",&encoded),"module":card("app.module.wasm",&bytes)});
    let fresh = || {
        let mut swappable = exact_logic::Swappable::wasm(Admitted {
            app: app.clone(),
            grants: grants.clone(),
        });
        if let Some(base) = compat["inputs"]["base"].as_str() {
            swappable = swappable.named_variant(&app, base);
        }
        let mut source = swappable
            .replacement(&encoded, &receipt.to_string(), bytes.clone())
            .map_err(|e| format!("module admission: {e:?}"))?;
        source
            .activate()
            .map_err(|e| format!("module activation: {e:?}"))?;
        Ok::<_, String>(source)
    };
    if let (Some(script), Some(runner)) = (ts_script, ts_runner) {
        return bake_web_mixed(
            plan,
            Path::new(&args[0]),
            delivery,
            fresh,
            &compat,
            script,
            runner,
        );
    }
    if web {
        return bake_web(
            plan,
            original_app_id,
            delivery,
            fresh,
            &args[3],
            answers_out,
        );
    }
    let entries =
        contract::snapshot::entries(Path::new(&args[0]).parent().unwrap_or(Path::new(".")))?;
    let baked = contract::snapshot::bake_app(&entries, plan, fresh()?, fresh()?)
        .map_err(|e| {
            map.as_ref().map_or_else(
                || format!("bake: {e:?}"),
                |map| map.bake_error(&e).to_string(),
            )
        })?
        .encode();
    // The caller owns a private output directory and publishes only after this
    // request succeeds. A map failure must not report a complete candidate.
    if let Some(map) = map {
        std::fs::write(format!("{}.map.json", args[3]), map.json(&baked))
            .map_err(|e| e.to_string())?;
    }
    contract::snapshot::write_entries(
        &entries,
        Path::new(&args[3]).parent().unwrap_or(Path::new(".")),
    )?;
    std::fs::write(&args[3], baked).map_err(|e| e.to_string())
}
fn serve() -> Result<(), String> {
    let mut input = std::io::stdin().lock();
    let mut output = std::io::stdout().lock();
    writeln!(
        output,
        "{}",
        serde_json::json!({"ready":true,"pid":std::process::id()})
    )
    .map_err(|e| e.to_string())?;
    output.flush().map_err(|e| e.to_string())?;
    loop {
        let mut line = Vec::new();
        let count = input
            .by_ref()
            .take(1024 * 1024)
            .read_until(b'\n', &mut line)
            .map_err(|e| e.to_string())?;
        if count == 0 {
            return Ok(());
        }
        if line.last() != Some(&b'\n') {
            return Err("unterminated or oversized bake request".into());
        }
        let result = serde_json::from_slice::<Vec<String>>(&line)
            .map_err(|e| e.to_string())
            .and_then(|args| bake(&args));
        let reply = match result {
            Ok(()) => serde_json::json!({"ok":true}),
            Err(error) => serde_json::json!({"ok":false,"error":error}),
        };
        writeln!(output, "{reply}").map_err(|e| e.to_string())?;
        output.flush().map_err(|e| e.to_string())?;
    }
}
fn main() {
    contract::output::blocking_output();
    let args: Vec<_> = std::env::args().skip(1).collect();
    let result = if args == ["--serve"] {
        serve()
    } else {
        bake(&args)
    };
    if let Err(error) = result {
        eprintln!("Rust module bake: {error}");
        std::process::exit(1);
    }
}
