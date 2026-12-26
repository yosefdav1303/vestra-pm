//! The state of this computer in words. Every question to the system is fixed here.

use super::files::size;
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::time::{Duration, Instant};

/// How long a connection takes, or `None` when nothing answers.
fn reach(to: impl ToSocketAddrs) -> Option<Duration> {
    let address: SocketAddr = to.to_socket_addrs().ok()?.next()?;
    let start = Instant::now();
    TcpStream::connect_timeout(&address, Duration::from_millis(1500)).ok()?;
    Some(start.elapsed())
}

fn answers(found: Option<Duration>) -> String {
    found.map_or_else(|| "no answer".to_owned(), |took| format!("answers in {} ms", took.as_millis().max(1)))
}

/// The state of the router and the internet, seen from here. Windows asks the same host to
/// decide whether there is a connection.
fn network(gateways: &[String]) -> Vec<String> {
    let mut lines = Vec::new();
    for gateway in gateways {
        let open = [80, 443, 53].into_iter().find_map(|port| reach((gateway.as_str(), port)));
        lines.push(format!("Router {gateway}: {}", answers(open)));
    }
    let start = Instant::now();
    let named = ("www.msftconnecttest.com", 80).to_socket_addrs().ok().and_then(|mut found| found.next());
    match named {
        Some(address) => {
            lines.push(format!("Names are looked up in {} ms", start.elapsed().as_millis().max(1)));
            lines.push(format!("Internet: {}", answers(reach(address))));
        }
        None => lines.push(format!("Internet: names cannot be looked up. By number: {}", answers(reach(("1.1.1.1", 443))))),
    }
    lines
}

#[cfg(windows)]
mod system {
    use super::*;
    use serde::Deserialize;

    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    pub struct Windows {
        caption: String,
        build_number: String,
        last_boot_up_time: Option<String>,
        total_visible_memory_size: u64,
        free_physical_memory: u64,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    pub struct Disk {
        #[serde(rename = "DeviceID")]
        device_id: String,
        size: Option<u64>,
        free_space: Option<u64>,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    pub struct Processor {
        name: String,
        load_percentage: Option<u16>,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    pub struct Adapter {
        description: String,
        #[serde(rename = "IPAddress")]
        ip_address: Option<Vec<String>>,
        #[serde(rename = "DefaultIPGateway")]
        default_ip_gateway: Option<Vec<String>>,
        #[serde(rename = "DNSServerSearchOrder")]
        dns: Option<Vec<String>>,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    pub struct Program {
        name: String,
        working_set_size: Option<u64>,
    }

    fn ask<T: serde::de::DeserializeOwned>(wmi: &wmi::WMIConnection, query: &str) -> Vec<T> {
        wmi.raw_query(query).unwrap_or_default()
    }

    fn adapters(wmi: &wmi::WMIConnection) -> Vec<Adapter> {
        ask(wmi, "SELECT Description,IPAddress,DefaultIPGateway,DNSServerSearchOrder FROM Win32_NetworkAdapterConfiguration WHERE IPEnabled=TRUE")
    }

    /// Only the addresses people type. The long ones say nothing to a reader.
    fn short(list: &Option<Vec<String>>) -> Vec<String> {
        list.iter().flatten().filter(|address| address.contains('.')).cloned().collect()
    }

    pub fn gateways() -> Vec<String> {
        let Ok(wmi) = wmi::WMIConnection::new() else { return Vec::new() };
        let mut found: Vec<String> = adapters(&wmi).iter().flat_map(|adapter| short(&adapter.default_ip_gateway)).collect();
        found.dedup();
        found
    }

    /// "20261224101500.500000+420" as a readable moment.
    fn moment(stamp: &str) -> Option<String> {
        let part = |from: usize, to: usize| stamp.get(from..to);
        Some(format!("{}-{}-{} {}:{}", part(0, 4)?, part(4, 6)?, part(6, 8)?, part(8, 10)?, part(10, 12)?))
    }

    /// The name and strength of the Wi-Fi, without the addresses that identify the devices.
    fn wifi() -> Option<String> {
        let mut command = std::process::Command::new("netsh");
        crate::acp::quiet(&mut command);
        let output = command.args(["wlan", "show", "interfaces"]).output().ok().filter(|out| out.status.success())?;
        let text = String::from_utf8_lossy(&output.stdout).into_owned();
        let device = |line: &str| line.split_whitespace().any(|word| word.matches([':', '-']).count() == 5);
        let lines: Vec<_> = text.lines().map(str::trim).filter(|line| line.contains(" : ") && !device(line)).take(24).collect();
        (!lines.is_empty()).then(|| format!("Wi-Fi:\n{}", lines.join("\n")))
    }

    pub fn state() -> Vec<String> {
        let Ok(wmi) = wmi::WMIConnection::new() else {
            return vec!["The system did not say anything about this computer.".to_owned()];
        };
        let mut lines = Vec::new();
        for windows in ask::<Windows>(&wmi, "SELECT Caption,BuildNumber,LastBootUpTime,TotalVisibleMemorySize,FreePhysicalMemory FROM Win32_OperatingSystem") {
            lines.push(format!("{} (build {})", windows.caption.trim(), windows.build_number));
            if let Some(since) = windows.last_boot_up_time.as_deref().and_then(moment) {
                lines.push(format!("Running since {since}"));
            }
            lines.push(format!(
                "Memory: {} free of {}",
                size(windows.free_physical_memory * 1024),
                size(windows.total_visible_memory_size * 1024)
            ));
        }
        for processor in ask::<Processor>(&wmi, "SELECT Name,LoadPercentage FROM Win32_Processor") {
            let load = processor.load_percentage.map(|load| format!(", {load}% busy")).unwrap_or_default();
            lines.push(format!("Processor: {}{load}", processor.name.trim()));
        }
        for disk in ask::<Disk>(&wmi, "SELECT DeviceID,Size,FreeSpace FROM Win32_LogicalDisk WHERE DriveType=3") {
            if let (Some(all), Some(free)) = (disk.size, disk.free_space) {
                lines.push(format!("Disk {} {} free of {}", disk.device_id, size(free), size(all)));
            }
        }
        let mut programs: Vec<(String, u64)> = Vec::new();
        for program in ask::<Program>(&wmi, "SELECT Name,WorkingSetSize FROM Win32_Process") {
            let used = program.working_set_size.unwrap_or(0);
            match programs.iter_mut().find(|(name, _)| *name == program.name) {
                Some(held) => held.1 += used,
                None => programs.push((program.name, used)),
            }
        }
        programs.sort_by_key(|(_, used)| std::cmp::Reverse(*used));
        let most: Vec<_> = programs.iter().take(10).map(|(name, used)| format!("{name} {}", size(*used))).collect();
        lines.push(format!("Programs that use the most memory: {}", most.join(", ")));
        let mut routers = Vec::new();
        for adapter in adapters(&wmi) {
            let gateway = short(&adapter.default_ip_gateway);
            lines.push(format!(
                "Network {}: address {}, router {}, name servers {}",
                adapter.description,
                or_none(&short(&adapter.ip_address)),
                or_none(&gateway),
                or_none(&short(&adapter.dns))
            ));
            routers.extend(gateway);
        }
        routers.dedup();
        lines.extend(network(&routers));
        lines.extend(wifi());
        lines
    }

    fn or_none(list: &[String]) -> String {
        if list.is_empty() { "none".to_owned() } else { list.join(", ") }
    }
}

#[cfg(not(windows))]
mod system {
    pub fn gateways() -> Vec<String> {
        Vec::new()
    }

    pub fn state() -> Vec<String> {
        super::network(&[])
    }
}

/// The addresses of the routers this computer uses.
pub(super) fn gateways() -> Vec<String> {
    system::gateways()
}

pub(super) fn state() -> String {
    format!("This computer, just now:\n{}", system::state().join("\n"))
}
