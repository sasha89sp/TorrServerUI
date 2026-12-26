//! Non-blocking background file writer for `torrserver-ui.log` and `activity-ring.jsonl`.
//! Prevents synchronous disk I/O from stalling UI clicks or metadata rating bursts.

use std::path::PathBuf;
use std::sync::mpsc::{self, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use crate::backend::activity::TauriActivityEvent;
use crate::backend::activity_store::{append_ring_jsonl_sync, append_text_log_rotated_sync};

enum WriterMsg {
    Write {
        userdata_dir: PathBuf,
        ev: TauriActivityEvent,
    },
    Flush(mpsc::SyncSender<()>),
}

static WRITER_TX: OnceLock<Mutex<Sender<WriterMsg>>> = OnceLock::new();

fn writer_tx() -> &'static Mutex<Sender<WriterMsg>> {
    WRITER_TX.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<WriterMsg>();
        let _ = std::thread::Builder::new()
            .name("asrx-log-writer".into())
            .spawn(move || {
                while let Ok(msg) = rx.recv() {
                    match msg {
                        WriterMsg::Write { userdata_dir, ev } => {
                            append_text_log_rotated_sync(&userdata_dir, &ev);
                            append_ring_jsonl_sync(&userdata_dir, &ev);
                        }
                        WriterMsg::Flush(ack) => {
                            let _ = ack.send(());
                        }
                    }
                }
            });
        Mutex::new(tx)
    })
}

pub fn enqueue_activity_write(userdata_dir: PathBuf, ev: TauriActivityEvent, _urgent: bool) {
    let sent = writer_tx()
        .lock()
        .map(|tx| tx.send(WriterMsg::Write { userdata_dir: userdata_dir.clone(), ev: ev.clone() }).is_ok())
        .unwrap_or(false);
    if !sent {
        append_text_log_rotated_sync(&userdata_dir, &ev);
        append_ring_jsonl_sync(&userdata_dir, &ev);
    }
}

pub fn flush_activity_writer() {
    let Some(lock) = WRITER_TX.get() else {
        return;
    };
    let (ack_tx, ack_rx) = mpsc::sync_channel::<()>(1);
    if let Ok(tx) = lock.lock() {
        let _ = tx.send(WriterMsg::Flush(ack_tx));
    }
    let _ = ack_rx.recv_timeout(Duration::from_millis(600));
}
