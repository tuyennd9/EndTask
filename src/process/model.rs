//! Data passed between the UI thread and the background scanner.

use std::path::PathBuf;
use std::sync::Arc;

/// Raw RGBA icon pixels, uploaded to a texture on the UI thread.
#[derive(Clone, Debug)]
pub struct AppIcon {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

/// A single process that belongs to an application.
///
/// The creation time and normalized path are used to verify the identity
/// again immediately before the process is terminated.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcessTarget {
    pub pid: u32,
    pub creation_time: u64,
    pub path: String,
    pub app_id: Option<String>,
}

/// One application row in the list.
#[derive(Clone, Debug)]
pub struct AppEntry {
    /// Stable grouping key (`path:...` or `aumid:...`).
    pub key: String,
    pub name: String,
    pub exe_path: PathBuf,
    pub exe_name: String,
    pub aumid: Option<String>,
    pub targets: Vec<ProcessTarget>,
    pub window_count: usize,
    pub not_responding: bool,
    pub memory_bytes: u64,
    pub cpu_percent: f32,
    pub background: bool,
    pub icon: Option<Arc<AppIcon>>,
}

impl AppEntry {
    pub fn pid(&self) -> u32 {
        self.targets.first().map(|t| t.pid).unwrap_or(0)
    }

    pub fn process_count(&self) -> usize {
        self.targets.len()
    }

    pub fn memory_label(&self) -> String {
        crate::utils::format_bytes(self.memory_bytes)
    }

    pub fn cpu_label(&self) -> String {
        crate::utils::format_cpu(self.cpu_percent)
    }
}

/// Result of one window scan.
#[derive(Clone, Debug)]
pub struct Snapshot {
    pub apps: Vec<AppEntry>,
    pub window_count: usize,
    pub scan_ms: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskKind {
    End,
    Close,
}

/// A request to end or close one application.
#[derive(Clone, Debug)]
pub struct TaskItem {
    pub key: String,
    pub name: String,
    pub targets: Vec<ProcessTarget>,
}

/// All items in one user action, used for progress and the final summary.
#[derive(Clone, Debug)]
pub struct TaskRequest {
    pub skipped: usize,
    pub kind: TaskKind,
    pub items: Vec<TaskItem>,
}

#[derive(Clone, Debug)]
pub enum TaskOutcome {
    Ended,
    Closed,
    NotRunning,
    Failed(String),
    Skipped(String),
}

impl TaskOutcome {
    pub fn message(&self) -> String {
        match self {
            Self::Ended => tr!("Đã kết thúc", "Ended").to_owned(),
            Self::Closed => tr!("Đã gửi yêu cầu đóng", "Close request sent").to_owned(),
            Self::NotRunning => tr!("Ứng dụng đã thoát", "Already exited").to_owned(),
            Self::Failed(msg) => msg.clone(),
            Self::Skipped(msg) => msg.clone(),
        }
    }
}

/// Options that change what one scan collects.
#[derive(Clone, Copy, Debug)]
pub struct ScanOptions {
    pub icons: bool,
    pub ram: bool,
    pub cpu: bool,
    pub background: bool,
}

impl Default for ScanOptions {
    fn default() -> Self {
        Self {
            icons: true,
            ram: false,
            cpu: false,
            background: false,
        }
    }
}

#[derive(Clone, Debug)]
pub enum WorkerCommand {
    Scan(ScanOptions),
    Run(TaskRequest),
    Shutdown,
}

#[derive(Clone, Debug)]
pub enum WorkerEvent {
    Snapshot(Box<Snapshot>),
    ScanFailed(String),
    TaskProgress {
        done: usize,
        total: usize,
        name: String,
    },
    TaskItemDone {
        key: String,
        name: String,
        outcome: TaskOutcome,
    },
    TaskFinished {
        kind: TaskKind,
        ended: usize,
        failed: usize,
        skipped: usize,
    },
}

/// Summary used by the toast after an action.
#[derive(Clone, Debug, Default)]
pub struct TaskSummary {
    pub success: usize,
    pub failed: usize,
    pub skipped: usize,
}
