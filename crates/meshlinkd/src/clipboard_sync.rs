//! Polls the local clipboard and reports content that changed locally.
//!
//! Remote writes mark the content as already seen so the watcher does not
//! echo it back to the sender.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::Result;
use meshlink_clipboard::Content;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

struct State {
    last_seq: Option<u32>,
    last_digest: Option<[u8; 32]>,
    generation: u64,
}

pub struct Watch {
    state: Arc<Mutex<State>>,
    io: Arc<Mutex<()>>,
    task: JoinHandle<()>,
}

impl Drop for Watch {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// Start watching the clipboard. The current value is treated as the
/// baseline and is not sent.
pub fn spawn() -> (mpsc::UnboundedReceiver<Content>, Watch) {
    let state = Arc::new(Mutex::new(State {
        last_seq: None,
        last_digest: None,
        generation: 0,
    }));
    let io = Arc::new(Mutex::new(()));
    {
        let _guard = io.lock().expect("clipboard io");
        if let Ok(Some(content)) = meshlink_clipboard::read() {
            if let Ok(mut state) = state.lock() {
                state.last_digest = Some(content.digest());
            }
        }
        if let Ok(mut state) = state.lock() {
            state.last_seq = meshlink_clipboard::change_count();
        }
    }

    let (tx, rx) = mpsc::unbounded_channel();
    let task_state = Arc::clone(&state);
    let task_io = Arc::clone(&io);
    let task = tokio::spawn(async move {
        let mut ticker = tokio::time::interval(Duration::from_millis(500));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            ticker.tick().await;
            if tx.is_closed() {
                break;
            }
            let seq = meshlink_clipboard::change_count();
            if let Some(seq) = seq {
                if let Ok(state) = task_state.lock() {
                    if state.last_seq == Some(seq) {
                        continue;
                    }
                }
            }
            let generation = task_state
                .lock()
                .map(|state| state.generation)
                .unwrap_or_default();
            let read_io = Arc::clone(&task_io);
            let read = tokio::task::spawn_blocking(move || {
                let _guard = read_io.lock().expect("clipboard io");
                meshlink_clipboard::read()
            })
            .await;
            let content = match read {
                Ok(Ok(Some(content))) => content,
                _ => {
                    if let Ok(mut state) = task_state.lock() {
                        state.last_seq = seq;
                    }
                    continue;
                }
            };
            let digest = content.digest();
            let mut changed = false;
            if let Ok(mut state) = task_state.lock() {
                if state.generation != generation {
                    continue;
                }
                if state.last_digest != Some(digest) {
                    state.last_digest = Some(digest);
                    state.last_seq = seq;
                    changed = true;
                } else {
                    state.last_seq = seq;
                }
            }
            if changed && tx.send(content).is_err() {
                break;
            }
        }
    });

    (rx, Watch { state, io, task })
}

impl Watch {
    /// Write remote content and mark it as already seen.
    pub async fn write_remote(&self, content: Content) -> Result<()> {
        let io = Arc::clone(&self.io);
        let state = Arc::clone(&self.state);
        tokio::task::spawn_blocking(move || -> Result<()> {
            let _guard = io.lock().expect("clipboard io");
            meshlink_clipboard::write(&content)?;
            if let Ok(mut state) = state.lock() {
                state.last_digest = Some(content.digest());
                state.last_seq = meshlink_clipboard::change_count();
                state.generation = state.generation.wrapping_add(1);
            }
            Ok(())
        })
        .await??;
        Ok(())
    }
}
