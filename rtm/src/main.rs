#![cfg_attr(windows, windows_subsystem = "windows")]
use slint::{ModelRc, SharedString, VecModel, Weak};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use sysinfo::{Disks, Networks, Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind, Users};

slint::include_modules!();

#[derive(Default)]
struct Shared {
    tab: i32,
    col: i32,
    desc: bool,
    filter: String,
    interval: u64,
    acts: Vec<(String, i32)>,
}

struct Item {
    row: TRow,
    n: [f64; 6],
}

fn it(c: Vec<String>, n: [f64; 6], key: i32) -> Item {
    let g = |i: usize| -> SharedString { c.get(i).cloned().unwrap_or_default().into() };
    Item { row: TRow { c0: g(0), c1: g(1), c2: g(2), c3: g(3), c4: g(4), c5: g(5), key, ..Default::default() }, n }
}
impl Item {
    fn heat(mut self, a: f32, b: f32, c: f32) -> Self { self.row.h2 = a; self.row.h3 = b; self.row.h4 = c; self }
}
fn hc(c: f32) -> f32 { if c <= 0.05 { 0.1 } else if c < 1.0 { 0.3 } else if c < 5.0 { 0.55 } else if c < 25.0 { 0.8 } else { 1.0 } }
fn hm(b: u64) -> f32 { let m = b as f32 / 1048576.0; if m < 50.0 { 0.1 } else if m < 200.0 { 0.3 } else if m < 500.0 { 0.55 } else if m < 1000.0 { 0.8 } else { 1.0 } }
fn hd(m: f32) -> f32 { if m <= 0.0 { 0.1 } else if m < 1.0 { 0.3 } else if m < 10.0 { 0.6 } else { 1.0 } }
fn sect(t: String, k: i32) -> TRow { TRow { c0: t.into(), key: k, kind: 1, ..Default::default() } }
fn pf(name: &str, sub: String, path: String, model: String, st: [(&str, String); 4], detail: String) -> Perf {
    let [(l1, v1), (l2, v2), (l3, v3), (l4, v4)] = st;
    Perf { name: name.into(), sub: sub.into(), path: path.into(), model: model.into(), l1: l1.into(), v1: v1.into(), l2: l2.into(), v2: v2.into(), l3: l3.into(), v3: v3.into(), l4: l4.into(), v4: v4.into(), detail: detail.into() }
}

fn finish(mut v: Vec<Item>, col: usize, desc: bool, f: &str) -> Vec<TRow> {
    let f = f.to_lowercase();
    v.retain(|i| f.is_empty() || i.row.c0.to_lowercase().contains(&f));
    v.sort_by(|a, b| {
        let o = if col == 0 {
            a.row.c0.to_lowercase().cmp(&b.row.c0.to_lowercase())
        } else {
            a.n[col].partial_cmp(&b.n[col]).unwrap_or(std::cmp::Ordering::Equal)
        };
        if desc { o.reverse() } else { o }
    });
    v.into_iter().map(|i| i.row).collect()
}

fn fmt_mb(b: u64) -> String {
    let m = b as f64 / 1048576.0;
    if m >= 1024.0 { format!("{:.1} GB", m / 1024.0) } else { format!("{:.1} MB", m) }
}
fn hms(ms: u64) -> String {
    let s = ms / 1000;
    format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}
fn rate(b: f32) -> String {
    if b >= 1048576.0 { format!("{:.1} MB/s", b / 1048576.0) } else { format!("{:.0} KB/s", b / 1024.0) }
}
fn path(h: &VecDeque<f32>, max: f32) -> String {
    let mut s = String::from("M 0 100");
    for (i, v) in h.iter().enumerate() {
        s += &format!(" L {} {:.1}", i, 100.0 - (v / max * 100.0).min(100.0));
    }
    s + &format!(" L {} 100 Z", h.len().max(1) - 1)
}

// ---------- App history (persisted CPU time per exe) ----------
fn hpath() -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or(".".into())).join("rtm_history.tsv")
}
fn load_hist() -> HashMap<String, u64> {
    std::fs::read_to_string(hpath()).unwrap_or_default().lines()
        .filter_map(|l| { let (n, v) = l.rsplit_once('\t')?; Some((n.to_string(), v.parse().ok()?)) })
        .collect()
}
fn save_hist(h: &HashMap<String, u64>) {
    let s: String = h.iter().map(|(n, v)| format!("{n}\t{v}\n")).collect();
    let _ = std::fs::write(hpath(), s);
}

// ---------- Windows-only: services, startup, working-set trim ----------
fn trim() {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::System::{ProcessStatus::K32EmptyWorkingSet, Threading::GetCurrentProcess};
        let _ = K32EmptyWorkingSet(GetCurrentProcess());
    }
}

#[cfg(windows)]
fn list_services() -> Vec<(String, String, u32, u32)> {
    use windows::core::PCWSTR;
    use windows::Win32::System::Services::*;
    let mut out = vec![];
    unsafe {
        let Ok(scm) = OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), SC_MANAGER_ENUMERATE_SERVICE) else { return out };
        let (mut need, mut n, mut resume) = (0u32, 0u32, 0u32);
        let _ = EnumServicesStatusExW(scm, SC_ENUM_PROCESS_INFO, SERVICE_WIN32, SERVICE_STATE_ALL, None, &mut need, &mut n, Some(&mut resume), PCWSTR::null());
        let mut buf = vec![0u64; need as usize / 8 + 32]; // u64 => 8-byte aligned
        let bytes = std::slice::from_raw_parts_mut(buf.as_mut_ptr() as *mut u8, buf.len() * 8);
        resume = 0;
        if EnumServicesStatusExW(scm, SC_ENUM_PROCESS_INFO, SERVICE_WIN32, SERVICE_STATE_ALL, Some(bytes), &mut need, &mut n, Some(&mut resume), PCWSTR::null()).is_ok() {
            let p = buf.as_ptr() as *const ENUM_SERVICE_STATUS_PROCESSW;
            for i in 0..n as usize {
                let s = &*p.add(i);
                out.push((
                    s.lpServiceName.to_string().unwrap_or_default(),
                    s.lpDisplayName.to_string().unwrap_or_default(),
                    s.ServiceStatusProcess.dwProcessId,
                    s.ServiceStatusProcess.dwCurrentState.0,
                ));
            }
        }
        let _ = CloseServiceHandle(scm);
    }
    out
}
#[cfg(not(windows))]
fn list_services() -> Vec<(String, String, u32, u32)> { vec![] }

fn svc_ctl(a: &str, n: &str) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let cmd = match a { "start" => "Start-Service", "stop" => "Stop-Service -Force", _ => "Restart-Service -Force" };
        let _ = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", &format!("{cmd} -Name '{n}'")])
            .creation_flags(0x0800_0000)
            .spawn();
    }
    #[cfg(not(windows))]
    let _ = (a, n);
}

#[cfg(windows)]
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
#[cfg(windows)]
const APPR: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

#[cfg(windows)]
fn startup_list() -> Vec<(String, String, bool)> {
    use winreg::{enums::*, RegKey};
    let mut v = vec![];
    for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        let r = RegKey::predef(root);
        let Ok(run) = r.open_subkey(RUN) else { continue };
        let ap = r.open_subkey(APPR).ok();
        for (n, _) in run.enum_values().flatten() {
            let cmd: String = run.get_value(&n).unwrap_or_default();
            let en = ap.as_ref().and_then(|k| k.get_raw_value(&n).ok())
                .map_or(true, |x| x.bytes.first().map_or(true, |b| b % 2 == 0));
            v.push((n, cmd, en));
        }
    }
    v
}
#[cfg(windows)]
fn startup_toggle(name: &str) {
    use winreg::{enums::*, RegKey, RegValue};
    for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        let r = RegKey::predef(root);
        if r.open_subkey(RUN).ok().and_then(|k| k.get_raw_value(name).ok()).is_none() { continue; }
        if let Ok((k, _)) = r.create_subkey(APPR) {
            let on = k.get_raw_value(name).ok().map_or(true, |x| x.bytes.first().map_or(true, |b| b % 2 == 0));
            let mut b = vec![0u8; 12];
            b[0] = if on { 3 } else { 2 };
            let _ = k.set_raw_value(name, &RegValue { bytes: b, vtype: REG_BINARY });
        }
        break;
    }
}
#[cfg(not(windows))]
fn startup_list() -> Vec<(String, String, bool)> { vec![] }
#[cfg(not(windows))]
fn startup_toggle(_: &str) {}

#[cfg(windows)]
fn app_pids() -> HashSet<u32> {
    use windows::Win32::{Foundation::*, UI::WindowsAndMessaging::*};
    unsafe extern "system" fn cb(h: HWND, l: LPARAM) -> BOOL {
        let set = &mut *(l.0 as *mut HashSet<u32>);
        if IsWindowVisible(h).as_bool() && GetWindowTextLengthW(h) > 0
            && GetWindow(h, GW_OWNER).map_or(true, |o| o.0.is_null())
            && (GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0) == 0 {
            let mut pid = 0u32;
            GetWindowThreadProcessId(h, Some(&mut pid));
            set.insert(pid);
        }
        TRUE
    }
    let mut set = HashSet::new();
    unsafe { let _ = EnumWindows(Some(cb), LPARAM(&mut set as *mut _ as isize)); }
    set
}
#[cfg(not(windows))]
fn app_pids() -> HashSet<u32> { HashSet::new() }

#[cfg(windows)]
fn file_desc(path: &std::path::Path) -> Option<String> {
    use std::os::windows::ffi::OsStrExt;
    use windows::{core::PCWSTR, Win32::Storage::FileSystem::*};
    let w: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    unsafe {
        let n = GetFileVersionInfoSizeW(PCWSTR(w.as_ptr()), None);
        if n == 0 { return None; }
        let mut buf = vec![0u8; n as usize];
        GetFileVersionInfoW(PCWSTR(w.as_ptr()), Default::default(), n, buf.as_mut_ptr() as *mut _).ok()?;
        let (mut p, mut l) = (std::ptr::null_mut(), 0u32);
        let q = |sub: &str, p: &mut *mut core::ffi::c_void, l: &mut u32| { let s: Vec<u16> = sub.encode_utf16().chain([0]).collect(); VerQueryValueW(buf.as_ptr() as *const _, PCWSTR(s.as_ptr()), p, l).as_bool() };
        if !q("\\VarFileInfo\\Translation", &mut p, &mut l) || l < 4 { return None; }
        let t = *(p as *const [u16; 2]);
        if !q(&format!("\\StringFileInfo\\{:04x}{:04x}\\FileDescription", t[0], t[1]), &mut p, &mut l) || l == 0 { return None; }
        let s = String::from_utf16_lossy(std::slice::from_raw_parts(p as *const u16, l as usize));
        let s = s.trim_end_matches('\0').trim().to_string();
        if s.is_empty() { None } else { Some(s) }
    }
}
#[cfg(not(windows))]
fn file_desc(_: &std::path::Path) -> Option<String> { None }

// ---------- Sampling thread ----------
fn worker(ui: Weak<MainWindow>, sh: Arc<Mutex<Shared>>) {
    let mut sys = System::new();
    let mut nets = Networks::new_with_refreshed_list();
    let users = Users::new_with_refreshed_list();
    sys.refresh_cpu_all();
    let ncpu = sys.cpus().len().max(1) as f32;
    let kind = ProcessRefreshKind::nothing().with_cpu().with_memory().with_disk_usage().with_user(UpdateKind::OnlyIfNotSet).with_exe(UpdateKind::OnlyIfNotSet);
    let mut h: [VecDeque<f32>; 4] = std::array::from_fn(|_| VecDeque::from(vec![0.0; 60]));
    let mut hist = load_hist();
    let mut names: Vec<String> = vec![];
    let mut descs: HashMap<std::path::PathBuf, String> = HashMap::new();
    let mut tick = 0u64;

    loop {
        let (tab, col, desc, filter, iv, acts) = {
            let mut s = sh.lock().unwrap();
            (s.tab, s.col as usize, s.desc, s.filter.clone(), s.interval.max(200), std::mem::take(&mut s.acts))
        };
        for (a, k) in acts {
            match a.as_str() {
                "kill" => {
                    if let Some(p) = sys.process(Pid::from_u32(k as u32)) {
                        if tab == 0 {
                            let n = p.name().to_owned();
                            for q in sys.processes().values().filter(|q| q.name() == n.as_os_str()) { q.kill(); }
                        } else { p.kill(); }
                    }
                }
                "run" => { let _ = std::process::Command::new("rundll32.exe").args(["shell32.dll,#61"]).spawn(); }
                "toggle" => if let Some(n) = names.get(k as usize) { startup_toggle(n) },
                s => if let Some(n) = names.get(k as usize) { svc_ctl(s, n) },
            }
        }

        sys.refresh_cpu_all();
        sys.refresh_memory();
        nets.refresh(true);
        sys.refresh_processes_specifics(ProcessesToUpdate::All, true, kind);
        let dt = iv as f32 / 1000.0;

        let mut dio = 0u64;
        for p in sys.processes().values() {
            *hist.entry(p.name().to_string_lossy().into_owned()).or_default() += (p.cpu_usage() / 100.0 * iv as f32) as u64;
            let d = p.disk_usage();
            dio += d.read_bytes + d.written_bytes;
        }

        let (rx, tx) = nets.iter().fold((0u64, 0u64), |a, (_, d)| (a.0 + d.received(), a.1 + d.transmitted()));
        let cpu = sys.global_cpu_usage();
        let (used, total) = (sys.used_memory(), sys.total_memory().max(1));
        let mem = used as f32 / total as f32 * 100.0;
        let mbs = dio as f32 / dt / 1048576.0;
        let nbs = (rx + tx) as f32 / dt;
        for (i, v) in [cpu, mem, mbs, nbs].into_iter().enumerate() {
            h[i].pop_front();
            h[i].push_back(v);
        }

        let perf = if tab == 1 {
            let gb = |b: u64| b as f64 / 1073741824.0;
            let dmax = h[2].iter().cloned().fold(1.0, f32::max);
            let nmax = h[3].iter().cloned().fold(1024.0, f32::max);
            let dl = Disks::new_with_refreshed_list();
            let disks = dl.iter().map(|d| format!("{}  {:.0} / {:.0} GB", d.mount_point().display(), gb(d.total_space() - d.available_space()), gb(d.total_space()))).collect::<Vec<_>>().join("\n");
            let c0 = sys.cpus().first();
            vec![
                pf("CPU", format!("{:.0}%  {:.2} GHz", cpu, c0.map_or(0, |c| c.frequency()) as f32 / 1000.0), path(&h[0], 100.0), c0.map_or("", |c| c.brand()).to_string(),
                    [("Utilization", format!("{:.0}%", cpu)), ("Speed", format!("{:.2} GHz", c0.map_or(0, |c| c.frequency()) as f32 / 1000.0)), ("Processes", sys.processes().len().to_string()), ("Up time", hms(System::uptime() * 1000))],
                    format!("Logical processors: {}", ncpu as u32)),
                pf("Memory", format!("{:.1}/{:.1} GB ({:.0}%)", gb(used), gb(total), mem), path(&h[1], 100.0), format!("{:.1} GB", gb(total)),
                    [("In use", format!("{:.1} GB", gb(used))), ("Available", format!("{:.1} GB", gb(sys.available_memory()))), ("Usage", format!("{:.0}%", mem)), ("Total", format!("{:.1} GB", gb(total)))], String::new()),
                pf("Disk", format!("{:.1} MB/s", mbs), path(&h[2], dmax), String::new(),
                    [("Transfer rate", format!("{:.1} MB/s", mbs)), ("Disks", dl.iter().count().to_string()), (" ", String::new()), (" ", String::new())], disks),
                pf("Network", rate(nbs), path(&h[3], nmax), String::new(),
                    [("Receive", rate(rx as f32 / dt)), ("Send", rate(tx as f32 / dt)), (" ", String::new()), (" ", String::new())], String::new()),
            ]
        } else { vec![] };
        let tops: Vec<String> = if tab == 0 {
            vec![String::new(), String::new(), format!("{:.0}%", cpu), format!("{:.0}%", mem), format!("{:.1} MB/s", mbs), format!("{:.1} Mbps", nbs * 8.0 / 1e6)]
        } else { vec![] };

        let un = |p: &sysinfo::Process| p.user_id().and_then(|u| users.get_user_by_id(u)).map_or("SYSTEM".to_string(), |u| u.name().to_string());
        let rows: Vec<TRow> = match tab {
            0 => {
                struct G { c: u32, cpu: f32, mem: u64, dsk: u64, pid: i32, cat: u8 }
                let apps = app_pids();
                let mut g: HashMap<String, G> = HashMap::new();
                for (pid, p) in sys.processes() {
                    let name = p.name().to_string_lossy().into_owned();
                    let dn = match p.exe() {
                        Some(x) => descs.entry(x.to_path_buf()).or_insert_with(|| file_desc(x).unwrap_or_else(|| name.clone())).clone(),
                        None => name.clone(),
                    };
                    let cat = if apps.contains(&pid.as_u32()) { 0 } else if matches!(un(p).as_str(), "SYSTEM" | "LOCAL SERVICE" | "NETWORK SERVICE") { 2 } else { 1 };
                    let e = g.entry(dn).or_insert(G { c: 0, cpu: 0.0, mem: 0, dsk: 0, pid: pid.as_u32() as i32, cat: 2 });
                    let d = p.disk_usage();
                    e.c += 1; e.cpu += p.cpu_usage() / ncpu; e.mem += p.memory(); e.dsk += d.read_bytes + d.written_bytes; e.cat = e.cat.min(cat);
                }
                let mut out = vec![];
                for (cat, title) in [(0u8, "Apps"), (1, "Background processes"), (2, "Windows processes")] {
                    let items: Vec<Item> = g.iter().filter(|(_, v)| v.cat == cat).map(|(n, v)| {
                        let mbps = v.dsk as f32 / dt / 1048576.0;
                        let mut x = it(vec![if v.c > 1 { format!("{n} ({})", v.c) } else { n.clone() }, String::new(), format!("{:.1}%", v.cpu), fmt_mb(v.mem), format!("{:.1} MB/s", mbps), "—".into()],
                            [0.0, 0.0, v.cpu as f64, v.mem as f64, v.dsk as f64, 0.0], v.pid).heat(hc(v.cpu), hm(v.mem), hd(mbps));
                        if v.c > 1 { x.row.kind = 2; }
                        x
                    }).collect();
                    let rows = finish(items, col, desc, &filter);
                    if !rows.is_empty() { out.push(sect(format!("{title} ({})", rows.len()), -1000 - cat as i32)); out.extend(rows); }
                }
                out
            }
            2 => finish(hist.iter().map(|(n, ms)| it(vec![n.clone(), hms(*ms)], [0.0, *ms as f64, 0.0, 0.0, 0.0, 0.0], 0)).collect(), col, desc, &filter),
            3 => {
                let l = startup_list();
                names = l.iter().map(|x| x.0.clone()).collect();
                finish(l.into_iter().enumerate().map(|(i, (n, c, en))| it(vec![n, if en { "Enabled" } else { "Disabled" }.into(), c], [0.0; 6], i as i32)).collect(), col, desc, &filter)
            }
            4 => {
                let mut g: HashMap<String, (f32, u64, u32)> = HashMap::new();
                for p in sys.processes().values() {
                    let e = g.entry(un(p)).or_default();
                    e.0 += p.cpu_usage() / ncpu; e.1 += p.memory(); e.2 += 1;
                }
                finish(g.into_iter().map(|(n, (c, m, k))| it(vec![n, format!("{c:.1}%"), fmt_mb(m), k.to_string()], [0.0, c as f64, m as f64, k as f64, 0.0, 0.0], 0)).collect(), col, desc, &filter)
            }
            5 => finish(sys.processes().iter().map(|(pid, p)| it(
                vec![p.name().to_string_lossy().into_owned(), pid.as_u32().to_string(), format!("{:?}", p.status()), un(p), format!("{:.0}", p.cpu_usage() / ncpu), format!("{} K", p.memory() / 1024)],
                [0.0, pid.as_u32() as f64, 0.0, 0.0, p.cpu_usage() as f64, p.memory() as f64], pid.as_u32() as i32)).collect(), col, desc, &filter),
            6 => {
                let l = list_services();
                names = l.iter().map(|x| x.0.clone()).collect();
                finish(l.into_iter().enumerate().map(|(i, (n, d, pid, st))| it(
                    vec![n, d, if pid > 0 { pid.to_string() } else { String::new() }, match st { 4 => "Running", 1 => "Stopped", _ => "Pending" }.into()],
                    [0.0, 0.0, pid as f64, 0.0, 0.0, 0.0], i as i32)).collect(), col, desc, &filter)
            }
            _ => vec![],
        };

        let r = ui.upgrade_in_event_loop(move |u| {
            if u.get_tab() != tab { return; }
            if tab == 1 { u.set_perf(ModelRc::new(VecModel::from(perf))); }
            else {
                u.set_rows(ModelRc::new(VecModel::from(rows)));
                u.set_tops(ModelRc::new(VecModel::from(tops.into_iter().map(SharedString::from).collect::<Vec<_>>())));
            }
        });
        if r.is_err() { break; }
        tick += 1;
        if tick % 30 == 0 { save_hist(&hist); trim(); }
        std::thread::park_timeout(Duration::from_millis(iv));
    }
    save_hist(&hist);
}

fn main() {
    let ui = MainWindow::new().unwrap();
    let sh = Arc::new(Mutex::new(Shared { interval: 1000, ..Default::default() }));
    let th = { let (u, s) = (ui.as_weak(), sh.clone()); std::thread::spawn(move || worker(u, s)) };
    let t = th.thread().clone();

    macro_rules! cb {
        ($on:ident, |$g:ident $(, $a:ident)*| $body:block) => {
            ui.$on({
                let (s, t) = (sh.clone(), t.clone());
                move |$($a),*| { { let mut $g = s.lock().unwrap(); $body } t.unpark(); }
            });
        };
    }
    {
        let (s, t, w) = (sh.clone(), t.clone(), ui.as_weak());
        ui.on_tab_changed(move |i| {
            { let mut g = s.lock().unwrap(); g.tab = i; g.col = 0; g.desc = false; g.filter.clear(); }
            t.unpark();
            if let Some(u) = w.upgrade() {
                let size = u.window().size();
                let w2 = w.clone();
                slint::Timer::single_shot(Duration::from_millis(40), move || {
                    if let Some(u) = w2.upgrade() {
                        let win = u.window();
                        if win.is_minimized() { win.set_minimized(false); }
                        if win.size() != size && !win.is_maximized() { win.set_size(size); }
                    }
                });
            }
        });
    }
    cb!(on_sort_clicked, |g, i| { if g.col == i { g.desc = !g.desc } else { g.col = i; g.desc = i != 0; } });
    cb!(on_filter_changed, |g, t| { g.filter = t.to_string(); });
    cb!(on_end_task, |g, k| { g.acts.push(("kill".into(), k)); });
    cb!(on_act, |g, a, k| { g.acts.push((a.to_string(), k)); });
    cb!(on_interval_changed, |g, i| { g.interval = [500, 1000, 3000][i as usize]; });

    ui.run().unwrap();
}
