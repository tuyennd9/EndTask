//! Keep UI-triggered disk, registry and shell operations out of egui passes.
//! Serial execution preserves the order of settings writes, including at exit.
use crate::{
    hotkeys::{self, HotkeyHandle},
    settings::{HotkeyConfig, Settings, SettingsStore},
    windows,
};
use std::{
    path::PathBuf,
    sync::mpsc::{self, Receiver, Sender},
    thread,
};

pub enum Job {
    Save(Settings),
    Startup(bool),
    Reveal(PathBuf),
    Register(HotkeyConfig),
    Version,
}
pub enum Update {
    Error(String),
    StartupFailed(bool, String),
    Shortcut(HotkeyHandle),
    Version(String),
}

pub struct Jobs {
    sender: Option<Sender<Job>>,
    updates: Receiver<Update>,
    thread: Option<thread::JoinHandle<()>>,
}

impl Jobs {
    pub fn new(ctx: egui::Context) -> Result<Self, String> {
        let (sender, rx) = mpsc::channel();
        let (tx, updates) = mpsc::channel();
        let thread = thread::Builder::new()
            .name("endtask-ui-jobs".into())
            .spawn(move || {
                let store = SettingsStore::new();
                for job in rx {
                    let response = match job {
                        Job::Save(settings) => store.save(&settings).err().map(|e| {
                            Update::Error(tr_format!(
                                "Không lưu được cài đặt · {e}",
                                "Could not save settings · {e}"
                            ))
                        }),
                        Job::Startup(enabled) => windows::set_start_with_windows(enabled)
                            .err()
                            .map(|e| Update::StartupFailed(enabled, e)),
                        Job::Reveal(path) => {
                            windows::reveal_in_explorer(&path).err().map(Update::Error)
                        }
                        Job::Register(config) => {
                            Some(Update::Shortcut(hotkeys::register(config, ctx.clone())))
                        }
                        Job::Version => Some(Update::Version(windows::windows_version_label())),
                    };
                    if let Some(update) = response {
                        if tx.send(update).is_err() {
                            break;
                        }
                        ctx.request_repaint();
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Self {
            sender: Some(sender),
            updates,
            thread: Some(thread),
        })
    }
    pub fn send(&self, job: Job) {
        if let Some(sender) = &self.sender {
            let _ = sender.send(job);
        }
    }
    pub fn next(&self) -> Option<Update> {
        self.updates.try_recv().ok()
    }
}
impl Drop for Jobs {
    fn drop(&mut self) {
        self.sender.take();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
