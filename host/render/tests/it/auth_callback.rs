use crate::serve::{dist, get, header, serving};
use exact_render::{Serve, Server};
use std::time::Duration;

const SRC: &str =
    "routes nav\n  home \"/\" render=build\n\ncomponent App\n  view\n    text \"home\"\n";

struct Nothing;
impl exact_runner::DataSource for Nothing {
    fn query(
        &mut self,
        name: &str,
        _: &[exact_plan::Value],
    ) -> Result<exact_plan::Value, exact_runner::DataError> {
        Err(exact_runner::DataError::UnknownSource(name.into()))
    }
}

// The page's `no-referrer` was followed by the server's default policy, and a browser takes the last one.
#[test]
fn the_auth_callback_page_and_its_script_send_one_referrer_policy_no_referrer() {
    for (name, table, path) in [
        ("callback-default", None, "/.exact/auth/callback"),
        (
            "callback-moved",
            Some(r#"{"routes":[],"authCallback":"/oauth/return"}"#),
            "/oauth/return",
        ),
    ] {
        let dist = dist(name);
        if let Some(table) = table {
            std::fs::write(dist.join("routes.json"), table).unwrap();
        }
        let file = dist.join(path.trim_start_matches('/'));
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, "<!doctype html>").unwrap();
        std::fs::write(format!("{}.js", file.display()), "// the callback").unwrap();
        let served = serving(
            Server::bind(
                Serve {
                    dist: dist.to_path_buf(),
                    port: 0,
                    name: "Blog".into(),
                    origin: None,
                    deadline: Duration::from_millis(300),
                    renders: 1,
                    queue: 8,
                    viewport: Default::default(),
                    lifetime: Duration::from_secs(120),
                    generations: None,
                },
                contract::compile(SRC).unwrap(),
                "",
            )
            .unwrap(),
            || Nothing,
        );
        // Another spelling of the path resolves to the page's file, which went out with the default policy.
        let doubled = path
            .rsplit_once('/')
            .map(|(dir, name)| format!("{dir}//{name}"))
            .unwrap();
        for target in [
            path.to_string(),
            format!("{path}.js"),
            doubled.clone(),
            format!("{doubled}.js"),
        ] {
            let (status, headers, _) = get(served.addr, &target);
            assert_eq!(status, 200, "{target}");
            let policies: Vec<_> = headers
                .iter()
                .filter(|(k, _)| k == "referrer-policy")
                .map(|(_, v)| v.as_str())
                .collect();
            assert_eq!(policies, ["no-referrer"], "{target}");
            assert_eq!(
                header(&headers, "cache-control"),
                Some("no-store"),
                "{target}"
            );
        }
        // Any other file keeps the default.
        let (_, headers, _) = get(served.addr, "/glue.js");
        assert_eq!(
            header(&headers, "referrer-policy"),
            Some("strict-origin-when-cross-origin")
        );
    }
}
