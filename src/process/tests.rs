use super::*;
use std::process::{Child, Command};
use std::time::{Duration, Instant};
use windows::{
    core::w,
    Win32::{System::Com::*, UI::WindowsAndMessaging::*},
};

#[test]
#[ignore = "Only launched as a separate process by the integration test"]
fn fixture() {
    if std::env::var_os("ENDTASK_FIXTURE").is_none() {
        return;
    }
    unsafe {
        let hwnd = CreateWindowExW(
            WS_EX_NOACTIVATE,
            w!("STATIC"),
            w!("EndTask test fixture"),
            WS_OVERLAPPEDWINDOW,
            0,
            0,
            180,
            90,
            None,
            None,
            None,
            None,
        )
        .unwrap();
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        let started = Instant::now();
        while IsWindow(Some(hwnd)).as_bool() && started.elapsed() < Duration::from_secs(20) {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&msg);
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

struct Fixture(Child);
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn verified_disposable_window() {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
    }
    let mut scanner = scan::Scanner::new();
    for kind in [TaskKind::Close, TaskKind::End] {
        let mut child = Fixture(
            Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "process::tests::fixture", "--ignored"])
                .env("ENDTASK_FIXTURE", "1")
                .spawn()
                .unwrap(),
        );
        let pid = child.0.id();
        let start = Instant::now();
        while !scan::visible_windows().iter().any(|(_, p)| *p == pid) {
            assert!(
                start.elapsed() < Duration::from_secs(5),
                "test window missing"
            );
            std::thread::sleep(Duration::from_millis(20));
        }
        let snapshot = scanner
            .scan(ScanOptions {
                ram: true,
                cpu: true,
                ..Default::default()
            })
            .unwrap();
        assert!(snapshot
            .apps
            .iter()
            .all(|a| a.targets.iter().all(|t| t.pid != std::process::id())));
        let app = snapshot
            .apps
            .into_iter()
            .find(|a| a.targets.iter().any(|t| t.pid == pid))
            .expect("fixture must pass safety checks");
        let target = app.targets.into_iter().find(|t| t.pid == pid).unwrap();
        assert_eq!(
            target.path,
            crate::utils::normalized_path(&std::env::current_exe().unwrap())
        );
        let mut item = TaskItem {
            key: app.key,
            name: app.name,
            targets: vec![target],
        };
        let safety = safety::SafetyContext::new();
        item.targets[0].creation_time += 1;
        assert!(matches!(
            terminate::perform(&item, kind, &safety),
            TaskOutcome::Skipped(_)
        ));
        item.targets[0].creation_time -= 1;
        assert!(child.0.try_wait().unwrap().is_none());
        let original = item.targets[0].path.clone();
        item.targets[0].path = "mismatch.exe".to_owned();
        assert!(matches!(
            terminate::perform(&item, kind, &safety),
            TaskOutcome::Skipped(_)
        ));
        item.targets[0].path = original;
        let outcome = terminate::perform(&item, kind, &safety);
        assert!(
            matches!(outcome, TaskOutcome::Closed | TaskOutcome::Ended),
            "{outcome:?}"
        );
        while child.0.try_wait().unwrap().is_none() {
            assert!(start.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    unsafe {
        CoUninitialize();
    }
}

#[test]
fn worker_reports_progress_for_verified_batch() {
    let worker = WorkerHandle::spawn(egui::Context::default()).unwrap();
    let mut children: Vec<_> = (0..2)
        .map(|_| {
            Fixture(
                Command::new(std::env::current_exe().unwrap())
                    .args(["--exact", "process::tests::fixture", "--ignored"])
                    .env("ENDTASK_FIXTURE", "1")
                    .spawn()
                    .unwrap(),
            )
        })
        .collect();
    let start = Instant::now();
    while !children.iter().all(|c| {
        scan::visible_windows()
            .iter()
            .any(|(_, pid)| *pid == c.0.id())
    }) {
        assert!(start.elapsed() < Duration::from_secs(5));
        std::thread::sleep(Duration::from_millis(20));
    }
    worker.request_scan(ScanOptions::default());
    let snapshot = loop {
        if let Some(WorkerEvent::Snapshot(s)) = worker.drain().pop() {
            break s;
        }
        assert!(start.elapsed() < Duration::from_secs(7));
        std::thread::sleep(Duration::from_millis(20));
    };
    let group = snapshot
        .apps
        .iter()
        .find(|a| {
            children
                .iter()
                .all(|c| a.targets.iter().any(|t| t.pid == c.0.id()))
        })
        .unwrap();
    assert!(group.window_count >= 2);
    // Only pass handles for the two fixture PIDs, even if other tests run concurrently.
    let items = children
        .iter()
        .map(|child| {
            let t = group
                .targets
                .iter()
                .find(|t| t.pid == child.0.id())
                .unwrap();
            assert_eq!(
                t.path,
                crate::utils::normalized_path(&std::env::current_exe().unwrap())
            );
            TaskItem {
                key: t.pid.to_string(),
                name: "Fixture".into(),
                targets: vec![t.clone()],
            }
        })
        .collect();
    worker.run_task(TaskRequest {
        kind: TaskKind::End,
        items,
        skipped: 1,
    });
    let mut progress = vec![];
    'wait: loop {
        for e in worker.drain() {
            match e {
                WorkerEvent::TaskProgress { done, total, .. } => progress.push((done, total)),
                WorkerEvent::TaskFinished {
                    ended,
                    failed,
                    skipped,
                    ..
                } => {
                    assert_eq!((ended, failed, skipped), (2, 0, 1));
                    break 'wait;
                }
                _ => {}
            }
        }
        assert!(start.elapsed() < Duration::from_secs(12));
        std::thread::sleep(Duration::from_millis(15));
    }
    assert_eq!(progress, [(0, 2), (1, 2), (2, 2)]);
    for child in &mut children {
        assert!(child.0.try_wait().unwrap().is_some());
    }
}
