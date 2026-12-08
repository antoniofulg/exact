use exact_runner::exact_canvas::{Context2d, DrawError, Frame};
use exact_runner::{
    Answer, CacheMode, DataError, DataSource, FailureKind, Outcome, Request, Store, Target, Value,
};
use std::collections::HashMap;

#[derive(Default)]
pub struct Targets {
    next: usize,
    pending: HashMap<Target, (usize, bool)>,
    retirements: usize,
}

impl DataSource for Targets {
    fn app_id(&self) -> &str {
        "test.targets"
    }

    fn grants(&self) -> &str {
        "net.fetch local-network development"
    }

    fn query(&mut self, _: &str, _: &[Value]) -> Result<Value, DataError> {
        Ok(Value::str("bake placeholder"))
    }

    fn canvas_surfaces(&self) -> Vec<(String, usize)> {
        vec![("dot".into(), 0)]
    }

    fn draw_2d(
        &mut self,
        surface: &str,
        _: &[Value],
        ctx: &Context2d,
        _: &Frame,
    ) -> Result<bool, DrawError> {
        assert_eq!(surface, "dot");
        ctx.translate(1.0 + self.retirements as f64, 0.0)?;
        ctx.fill_rect(0.0, 0.0, 1.0, 1.0);
        Ok(true)
    }

    fn canvases_retired(&mut self, retired: &[(u64, u32)]) {
        self.retirements += retired.len();
    }

    fn answer_for(
        &mut self,
        target: Target,
        _: &mut Store,
        source: &str,
        args: &[Value],
    ) -> Result<Answer, DataError> {
        self.next += 1;
        let call = self.next;
        self.pending.insert(target, (call, false));
        let request = Request::get(args[0].as_str().unwrap())
            .cache(CacheMode::NoStore)
            .header("x-exact-call", &format!("{}:{call}", target.text()));
        Ok(match source {
            "prefetch" => Answer::Later(request.prefetch()),
            "timeout" => Answer::Later(request.timeout(5_000)),
            "idle" => Answer::stream(request.idle_timeout(2_500)),
            "keepalive" => {
                let mut post = Request::post_json(args[0].as_str().unwrap(), "");
                post.body = vec![b'a'; exact_runner::MAX_KEEPALIVE_BYTES];
                Answer::Later(post.timeout(5_000).keepalive())
            }
            "keepaliveOver" => {
                let mut post = Request::post_json(args[0].as_str().unwrap(), "");
                post.body = vec![b'a'; exact_runner::MAX_KEEPALIVE_BYTES + 1];
                Answer::Later(post.keepalive())
            }
            _ => Answer::Later(request),
        })
    }

    fn parse_for(
        &mut self,
        target: Target,
        _: &mut Store,
        source: &str,
        args: &[Value],
        outcome: Outcome,
    ) -> Result<Answer, DataError> {
        let Some((call, continued)) = self.pending.get_mut(&target) else {
            return Err(DataError::Unavailable("target has no pending call".into()));
        };
        if source == "prefetch" {
            let Outcome::Failed {
                kind: FailureKind::Refused,
                message,
            } = outcome
            else {
                return Err(DataError::Unavailable("expected prefetch refusal".into()));
            };
            let value = Value::str(&format!("{}:{call}:{message}", target.text()));
            self.pending.remove(&target);
            return Ok(Answer::Now(value));
        }
        if source == "timeout" || source == "idle" {
            let Outcome::Failed {
                kind: FailureKind::Timeout,
                message,
            } = outcome
            else {
                return Err(DataError::Unavailable("expected timeout failure".into()));
            };
            let value = Value::str(&format!("{}:{call}:timeout:{message}", target.text()));
            self.pending.remove(&target);
            return Ok(Answer::Now(value));
        }
        if source == "keepalive" {
            let Outcome::Response(response) = outcome else {
                return Err(DataError::Unavailable(
                    "expected keepalive HTTP reply".into(),
                ));
            };
            let value = Value::str(&format!(
                "{}:{call}:keepalive:{}",
                target.text(),
                String::from_utf8_lossy(&response.body)
            ));
            self.pending.remove(&target);
            return Ok(Answer::Now(value));
        }
        if source == "keepaliveOver" {
            let Outcome::Failed {
                kind: FailureKind::Refused,
                message,
            } = outcome
            else {
                return Err(DataError::Unavailable("expected keepalive refusal".into()));
            };
            let value = Value::str(&format!("{}:{call}:refused:{message}", target.text()));
            self.pending.remove(&target);
            return Ok(Answer::Now(value));
        }
        if !*continued {
            *continued = true;
            let call = *call;
            return Ok(Answer::Later(
                Request::get(args[0].as_str().unwrap())
                    .cache(CacheMode::NoStore)
                    .header("x-exact-call", &format!("{}:{call}", target.text())),
            ));
        }
        let Outcome::Response(response) = outcome else {
            return Err(DataError::Unavailable("expected HTTP reply".into()));
        };
        let value = Value::str(&format!(
            "{}:{call}:{}",
            target.text(),
            String::from_utf8_lossy(&response.body)
        ));
        self.pending.remove(&target);
        Ok(Answer::Now(value))
    }
}

#[cfg(not(test))]
exact_logic_abi::export!(Targets, Targets::default());
#[cfg(not(test))]
exact_logic_abi::export_draw!(Targets);
