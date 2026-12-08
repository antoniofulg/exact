//! Test-only parking at the actual font-service call, never synthetic metrics.
use std::sync::{mpsc, Mutex};
use std::time::{Duration, Instant};
type Gate = (mpsc::Sender<std::thread::ThreadId>, mpsc::Receiver<()>);
static NEXT_TEXT: Mutex<Option<Gate>> = Mutex::new(None);
pub(crate) struct Pause {
    entered: mpsc::Receiver<std::thread::ThreadId>,
    release: mpsc::Sender<()>,
}
pub(crate) fn next_text() -> Pause {
    let (entered, receive) = mpsc::channel();
    let (release, wait) = mpsc::channel();
    assert!(NEXT_TEXT.lock().unwrap().replace((entered, wait)).is_none());
    Pause {
        entered: receive,
        release,
    }
}
pub(super) fn before_text() {
    let gate = NEXT_TEXT.lock().unwrap().take();
    if let Some((entered, wait)) = gate {
        let _ = entered.send(std::thread::current().id());
        let _ = wait.recv();
    }
}
impl Pause {
    pub(crate) fn entered(&self) {
        assert_ne!(
            self.entered.recv_timeout(Duration::from_secs(30)).unwrap(),
            std::thread::current().id()
        );
    }
}
impl Drop for Pause {
    fn drop(&mut self) {
        // Assertion unwinding must never strand an actual font worker.
        let _ = self.release.send(());
        NEXT_TEXT.lock().unwrap().take();
    }
}

/// Wait for the production wake after a poll that still needs a worker result.
pub(crate) struct Completion {
    #[cfg(windows)]
    signal: std::sync::Arc<(Mutex<u64>, std::sync::Condvar)>,
}

impl Completion {
    pub(crate) fn new() -> Self {
        #[cfg(windows)]
        {
            let signal = std::sync::Arc::new((Mutex::new(0u64), std::sync::Condvar::new()));
            let target = signal.clone();
            crate::wake::install(Some(std::sync::Arc::new(move || {
                let mut count = target.0.lock().unwrap();
                *count = count.wrapping_add(1);
                target.1.notify_all();
            })));
            Self { signal }
        }
        #[cfg(unix)]
        Self {}
    }

    pub(crate) fn until(
        &self,
        presenter: &mut crate::Presenter<()>,
        what: &str,
        mut poll: impl FnMut(&mut crate::Presenter<()>) -> bool,
    ) {
        let end = Instant::now() + Duration::from_secs(90);
        loop {
            #[cfg(windows)]
            let before = *self.signal.0.lock().unwrap();
            if poll(presenter) {
                return;
            }
            let region = presenter.host().content_region().unwrap();
            assert!(region.refusal().is_none(), "{what}: {:?}", region.refusal());
            let left = end.saturating_duration_since(Instant::now());
            assert!(!left.is_zero(), "{what}");
            #[cfg(windows)]
            {
                let guard = self.signal.0.lock().unwrap();
                let _wait = self
                    .signal
                    .1
                    .wait_timeout_while(guard, left, |g| *g == before)
                    .unwrap();
            }
            #[cfg(unix)]
            wait_completion(presenter, left, what);
        }
    }
}

#[cfg(windows)]
impl Drop for Completion {
    fn drop(&mut self) {
        crate::wake::install(None);
    }
}

#[cfg(unix)]
#[allow(unsafe_code)]
fn wait_completion(presenter: &crate::Presenter<()>, left: Duration, what: &str) {
    let mut pfd = libc::pollfd {
        fd: presenter
            .content_region_fd()
            .expect("content region completion fd"),
        events: libc::POLLIN,
        revents: 0,
    };
    let timeout_ms = left.as_millis().clamp(1, i32::MAX as u128) as i32;
    // SAFETY: pfd is one initialized pollfd and the presenter owns the descriptor.
    let ready = unsafe { libc::poll(&mut pfd, 1, timeout_ms) };
    assert!(
        ready > 0
            || (ready < 0
                && std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted),
        "{what}: poll returned {ready}"
    );
}
