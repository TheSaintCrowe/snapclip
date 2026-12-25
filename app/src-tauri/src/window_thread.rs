use std::sync::{mpsc, OnceLock};
use std::time::Duration;

type Job = Box<dyn FnOnce() + Send>;

static JOBS: OnceLock<mpsc::Sender<Job>> = OnceLock::new();

fn sender() -> &'static mpsc::Sender<Job> {
    JOBS.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<Job>();
        let spawned =
            std::thread::Builder::new().name("snapclip-window-lifecycle".to_string()).spawn(move || {
                while let Ok(job) = rx.recv() {
                    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job));
                }
            });
        if spawned.is_err() {
            eprintln!("[snapclip] failed to start window lifecycle worker");
        }
        tx
    })
}

pub fn run<F: FnOnce() + Send + 'static>(job: F) {
    if let Err(err) = sender().send(Box::new(job)) {
        std::thread::spawn(err.0);
    }
}

pub fn pause(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}
