//! Background worker: all Win32 scanning and termination happen here so the
//! UI thread never blocks.

use super::model::{
    ScanOptions, TaskOutcome, TaskRequest, TaskSummary, WorkerCommand, WorkerEvent,
};
use super::safety::SafetyContext;
use super::scan::Scanner;
use super::terminate;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::{self, JoinHandle};

pub struct WorkerHandle {
    commands: Sender<WorkerCommand>,
    events: Receiver<WorkerEvent>,
    join: Option<JoinHandle<()>>,
}

impl WorkerHandle {
    pub fn spawn(ctx: egui::Context) -> Result<Self, String> {
        let (command_tx, command_rx) = mpsc::channel::<WorkerCommand>();
        let (event_tx, event_rx) = mpsc::channel::<WorkerEvent>();

        let join = thread::Builder::new()
            .name("endtask-worker".to_owned())
            .spawn(move || worker_loop(command_rx, event_tx, ctx))
            .map_err(|e| {
                tr_format!(
                    "Không khởi động được luồng xử lý nền · {e}",
                    "Could not start the background worker · {e}"
                )
            })?;

        Ok(Self {
            commands: command_tx,
            events: event_rx,
            join: Some(join),
        })
    }

    pub fn request_scan(&self, options: ScanOptions) {
        let _ = self.commands.send(WorkerCommand::Scan(options));
    }

    pub fn run_task(&self, request: TaskRequest) {
        let _ = self.commands.send(WorkerCommand::Run(request));
    }

    pub fn drain(&self) -> Vec<WorkerEvent> {
        let mut events = Vec::new();
        while let Ok(event) = self.events.try_recv() {
            events.push(event);
        }
        events
    }
}

impl Drop for WorkerHandle {
    fn drop(&mut self) {
        let _ = self.commands.send(WorkerCommand::Shutdown);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

fn worker_loop(commands: Receiver<WorkerCommand>, events: Sender<WorkerEvent>, ctx: egui::Context) {
    let com = unsafe {
        windows::Win32::System::Com::CoInitializeEx(
            None,
            windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
        )
        .is_ok()
    };

    let mut scanner = Scanner::new();
    while let Ok(command) = commands.recv() {
        match command {
            WorkerCommand::Shutdown => break,
            WorkerCommand::Scan(options) => {
                let event = match scanner.scan(options) {
                    Ok(snapshot) => WorkerEvent::Snapshot(Box::new(snapshot)),
                    Err(e) => WorkerEvent::ScanFailed(e),
                };
                if events.send(event).is_err() {
                    break;
                }
            }
            WorkerCommand::Run(request) => {
                run_request(&request, &SafetyContext::new(), &events, &ctx)
            }
        }
        ctx.request_repaint();
    }
    if com {
        unsafe {
            windows::Win32::System::Com::CoUninitialize();
        }
    }
}

fn run_request(
    request: &TaskRequest,
    safety: &SafetyContext,
    events: &Sender<WorkerEvent>,
    ctx: &egui::Context,
) {
    let total = request.items.len();
    let mut summary = TaskSummary {
        skipped: request.skipped,
        ..Default::default()
    };

    for (index, item) in request.items.iter().enumerate() {
        let _ = events.send(WorkerEvent::TaskProgress {
            done: index,
            total,
            name: item.name.clone(),
        });

        ctx.request_repaint();
        let outcome = terminate::perform(item, request.kind, safety);

        match &outcome {
            TaskOutcome::Ended | TaskOutcome::Closed => summary.success += 1,
            TaskOutcome::NotRunning => summary.skipped += 1,
            TaskOutcome::Failed(_) => summary.failed += 1,
            TaskOutcome::Skipped(_) => summary.skipped += 1,
        }

        let _ = events.send(WorkerEvent::TaskItemDone {
            key: item.key.clone(),
            name: item.name.clone(),
            outcome,
        });
    }

    let _ = events.send(WorkerEvent::TaskProgress {
        done: total,
        total,
        name: String::new(),
    });
    let _ = events.send(WorkerEvent::TaskFinished {
        kind: request.kind,
        ended: summary.success,
        failed: summary.failed,
        skipped: summary.skipped,
    });
}
