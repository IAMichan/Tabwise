//! `llama-server` as a child process: started with the model on the fastest GPU, warmed up (the first request compiles
//! the GPU shaders, which takes seconds), and stopped together with Tabwise, even when Tabwise crashes.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use crate::log;

/// A GPU llama.cpp can use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    /// "Vulkan1", "CUDA0".
    pub id: String,
    pub description: String,
    pub free_mb: u64,
}

impl Device {
    /// Integrated graphics share the computer's memory and are much slower than a graphics card.
    pub fn integrated(&self) -> bool {
        let d = self.description.to_lowercase();
        (d.contains("intel") && !d.contains("arc(tm) a") && !d.contains("arc a")) || d.contains("llvmpipe") || integrated_radeon(&d)
    }
}

/// AMD's graphics inside the processor: "AMD Radeon(TM) Graphics" on Windows, "AMD Radeon Graphics (RADV RENOIR)" with
/// Mesa, or with a number such as 780M. Cards have more to their name ("Radeon RX 6600M", "Radeon Pro W6600").
fn integrated_radeon(description: &str) -> bool {
    let Some((_, name)) = description.split_once("radeon") else { return false };
    let name = name.trim_start().trim_start_matches("(tm)").trim_start();
    let first = name.split([' ', '(']).next().unwrap_or("");
    first == "graphics" || first.strip_suffix('m').is_some_and(|n| n.len() == 3 && n.bytes().all(|b| b.is_ascii_digit()))
}

fn hide_window(command: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = command;
}

/// `llama-server --list-devices`, parsed: "  Vulkan1: NVIDIA GeForce RTX 3050 Ti Laptop GPU (3965 MiB, 3370 MiB free)".
pub fn list_devices(server: &Path) -> Vec<Device> {
    let mut command = Command::new(server);
    command.arg("--list-devices").stdin(Stdio::null());
    hide_window(&mut command);
    let Ok(output) = command.output() else { return vec![] };
    let text = format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    parse_devices(&text)
}

pub fn parse_devices(text: &str) -> Vec<Device> {
    text.lines()
        .filter_map(|line| {
            let line = line.trim();
            let (id, rest) = line.split_once(": ")?;
            if id.contains(' ') || !id.chars().last()?.is_ascii_digit() {
                return None;
            }
            let (description, memory) = match rest.rfind(" (") {
                Some(i) => (&rest[..i], &rest[i..]),
                None => (rest, ""),
            };
            let free_mb = memory.split(',').nth(1).and_then(|s| s.split_whitespace().next()).and_then(|n| n.parse().ok()).unwrap_or(0);
            Some(Device { id: id.to_string(), description: description.trim().to_string(), free_mb })
        })
        .collect()
}

/// The device for "auto": the graphics card with the most free memory, or the CPU when there is only integrated
/// graphics. A suggestion is a handful of tokens one after the other, and on integrated graphics each of those is
/// slower than on the CPU: on an Intel Core Ultra 5 225U (Arrow Lake-U, Mesa) llama-server takes 46 ms a token for
/// Qwen3 0.6B on the GPU and 15 ms on the CPU, a median suggestion 362 ms against 132 ms. `gpu = "Vulkan0"` still
/// picks the integrated GPU.
pub fn pick_device(choice: &str, devices: &[Device]) -> Option<Device> {
    let choice = choice.trim();
    if choice.eq_ignore_ascii_case("cpu") {
        return None;
    }
    if !choice.is_empty() && !choice.eq_ignore_ascii_case("auto") {
        return devices.iter().find(|d| d.id.eq_ignore_ascii_case(choice)).cloned();
    }
    devices.iter().filter(|d| !d.integrated()).max_by_key(|d| d.free_mb).cloned()
}

/// 32 random hex characters from the operating system.
fn random_key() -> String {
    let mut bytes = [0u8; 16];
    if getrandom::getrandom(&mut bytes).is_err() {
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        bytes.copy_from_slice(&(seed ^ (std::process::id() as u128) << 64).to_le_bytes());
    }
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Threads for llama-server on the CPU: every physical core, at most 8. llama.cpp on its own takes only the
/// performance cores of a hybrid Intel CPU, two on a Core Ultra 5 225U (2 P + 8 E + 2 LP-E cores), where `tabwise
/// eval` measured the first word at 184-229 ms with 2 threads, 153 with 4, 141 with 6, 129 with 8 and 177 with 10
/// (the slow low-power cores hold the others up). Hyperthreads do not help either.
pub fn cpu_threads() -> usize {
    physical_cores().unwrap_or_else(|| std::thread::available_parallelism().map(|n| n.get() / 2).unwrap_or(4)).clamp(1, 8)
}

#[cfg(target_os = "linux")]
fn physical_cores() -> Option<usize> {
    let mut cores = std::collections::HashSet::new();
    for entry in std::fs::read_dir("/sys/devices/system/cpu").ok()?.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.strip_prefix("cpu").is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit())) {
            continue;
        }
        let topology = entry.path().join("topology");
        if let Ok(siblings) = std::fs::read_to_string(topology.join("core_cpus_list"))
            .or_else(|_| std::fs::read_to_string(topology.join("thread_siblings_list")))
        {
            cores.insert(siblings.trim().to_string());
        }
    }
    (!cores.is_empty()).then_some(cores.len())
}

#[cfg(windows)]
fn physical_cores() -> Option<usize> {
    use windows::Win32::System::SystemInformation::{
        GetLogicalProcessorInformationEx, RelationProcessorCore, SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX,
    };
    unsafe {
        let mut needed = 0u32;
        let _ = GetLogicalProcessorInformationEx(RelationProcessorCore, None, &mut needed);
        if needed == 0 {
            return None;
        }
        let mut buf = vec![0u8; needed as usize];
        GetLogicalProcessorInformationEx(
            RelationProcessorCore,
            Some(buf.as_mut_ptr() as *mut SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX),
            &mut needed,
        )
        .ok()?;
        let mut count = 0usize;
        let mut offset = 0usize;
        while offset + std::mem::size_of::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX>() <= needed as usize {
            let entry = &*(buf.as_ptr().add(offset) as *const SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX);
            if entry.Size == 0 {
                break;
            }
            if entry.Relationship == RelationProcessorCore {
                count += 1;
            }
            offset += entry.Size as usize;
        }
        (count > 0).then_some(count)
    }
}

#[cfg(not(any(target_os = "linux", windows)))]
fn physical_cores() -> Option<usize> {
    None
}

pub fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0").and_then(|l| l.local_addr()).map(|a| a.port()).unwrap_or(8931)
}

/// A running `llama-server`.
pub struct Server {
    child: Child,
    pub base_url: String,
    /// The secret every request needs: llama-server listens on localhost, where web pages can reach it too.
    pub api_key: String,
    pub model: PathBuf,
    pub device: Option<Device>,
    #[cfg(windows)]
    _job: Option<isize>,
}

impl Server {
    pub fn start(server: &Path, model: &Path, device: Option<&Device>, context: u32) -> Result<Self, String> {
        let port = free_port();
        let api_key = random_key();
        let mut command = Command::new(server);
        // Locked down: a web page in the browser can reach localhost too. A secret per start (in the environment, not
        // on the command line), no CORS for other origins, and no /slots, which would show the cached prompt: what
        // the user typed.
        command
            .env("LLAMA_API_KEY", &api_key)
            .args(["--cors-origins", "localhost", "--no-cors-credentials", "--no-slots"])
            // Wait for the GPU without spinning a CPU core, so the rest of the computer stays quick.
            .args(["--poll", "0"]);
        command
            .arg("-m")
            .arg(model)
            .args(["--host", "127.0.0.1", "--port", &port.to_string()])
            .args(["-c", &context.to_string()])
            // One slot: one writer, and its cache stays put between keys.
            .args(["-np", "1"])
            // Reuse the cache also when the start of the prompt moved a little (the text scrolled out at the top).
            .args(["--cache-reuse", "64"])
            .args(["-b", "512", "-ub", "512"])
            // Flash attention + 8-bit KV cache: ~15% faster per suggestion and ~50% less KV cache VRAM/RAM.
            .args(["-fa", "on", "-ctk", "q8_0", "-ctv", "q8_0"])
            .arg("--no-webui");
        if std::env::var_os("TABWISE_DEBUG").is_none() {
            command.args(["--log-verbosity", "0"]);
        }
        match device {
            Some(d) => {
                command.args(["--device", &d.id, "-ngl", "999"]);
            }
            None => {
                command.args(["--device", "none", "-ngl", "0", "-t", &cpu_threads().to_string()]);
            }
        }
        // Extra llama-server arguments for experiments (TABWISE_LLAMA_ARGS="-fa on -md draft.gguf").
        if let Ok(extra) = std::env::var("TABWISE_LLAMA_ARGS") {
            command.args(extra.split_whitespace());
        }
        if let Some(dir) = server.parent() {
            command.current_dir(dir);
        }
        let log_path = crate::paths::data_dir().join("llama-server.log");
        let log_file = std::fs::File::create(&log_path).map_err(|e| e.to_string())?;
        command.stdin(Stdio::null()).stdout(log_file.try_clone().map_err(|e| e.to_string())?).stderr(log_file);
        hide_window(&mut command);
        #[cfg(target_os = "linux")]
        unsafe {
            use std::os::unix::process::CommandExt;
            command.pre_exec(|| {
                // Stop together with Tabwise, also when it is killed.
                libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
                Ok(())
            });
        }
        let child = spawn(command).map_err(|e| format!("llama-server: {e}"))?;
        #[cfg(windows)]
        let job = kill_with_us(&child);
        log!("llama-server started on port {port}, {} with {}", device.map(|d| d.description.as_str()).unwrap_or("CPU"), model.display());
        Ok(Self {
            child,
            base_url: format!("http://127.0.0.1:{port}"),
            api_key,
            model: model.to_path_buf(),
            device: device.cloned(),
            #[cfg(windows)]
            _job: job,
        })
    }

    /// Waits until the model is loaded, then sends a first request so the GPU is ready for the real ones.
    pub fn wait_ready(&mut self, timeout: Duration) -> Result<(), String> {
        let started = Instant::now();
        let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(2)).build();
        loop {
            if let Ok(Some(status)) = self.child.try_wait() {
                return Err(format!("llama-server stopped ({status}); see llama-server.log"));
            }
            if let Ok(response) = agent.get(&format!("{}/health", self.base_url)).call() {
                if response.status() == 200 {
                    break;
                }
            }
            if started.elapsed() > timeout {
                return Err("llama-server did not start in time".into());
            }
            std::thread::sleep(Duration::from_millis(30));
        }
        let warm = Instant::now();
        let agent = ureq::AgentBuilder::new().timeout(Duration::from_secs(180)).build();
        let completion_url = format!("{}/completion", self.base_url);
        let auth = format!("Bearer {}", self.api_key);
        let is_vulkan = self.device.as_ref().is_some_and(|d| d.id.to_ascii_lowercase().starts_with("vulkan"));
        if is_vulkan {
            // Vulkan compiles a pipeline per batch shape on first use (seconds each): run a long prompt, a few
            // short extensions and some generated tokens now, so the first real suggestion is as fast as the rest.
            let long: String = "Dit is een opwarmtekst. This is a warm-up text with some words in it. ".repeat(24);
            for (prompt, n) in [(long.clone(), 1), (format!("{long}En nog"), 1), (format!("{long}En nog een paar woorden"), 8)] {
                let body = serde_json::json!({"prompt": prompt, "n_predict": n, "cache_prompt": true, "id_slot": 0, "temperature": 0.0, "n_probs": 1});
                let _ = agent.post(&completion_url).set("Authorization", &auth).send_json(body);
            }
        }
        // On CPU and CUDA, a single 1-token request faults in hot pages without burning 1–3 s of CPU at startup.
        let body = serde_json::json!({"prompt": "Hallo", "n_predict": 1, "cache_prompt": true, "id_slot": 0});
        let _ = agent.post(&completion_url).set("Authorization", &auth).send_json(body);
        log!("llama-server ready in {} ms (warm-up {} ms)", started.elapsed().as_millis(), warm.elapsed().as_millis());
        Ok(())
    }

    pub fn alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        #[cfg(windows)]
        if let Some(job) = self._job.take() {
            unsafe {
                let _ = windows::Win32::Foundation::CloseHandle(windows::Win32::Foundation::HANDLE(job as *mut _));
            }
        }
    }
}

/// Starts the child from one thread that lives as long as Tabwise. On Linux the death signal (`PR_SET_PDEATHSIG`) is
/// sent when the *thread* that started the child ends, not the process: started from the short-lived load thread,
/// llama-server got SIGTERM a moment after it was ready.
#[cfg(target_os = "linux")]
fn spawn(command: Command) -> std::io::Result<Child> {
    use std::sync::mpsc::{channel, Sender};
    use std::sync::{Mutex, OnceLock};
    type Job = (Command, Sender<std::io::Result<Child>>);
    static SPAWNER: OnceLock<Mutex<Sender<Job>>> = OnceLock::new();
    let spawner = SPAWNER.get_or_init(|| {
        let (jobs, incoming) = channel::<Job>();
        std::thread::Builder::new()
            .name("tabwise-spawn".into())
            .spawn(move || {
                for (mut command, reply) in incoming {
                    let _ = reply.send(command.spawn());
                }
            })
            .expect("spawn thread");
        Mutex::new(jobs)
    });
    let (reply, answer) = channel();
    let gone = || std::io::Error::other("spawn thread stopped");
    spawner.lock().unwrap_or_else(|e| e.into_inner()).send((command, reply)).map_err(|_| gone())?;
    answer.recv().map_err(|_| gone())?
}

#[cfg(not(target_os = "linux"))]
fn spawn(mut command: Command) -> std::io::Result<Child> {
    command.spawn()
}

/// A job object that kills `llama-server` when Tabwise's last handle to it closes, which happens on any exit.
#[cfg(windows)]
fn kill_with_us(child: &Child) -> Option<isize> {
    use std::os::windows::io::AsRawHandle;
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::JobObjects::*;
    unsafe {
        let job = CreateJobObjectW(None, None).ok()?;
        let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        if SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            &info as *const _ as *const core::ffi::c_void,
            std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        )
        .is_err()
            || AssignProcessToJobObject(job, HANDLE(child.as_raw_handle())).is_err()
        {
            let _ = CloseHandle(job);
            return None;
        }
        Some(job.0 as isize)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = "load_backend: loaded Vulkan backend\nAvailable devices:\n  Vulkan0: Intel(R) UHD Graphics (32629 MiB, 32629 MiB free)\n  Vulkan1: NVIDIA GeForce RTX 3050 Ti Laptop GPU (3965 MiB, 3370 MiB free)\n";

    #[test]
    fn parses_and_picks_the_graphics_card() {
        let devices = parse_devices(LIST);
        assert_eq!(devices.len(), 2);
        assert_eq!(devices[1].free_mb, 3370);
        assert!(devices[0].integrated());
        assert_eq!(pick_device("auto", &devices).unwrap().id, "Vulkan1");
        assert_eq!(pick_device("vulkan0", &devices).unwrap().id, "Vulkan0");
        assert_eq!(pick_device("cpu", &devices), None);
    }

    #[test]
    fn integrated_alone_means_the_cpu() {
        let devices = parse_devices("  Vulkan0: Intel(R) Graphics (ARL) (7800 MiB, 7000 MiB free)");
        assert_eq!(pick_device("auto", &devices), None);
        assert_eq!(pick_device("Vulkan0", &devices).unwrap().id, "Vulkan0");
    }

    #[test]
    fn amd_integrated_or_card() {
        let integrated = |name: &str| Device { id: "Vulkan0".into(), description: name.into(), free_mb: 8000 }.integrated();
        for name in [
            "AMD Radeon(TM) Graphics",
            "AMD Radeon Graphics (RADV RENOIR)",
            "AMD Radeon 780M Graphics (RADV PHOENIX)",
            "AMD Radeon(TM) 890M Graphics",
        ] {
            assert!(integrated(name), "{name}");
        }
        for name in [
            "AMD Radeon RX 7800 XT (RADV NAVI32)",
            "AMD Radeon RX 6600M",
            "AMD Radeon (TM) RX 480 Graphics (RADV POLARIS10)",
            "AMD Radeon Pro W6600",
        ] {
            assert!(!integrated(name), "{name}");
        }
    }

    #[test]
    fn cpu_threads_stay_in_range() {
        assert!((1..=8).contains(&cpu_threads()));
    }
}
