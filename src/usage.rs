//! Sample only CivilCAD's process, off the UI thread.
use std::{
    sync::mpsc::{self, Receiver},
    time::Duration,
};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

#[derive(Default)]
pub struct Usage {
    updates: Option<Receiver<String>>,
    pub label: String,
}
impl Usage {
    pub fn start(&mut self, wake: rune::Waker) {
        let (tx, rx) = mpsc::sync_channel(1);
        self.updates = Some(rx);
        std::thread::spawn(move || {
            let pid = Pid::from_u32(std::process::id());
            let mut system = System::new();
            let refresh = ProcessRefreshKind::nothing().with_cpu().with_memory();
            loop {
                system.refresh_processes_specifics(ProcessesToUpdate::Some(&[pid]), true, refresh);
                let Some(p) = system.process(pid) else { break };
                let usage = format!(
                    "CPU {:.1}%    RAM {:.0} MB",
                    p.cpu_usage(),
                    p.memory() as f64 / 1_000_000.
                );
                if tx.send(usage).is_err() {
                    break;
                }
                wake();
                std::thread::sleep(Duration::from_secs(1));
            }
        });
    }
    pub fn poll(&mut self) -> bool {
        if let Some(rx) = &self.updates
            && let Ok(label) = rx.try_recv()
            && self.label != label
        {
            self.label = label;
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sample_wakes_the_window_and_reports_resident_memory() {
        let (tx, rx) = mpsc::channel();
        let mut usage = Usage::default();
        usage.start(std::sync::Arc::new(move || {
            let _ = tx.send(());
        }));
        rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(usage.poll());
        assert!(usage.label.starts_with("CPU "));
        assert!(usage.label.contains("RAM "));
        assert!(!usage.label.ends_with("RAM 0 MB"));
    }
}
