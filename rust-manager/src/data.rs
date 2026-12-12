use crate::winapi;
use std::{collections::HashSet, sync::{Arc, Mutex}};
use std::{collections::{HashMap, VecDeque}, time::Instant};
use sysinfo::{Disks, Networks, Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind, Users};

pub const HISTORY: usize = 60;

#[derive(Clone)]
pub struct Proc {
    pub pid: u32,
    pub name: String,
    pub cpu: f32,
    pub mem: u64,
    pub disk: f64,
    pub user: String,
    pub status: String,
    pub exe: String,
    pub count: u32,
    pub label: String,
}

pub struct Monitor {
    sys: System,
    nets: Networks,
    users: Users,
    desc: Arc<Mutex<HashMap<String, String>>>,
    queued: HashSet<String>,
    pub history: std::collections::HashMap<String, (f64, u64)>,
    last: Instant,
    pub procs: Vec<Proc>,
    pub cpu: VecDeque<f32>,
    pub ram: VecDeque<f32>,
    pub used_mem: u64,
    pub total_mem: u64,
    pub down: VecDeque<f32>,
    pub up: VecDeque<f32>,
    pub io: VecDeque<f32>,
    pub cores: Vec<f32>,
    pub disks: Disks,
    pub brand: String,
    pub mhz: u64,
    pub swap: (u64, u64),
    pub io_read: f64,
    pub io_write: f64,
}

impl Monitor {
    pub fn new() -> Self {
        let mut m = Self {
            sys: System::new(),
            nets: Networks::new_with_refreshed_list(),
            users: Users::new_with_refreshed_list(),
            desc: Default::default(),
            queued: HashSet::new(),
            history: Default::default(),
            last: Instant::now(),
            procs: Vec::new(),
            cpu: VecDeque::from(vec![0.0; HISTORY]),
            ram: VecDeque::from(vec![0.0; HISTORY]),
            used_mem: 0,
            total_mem: 1,
            down: VecDeque::from(vec![0.0; HISTORY]),
            up: VecDeque::from(vec![0.0; HISTORY]),
            io: VecDeque::from(vec![0.0; HISTORY]),
            cores: Vec::new(),
            disks: Disks::new_with_refreshed_list(),
            brand: String::new(),
            mhz: 0,
            swap: (0, 0),
            io_read: 0.0,
            io_write: 0.0,
        };
        m.refresh();
        m
    }

    pub fn refresh(&mut self) {
        // Chỉ làm mới những gì cần hiển thị để tiết kiệm CPU/RAM
        self.sys.refresh_cpu_all();
        self.disks.refresh(true);
        self.sys.refresh_memory();
        let kind = ProcessRefreshKind::nothing().with_cpu().with_memory().with_disk_usage()
            .with_exe(UpdateKind::OnlyIfNotSet).with_user(UpdateKind::OnlyIfNotSet);
        self.sys.refresh_processes_specifics(ProcessesToUpdate::All, true, kind);
        self.nets.refresh(true);

        let secs = self.last.elapsed().as_secs_f64().max(0.2);
        self.last = Instant::now();
        let cores = self.sys.cpus().len().max(1) as f32;

        // Mô tả file .exe được nạp ở luồng nền để không làm chậm giao diện
        let desc = self.desc.clone();
        let cache = desc.lock().unwrap();
        let mut missing: Vec<String> = Vec::new();
        self.procs.clear();
        self.procs.extend(self.sys.processes().iter().map(|(pid, p)| {
            let d = p.disk_usage();
            let name = p.name().to_string_lossy().into_owned();
            let h = self.history.entry(name.clone()).or_default();
            h.0 += p.cpu_usage() as f64 / 100.0 * secs;
            h.1 += d.read_bytes + d.written_bytes;
            let exe = p.exe().map(|e| e.display().to_string()).unwrap_or_default();
            let label = match cache.get(&exe) {
                Some(d) if !d.is_empty() => d.clone(),
                Some(_) => name.clone(),
                None => {
                    if !exe.is_empty() && self.queued.insert(exe.clone()) { missing.push(exe.clone()); }
                    name.clone()
                }
            };
            Proc {
                user: p.user_id().and_then(|u| self.users.get_user_by_id(u))
                    .map_or("SYSTEM / khác".into(), |u| u.name().to_string()),
                status: p.status().to_string(),
                exe: p.exe().map(|e| e.display().to_string()).unwrap_or_default(),
                count: 1,
                label,
                pid: pid.as_u32(),
                name,
                cpu: p.cpu_usage() / cores,
                mem: winapi::private_ws(pid.as_u32()).unwrap_or_else(|| p.memory()),
                disk: (d.read_bytes + d.written_bytes) as f64 / secs,
            }
        }));
        drop(cache);
        if !missing.is_empty() {
            std::thread::spawn(move || {
                for exe in missing {
                    let d = winapi::file_description(&exe).unwrap_or_default();
                    desc.lock().unwrap().insert(exe, d);
                }
            });
        }

        self.used_mem = self.sys.used_memory();
        self.total_mem = self.sys.total_memory().max(1);
        let (rx, tx) = self.nets.iter().fold((0, 0), |a, (_, n)| (a.0 + n.received(), a.1 + n.transmitted()));
        push(&mut self.down, (rx as f64 / secs) as f32);
        push(&mut self.up, (tx as f64 / secs) as f32);
        push(&mut self.io, self.procs.iter().map(|p| p.disk).sum::<f64>() as f32);
        self.cores = self.sys.cpus().iter().map(|c| c.cpu_usage()).collect();
        if let Some(c) = self.sys.cpus().first() {
            self.brand = c.brand().trim().to_string();
            self.mhz = c.frequency();
        }
        self.swap = (self.sys.used_swap(), self.sys.total_swap());
        let (r, w) = self.sys.processes().values().fold((0, 0), |a, p| {
            let d = p.disk_usage();
            (a.0 + d.read_bytes, a.1 + d.written_bytes)
        });
        self.io_read = r as f64 / secs;
        self.io_write = w as f64 / secs;
        push(&mut self.cpu, self.sys.global_cpu_usage());
        push(&mut self.ram, self.used_mem as f32 / self.total_mem as f32 * 100.0);
    }

    pub fn kill(&self, pid: u32) -> bool {
        self.sys.process(Pid::from_u32(pid)).is_some_and(|p| p.kill())
    }
}

fn push(q: &mut VecDeque<f32>, v: f32) {
    q.pop_front();
    q.push_back(v);
}
