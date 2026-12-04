use std::env;
use std::fs;
use std::io::{self, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Map, Value};

/// 源码内嵌的默认行情节点（与 easy_tdx 原实现一致）。
pub const FALLBACK_HOSTS: &[&str] = &[
    "111.229.247.189",
    "150.158.160.2",
    "180.153.18.170",
    "124.71.187.122",
    "180.153.18.171",
    "180.153.18.172",
    "119.147.212.81",
    "115.238.56.198",
    "115.238.90.165",
    "218.75.126.9",
    "47.107.75.159",
    "59.175.238.38",
    "110.41.147.114",
    "110.41.2.72",
    "101.33.225.16",
    "175.178.112.197",
    "175.178.128.227",
    "43.139.95.83",
    "124.223.163.242",
    "122.51.120.217",
    "123.60.164.122",
    "124.70.199.56",
    "62.234.50.143",
    "81.70.151.186",
    "82.156.214.79",
    "159.75.29.111",
    "43.139.18.171",
    "81.71.32.47",
    "122.51.232.182",
    "118.25.98.114",
    "121.36.225.169",
    "123.60.70.228",
    "123.60.73.44",
    "124.70.133.119",
    "124.71.187.72",
    "119.97.185.59",
    "129.204.230.128",
    "101.42.240.54",
    "124.71.9.153",
    "123.60.84.66",
    "111.230.186.52",
    "101.43.159.194",
    "120.53.8.251",
    "152.136.191.169",
    "116.205.163.254",
    "116.205.171.132",
    "116.205.183.150",
    "49.232.15.141",
    "82.156.174.84",
    "101.42.164.241",
    "101.35.121.35",
    "111.231.113.208",
];

/// 源码内嵌的默认计算节点（财报等）。
pub const FALLBACK_CALC_HOSTS: &[&str] = &["120.76.152.87"];

/// 源码内嵌的默认 MAC 行情节点。
pub const FALLBACK_MAC_HOSTS: &[&str] = &["121.36.248.138", "123.60.47.136", "121.37.207.165"];

/// 源码内嵌的默认扩展行情节点（端口 7727）。
pub const FALLBACK_EX_HOSTS: &[&str] = &[
    "112.74.214.43",
    "120.25.218.6",
    "43.139.173.246",
    "159.75.90.107",
    "106.52.170.195",
    "139.9.191.175",
    "175.24.47.69",
    "150.158.9.199",
    "150.158.20.127",
    "49.235.119.116",
    "49.234.13.160",
    "116.205.143.214",
    "124.71.223.19",
    "113.45.175.47",
    "123.60.173.210",
    "118.89.69.202",
];

/// 源码内嵌的默认 MAC 协议扩展行情节点（端口 7727）。
pub const FALLBACK_MAC_EX_HOSTS: &[&str] = &["116.205.135.205", "121.37.232.167"];

pub const FALLBACK_PORT: u16 = 7709;
pub const FALLBACK_TIMEOUT_SECS: f64 = 15.0;

/// 配置文件目录：环境变量 `EASY_TDX_CONFIG_DIR`，默认 `~/.easy_tdx`。
///
/// `HOME` / `USERPROFILE` 都缺失时（例如精简的容器环境）退回到系统临时目录，
/// 避免把配置文件写进当前工作目录。
pub fn config_dir() -> PathBuf {
    if let Some(dir) = env_str("EASY_TDX_CONFIG_DIR") {
        return PathBuf::from(dir);
    }
    match env::var("HOME").or_else(|_| env::var("USERPROFILE")) {
        Ok(home) if !home.trim().is_empty() => PathBuf::from(home).join(".easy_tdx"),
        _ => env::temp_dir().join(".easy_tdx"),
    }
}

/// 配置文件路径：`~/.easy_tdx/config.json`。
pub fn config_file() -> PathBuf {
    config_dir().join("config.json")
}

fn load() -> Map<String, Value> {
    let path = config_file();
    let Ok(text) = fs::read_to_string(&path) else {
        return Map::new();
    };
    match serde_json::from_str::<Value>(&text) {
        Ok(Value::Object(map)) => map,
        _ => {
            // 配置文件损坏：先备份一份，避免下次保存直接覆盖用户数据。
            backup_corrupt(&path);
            Map::new()
        }
    }
}

/// 把损坏的配置文件另存为备份。
///
/// 已有备份时**不覆盖**：第一次损坏时的原始内容最有价值（后续的损坏往往
/// 是同一个文件被反复覆盖产生的），因此依次使用 `config.json.corrupt`、
/// `config.json.corrupt.2`、`config.json.corrupt.3` … 直到找到空文件名。
fn backup_corrupt(path: &std::path::Path) {
    let Some(dir) = path.parent() else {
        return;
    };
    for index in 0..100u32 {
        let name = if index == 0 {
            "config.json.corrupt".to_string()
        } else {
            format!("config.json.corrupt.{index}")
        };
        let backup = dir.join(name);
        if backup.exists() {
            continue;
        }
        // 复制失败（例如没有权限）不影响读取：直接用默认值继续。
        let _ = fs::copy(path, &backup);
        return;
    }
}

fn env_str(key: &str) -> Option<String> {
    env::var(key)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

fn cfg_str(cfg: &Map<String, Value>, key: &str) -> Option<String> {
    cfg.get(key)
        .and_then(Value::as_str)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn cfg_str_list(cfg: &Map<String, Value>, key: &str) -> Option<Vec<String>> {
    let arr = cfg.get(key)?.as_array()?;
    Some(
        arr.iter()
            .filter_map(Value::as_str)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect(),
    )
}

fn hosts_value(hosts: &[&str]) -> Value {
    Value::Array(
        hosts
            .iter()
            .map(|h| Value::String((*h).to_string()))
            .collect(),
    )
}

/// 当前最佳主机。优先级：环境变量 > config.json > 内嵌默认列表首个。
pub fn get_best_host() -> String {
    if let Some(host) = env_str("EASY_TDX_HOST") {
        return host;
    }
    let cfg = load();
    cfg_str(&cfg, "best_host").unwrap_or_else(|| FALLBACK_HOSTS[0].to_string())
}

/// 候选行情主机列表。优先级：环境变量 > config.json > 内嵌默认列表。
pub fn get_known_hosts() -> Vec<String> {
    if let Some(raw) = env_str("EASY_TDX_KNOWN_HOSTS") {
        return raw
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
    }
    let cfg = load();
    cfg_str_list(&cfg, "known_hosts")
        .unwrap_or_else(|| FALLBACK_HOSTS.iter().map(|h| (*h).to_string()).collect())
}

/// 计算节点列表（财报等）。优先级：config.json > 内嵌默认列表。
pub fn get_calc_hosts() -> Vec<String> {
    let cfg = load();
    cfg_str_list(&cfg, "calc_hosts").unwrap_or_else(|| {
        FALLBACK_CALC_HOSTS
            .iter()
            .map(|h| (*h).to_string())
            .collect()
    })
}

/// MAC 行情节点列表。优先级：config.json > 内嵌默认列表。
pub fn get_mac_hosts() -> Vec<String> {
    let cfg = load();
    cfg_str_list(&cfg, "mac_hosts").unwrap_or_else(|| {
        FALLBACK_MAC_HOSTS
            .iter()
            .map(|h| (*h).to_string())
            .collect()
    })
}

/// 扩展行情节点列表（端口 7727）。优先级：config.json > 内嵌默认列表。
pub fn get_ex_hosts() -> Vec<String> {
    let cfg = load();
    cfg_str_list(&cfg, "ex_hosts")
        .unwrap_or_else(|| FALLBACK_EX_HOSTS.iter().map(|h| (*h).to_string()).collect())
}

/// MAC 协议扩展行情节点列表（端口 7727）。优先级：config.json > 内嵌默认列表。
pub fn get_mac_ex_hosts() -> Vec<String> {
    let cfg = load();
    cfg_str_list(&cfg, "mac_ex_hosts").unwrap_or_else(|| {
        FALLBACK_MAC_EX_HOSTS
            .iter()
            .map(|h| (*h).to_string())
            .collect()
    })
}

/// 当前最佳扩展行情主机。优先级：环境变量 > config.json > 内嵌默认列表首个。
pub fn get_best_ex_host() -> String {
    if let Some(host) = env_str("EASY_TDX_EX_HOST") {
        return host;
    }
    let cfg = load();
    cfg_str(&cfg, "best_ex_host").unwrap_or_else(|| FALLBACK_EX_HOSTS[0].to_string())
}

/// 当前最佳 MAC 协议扩展行情主机。优先级：环境变量 > config.json > 内嵌默认列表首个。
pub fn get_best_mac_ex_host() -> String {
    if let Some(host) = env_str("EASY_TDX_MAC_EX_HOST") {
        return host;
    }
    let cfg = load();
    cfg_str(&cfg, "best_mac_ex_host").unwrap_or_else(|| FALLBACK_MAC_EX_HOSTS[0].to_string())
}

/// 端口。优先级：环境变量 > config.json > 内嵌默认值。
///
/// 超出 `u16` 范围的配置值（例如 `65536`）会被忽略并回退到默认值，
/// 避免被静默截断成错误端口。
pub fn get_port() -> u16 {
    if let Some(port) = env_str("EASY_TDX_PORT").and_then(|v| v.parse::<u16>().ok()) {
        return port;
    }
    let cfg = load();
    cfg.get("port")
        .and_then(Value::as_u64)
        .and_then(|p| u16::try_from(p).ok())
        .unwrap_or(FALLBACK_PORT)
}

/// 超时秒数。优先级：环境变量 > config.json > 内嵌默认值。
///
/// 非法值（负数、NaN、无穷、<= 0）一律回退到默认值：这些值无法转换成
/// `Duration`，若放任下去会在 `Duration::from_secs_f64` 处 panic。
pub fn get_timeout() -> f64 {
    if let Some(timeout) = env_str("EASY_TDX_TIMEOUT").and_then(|v| v.parse::<f64>().ok()) {
        if is_valid_timeout(timeout) {
            return timeout;
        }
    }
    let cfg = load();
    cfg.get("timeout")
        .and_then(Value::as_f64)
        .filter(|v| is_valid_timeout(*v))
        .unwrap_or(FALLBACK_TIMEOUT_SECS)
}

/// 超时值是否合法（有限且大于 0）。
pub fn is_valid_timeout(timeout: f64) -> bool {
    timeout.is_finite() && timeout > 0.0
}

/// 保存最佳主机到配置文件；首次写入时补全默认配置项。
pub fn save_best_host(host: &str) -> io::Result<()> {
    let mut cfg = load();
    cfg.insert("best_host".into(), Value::String(host.to_string()));
    cfg.insert("best_host_updated_at".into(), Value::String(now_iso8601()));
    cfg.entry("known_hosts".to_string())
        .or_insert_with(|| hosts_value(FALLBACK_HOSTS));
    cfg.entry("calc_hosts".to_string())
        .or_insert_with(|| hosts_value(FALLBACK_CALC_HOSTS));
    cfg.entry("mac_hosts".to_string())
        .or_insert_with(|| hosts_value(FALLBACK_MAC_HOSTS));
    cfg.entry("ex_hosts".to_string())
        .or_insert_with(|| hosts_value(FALLBACK_EX_HOSTS));
    cfg.entry("mac_ex_hosts".to_string())
        .or_insert_with(|| hosts_value(FALLBACK_MAC_EX_HOSTS));
    cfg.entry("port".to_string())
        .or_insert_with(|| Value::from(FALLBACK_PORT));

    save_config(cfg)
}

/// 保存最佳扩展行情主机到配置文件；首次写入时补全默认配置项。
pub fn save_best_ex_host(host: &str) -> io::Result<()> {
    let mut cfg = load();
    cfg.insert("best_ex_host".into(), Value::String(host.to_string()));
    cfg.insert(
        "best_ex_host_updated_at".into(),
        Value::String(now_iso8601()),
    );
    cfg.entry("ex_hosts".to_string())
        .or_insert_with(|| hosts_value(FALLBACK_EX_HOSTS));
    cfg.entry("mac_ex_hosts".to_string())
        .or_insert_with(|| hosts_value(FALLBACK_MAC_EX_HOSTS));
    save_config(cfg)
}

/// 保存最佳 MAC 协议扩展行情主机到配置文件；首次写入时补全默认配置项。
pub fn save_best_mac_ex_host(host: &str) -> io::Result<()> {
    let mut cfg = load();
    cfg.insert("best_mac_ex_host".into(), Value::String(host.to_string()));
    cfg.insert(
        "best_mac_ex_host_updated_at".into(),
        Value::String(now_iso8601()),
    );
    cfg.entry("mac_ex_hosts".to_string())
        .or_insert_with(|| hosts_value(FALLBACK_MAC_EX_HOSTS));
    save_config(cfg)
}

/// 原子写入配置文件（先写临时文件、落盘后再改名）。
///
/// 临时文件名带进程号与自增序号，避免多进程 / 多线程同时写配置时互相覆盖；
/// 写完后 `sync_all` 保证内容真正落盘，再原子改名。
fn save_config(cfg: Map<String, Value>) -> io::Result<()> {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let dir = config_dir();
    fs::create_dir_all(&dir)?;
    let path = config_file();
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = dir.join(format!("config.{}.{}.tmp", std::process::id(), seq));
    let text = serde_json::to_string_pretty(&Value::Object(cfg))
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    let write_result = (|| -> io::Result<()> {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        Ok(())
    })();
    if let Err(err) = write_result {
        let _ = fs::remove_file(&tmp);
        return Err(err);
    }
    if let Err(err) = fs::rename(&tmp, &path) {
        let _ = fs::remove_file(&tmp);
        return Err(err);
    }
    Ok(())
}

/// 是否额外发送 setup 命令 3（引擎版本上报）。
///
/// 多数行情服务器在收到该报文后会关闭 K 线/行情供数（响应体只剩 2 字节），
/// 因此默认不发送；仅当服务器明确要求时用 `EASY_TDX_SETUP_CMD3=1` 打开。
pub fn use_setup_cmd3() -> bool {
    env::var("EASY_TDX_SETUP_CMD3")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

/// 当前时间（ISO 8601，微秒精度，上海时区 `+08:00`）。
///
/// 与参考实现 `datetime.now(ZoneInfo("Asia/Shanghai")).isoformat()` 一致：
/// 中国自 1991 年起不再实行夏令时，偏移量固定为 +08:00，因此不需要时区库。
fn now_iso8601() -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    /// 上海时区偏移（秒）。
    const SHANGHAI_OFFSET: i64 = 8 * 3600;
    let local = now.as_secs() as i64 + SHANGHAI_OFFSET;
    let days = local.div_euclid(86_400);
    let rem = local.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:06}+08:00",
        rem / 3600,
        (rem % 3600) / 60,
        rem % 60,
        now.subsec_micros()
    )
}

/// 自 1970-01-01 起的天数 → (年, 月, 日)（Howard Hinnant 算法）。
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// 配置相关测试会修改**进程级**的环境变量（`EASY_TDX_CONFIG_DIR`），
    /// 必须串行执行，否则并行测试会互相污染配置目录。
    static ENV_LOCK: Mutex<()> = Mutex::new(());

    /// (年, 月, 日) → 自 1970-01-01 起的天数（`civil_from_days` 的逆运算）。
    fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
        let y = if month <= 2 { year - 1 } else { year };
        let era = if y >= 0 { y } else { y - 399 } / 400;
        let yoe = (y - era * 400) as u64;
        let mp = if month > 2 { month - 3 } else { month + 9 } as u64;
        let doy = (153 * mp + 2) / 5 + day as u64 - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146_097 + doe as i64 - 719_468
    }

    /// 解析 `2026-12-04T11:28:01.123456+08:00` → Unix 秒。
    fn parse_shanghai_stamp(stamp: &str) -> i64 {
        let (date, time) = stamp.split_once('T').expect("时间戳格式");
        let mut date_parts = date.split('-');
        let year: i64 = date_parts.next().unwrap().parse().unwrap();
        let month: u32 = date_parts.next().unwrap().parse().unwrap();
        let day: u32 = date_parts.next().unwrap().parse().unwrap();
        let hms = time.split('.').next().unwrap();
        let mut time_parts = hms.split(':');
        let hour: i64 = time_parts.next().unwrap().parse().unwrap();
        let minute: i64 = time_parts.next().unwrap().parse().unwrap();
        let second: i64 = time_parts.next().unwrap().parse().unwrap();
        days_from_civil(year, month, day) * 86_400 + hour * 3600 + minute * 60 + second - 8 * 3600
    }

    #[test]
    fn civil_from_days_matches_known_dates() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(19_723), (2024, 1, 1));
        assert_eq!(civil_from_days(20_729), (2026, 10, 3));
    }

    #[test]
    fn days_from_civil_is_the_inverse_of_civil_from_days() {
        for days in [0i64, 1, 19_723, 20_729, 40_000] {
            let (y, m, d) = civil_from_days(days);
            assert_eq!(days_from_civil(y, m, d), days);
        }
    }

    #[test]
    fn timestamp_is_shanghai_iso8601() {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join("easy_tdx_core_config_stamp_test");
        let _ = fs::remove_dir_all(&dir);
        env::set_var("EASY_TDX_CONFIG_DIR", &dir);

        save_best_host("1.2.3.4").unwrap();
        let text = fs::read_to_string(config_file()).unwrap();
        let value: Value = serde_json::from_str(&text).unwrap();
        let stamp = value
            .get("best_host_updated_at")
            .and_then(Value::as_str)
            .expect("应当写入时间戳");
        // 形如 2026-12-04T11:28:01.123456+08:00
        assert!(stamp.ends_with("+08:00"), "{stamp}");
        let (date, time) = stamp.split_once('T').expect("时间戳格式");
        assert_eq!(date.len(), 10, "{stamp}");
        let (hms, frac) = time.split_once('.').expect("时间戳格式");
        assert_eq!(hms.len(), 8, "{stamp}");
        assert_eq!(frac.len(), 6 + 6, "{stamp}"); // 6 位微秒 + "+08:00"
                                                  // 时间戳应当就是「当前时间 + 8 小时」。
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        let parsed = parse_shanghai_stamp(stamp);
        assert!(
            (parsed - now).abs() <= 2,
            "{stamp}（解析为 {parsed}，当前 {now}）"
        );

        let _ = fs::remove_dir_all(&dir);
        env::remove_var("EASY_TDX_CONFIG_DIR");
    }

    #[test]
    fn corrupted_config_is_backed_up_without_overwriting_the_first_backup() {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join("easy_tdx_core_config_corrupt_test");
        let _ = fs::remove_dir_all(&dir);
        env::set_var("EASY_TDX_CONFIG_DIR", &dir);
        fs::create_dir_all(&dir).unwrap();

        // 第一次损坏：备份为 config.json.corrupt
        fs::write(config_file(), "{ broken one").unwrap();
        assert_eq!(get_best_host(), FALLBACK_HOSTS[0]);
        let first_backup = dir.join("config.json.corrupt");
        assert!(first_backup.exists(), "应当生成损坏备份");
        assert_eq!(fs::read_to_string(&first_backup).unwrap(), "{ broken one");

        // 第二次损坏：不能覆盖已有备份，另存为 config.json.corrupt.1
        fs::write(config_file(), "{ broken two").unwrap();
        assert_eq!(get_best_host(), FALLBACK_HOSTS[0]);
        assert_eq!(
            fs::read_to_string(&first_backup).unwrap(),
            "{ broken one",
            "已有备份不能被覆盖"
        );
        let second_backup = dir.join("config.json.corrupt.1");
        assert!(second_backup.exists(), "应当另存一份备份");
        assert_eq!(fs::read_to_string(&second_backup).unwrap(), "{ broken two");

        let _ = fs::remove_dir_all(&dir);
        env::remove_var("EASY_TDX_CONFIG_DIR");
    }

    // 环境变量是进程全局的，相关断言集中在一个用例里，避免并行测试互相干扰。
    #[test]
    fn env_overrides_config_and_persists_best_host() {
        let _guard = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join("easy_tdx_core_config_test");
        let _ = fs::remove_dir_all(&dir);
        env::set_var("EASY_TDX_CONFIG_DIR", &dir);

        // 1) 写入配置文件后，best_host 从配置读取
        save_best_host("9.9.9.9").unwrap();
        assert_eq!(get_best_host(), "9.9.9.9");
        assert!(config_file().exists());
        assert_eq!(get_known_hosts().len(), FALLBACK_HOSTS.len());
        assert_eq!(get_calc_hosts(), FALLBACK_CALC_HOSTS);

        // 2) 环境变量优先级高于配置文件
        env::set_var("EASY_TDX_HOST", "1.2.3.4");
        assert_eq!(get_best_host(), "1.2.3.4");
        env::remove_var("EASY_TDX_HOST");

        // 3) known_hosts 支持环境变量覆盖
        env::set_var("EASY_TDX_KNOWN_HOSTS", "10.0.0.1, 10.0.0.2");
        assert_eq!(get_known_hosts(), vec!["10.0.0.1", "10.0.0.2"]);
        env::remove_var("EASY_TDX_KNOWN_HOSTS");

        // 4) 端口与超时
        env::set_var("EASY_TDX_PORT", "7709");
        env::set_var("EASY_TDX_TIMEOUT", "3.5");
        assert_eq!(get_port(), 7709);
        assert!((get_timeout() - 3.5).abs() < f64::EPSILON);
        env::remove_var("EASY_TDX_PORT");
        env::remove_var("EASY_TDX_TIMEOUT");

        // 4b) 非法超时（负数 / NaN / 0）回退到默认值，不允许 panic
        for bad in ["-1", "nan", "0"] {
            env::set_var("EASY_TDX_TIMEOUT", bad);
            assert_eq!(get_timeout(), FALLBACK_TIMEOUT_SECS);
        }
        env::remove_var("EASY_TDX_TIMEOUT");

        let _ = fs::remove_dir_all(&dir);
        env::remove_var("EASY_TDX_CONFIG_DIR");
    }
}
