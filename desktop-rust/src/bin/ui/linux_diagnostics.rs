use dioxus::prelude::*;
use std::io::Write;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

fn event_path() -> Option<&'static PathBuf> {
    static PATH: OnceLock<Option<PathBuf>> = OnceLock::new();
    PATH.get_or_init(|| std::env::var_os("PIRATE_CINEMA_TEST_EVENTS").map(PathBuf::from))
        .as_ref()
}

pub(super) fn event(name: &str, data: serde_json::Value) {
    let Some(path) = event_path() else {
        return;
    };
    let Ok(mut file) = std::fs::OpenOptions::new().append(true).open(path) else {
        return;
    };
    let record = serde_json::json!({
        "epoch_s": SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs_f64(),
        "event": name,
        "data": data,
    });
    let _ = file.write_all(format!("{record}\n").as_bytes());
}

pub(super) fn timed<T>(label: &str, action: impl FnOnce() -> T) -> T {
    if event_path().is_none() {
        return action();
    }
    let started = Instant::now();
    let result = action();
    event(
        label,
        serde_json::json!({"ms": started.elapsed().as_secs_f64() * 1000.0}),
    );
    result
}

pub(super) fn startup() {
    event("rust_start", serde_json::json!({"version": super::VERSION}));
}

pub(super) async fn sample_ui() {
    if event_path().is_none() {
        return;
    }
    let auto_scroll = std::env::var("PIRATE_CINEMA_TEST_SCROLL").is_ok_and(|value| value == "1");
    if std::env::var("PIRATE_CINEMA_TEST_BACKWARD_SEEK").as_deref() == Ok("1") {
        spawn(async {
            let _ = document::eval(
                r#"for (let i = 0; i < 80; i++) {
                    const owned = Array.from(document.querySelectorAll('h1'))
                        .some(heading => heading.textContent.trim() === 'Owned QA fixture');
                    const watch = document.querySelector('.detail-actions button.primary:not(:disabled)');
                    if (owned && watch) {
                        watch.click();
                        break;
                    }
                    await new Promise(resolve => setTimeout(resolve, 250));
                }"#,
            )
            .await;
        });
    }
    let script = format!(
        "const autoScroll = {auto_scroll};\n{}",
        include_str!("../../../assets/linux-diagnostics.js")
    );
    event("ui_eval_started", serde_json::json!({}));
    let mut eval = document::eval(&script);
    while let Ok(sample) = eval.recv::<serde_json::Value>().await {
        event("webview_timing", sample);
    }
    event("ui_eval_closed", serde_json::json!({}));
}
