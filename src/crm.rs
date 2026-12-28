use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::{json, Value};
use ureq::tls::{Certificate, RootCerts, TlsConfig, TlsProvider};
use ureq::Agent;

pub const CRM_BASE: &str = "https://103.50.206.19:9989";

/// Where to send requests: always the CRM, except that a debug build can be pointed at a stand-in
/// server on this PC (CRMW_TEST_URL=http://127.0.0.1:port).
fn server() -> String {
    #[cfg(debug_assertions)]
    if let Some(u) = std::env::var("CRMW_TEST_URL").ok().filter(|u| u.starts_with("http://127.0.0.1:")) {
        return u;
    }
    CRM_BASE.to_string()
}

/// The CRM's own root certificate (public part only), so nobody needs the .pem file.
const BUILT_IN_CA: &[u8] = include_bytes!("../assets/RetailLocalCRM-RootCA.pem");

const READ_ONLY_TOOLS: &[&str] = &[
    "search_work_items", "get_work_item", "list_employees", "get_allowed_values", "get_planning_context",
    "list_week_plans", "list_recurring_tasks", "get_daily_goals", "list_dev_log", "get_dev_log_summary",
    "get_my_inbox", "list_notifications",
];

pub struct Settings {
    pub data_dir: PathBuf,
    pub ca_path: PathBuf,
    pub emp_id: Option<String>,
}

impl Settings {
    pub fn load() -> Settings {
        let data_dir = std::env::var_os("CRMW_DATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("CrmWidgets"));
        let state: Value = std::fs::read_to_string(data_dir.join("state.json"))
            .ok()
            .and_then(|s| serde_json::from_str(s.trim_start_matches('\u{feff}')).ok())
            .unwrap_or(Value::Null);
        let home = PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default());
        let mut ca_path = state["caPath"].as_str().map(PathBuf::from).unwrap_or_default();
        if !ca_path.is_file() {
            ca_path = home.join("RetailLocalCRM-RootCA.pem");
        }
        if !ca_path.is_file() {
            ca_path = PathBuf::new();
        }
        let emp_id = match &state["empId"] {
            Value::String(s) => Some(s.clone()),
            Value::Number(n) => Some(n.to_string()),
            _ => None,
        };
        Settings { data_dir, ca_path, emp_id }
    }
}

pub struct Client {
    agent: Agent,
    auth: String,
    opened: bool,
    next_id: u64,
}

#[derive(Debug)]
pub enum CrmError {
    Key,
    Cert,
    Net(String),
    Other(String),
}

impl Client {
    /// `ca_path` empty: the built-in certificate.
    pub fn new(ca_path: &Path, key: &str) -> Result<Client, CrmError> {
        let pem = if ca_path.as_os_str().is_empty() {
            BUILT_IN_CA.to_vec()
        } else {
            std::fs::read(ca_path).map_err(|e| CrmError::Other(format!("root CA {}: {e}", ca_path.display())))?
        };
        let cert = Certificate::from_pem(&pem).map_err(|e| CrmError::Other(format!("root CA: {e}")))?;
        let tls = TlsConfig::builder()
            .provider(TlsProvider::NativeTls)
            .root_certs(RootCerts::new_with_certs(&[cert]))
            .build();
        let agent = Agent::config_builder()
            .tls_config(tls)
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(20)))
            .build()
            .new_agent();
        let key = key.trim().trim_start_matches("Bearer ").trim();
        Ok(Client { agent, auth: format!("Bearer {key}"), opened: false, next_id: 1 })
    }

    fn post(&self, body: &Value) -> Result<String, CrmError> {
        let mut resp = self
            .agent
            .post(format!("{}/mcp", server()))
            .header("Authorization", &self.auth)
            .header("Accept", "application/json, text/event-stream")
            .header("Content-Type", "application/json")
            .send(body.to_string())
            .map_err(|e| {
                let s = e.to_string();
                let l = s.to_lowercase();
                if l.contains("certificate") || l.contains("trust") || l.contains("tls") || l.contains("ssl") || l.contains("sec_e") {
                    CrmError::Cert
                } else {
                    CrmError::Net(s)
                }
            })?;
        let status = resp.status().as_u16();
        let text = resp.body_mut().read_to_string().unwrap_or_default();
        match status {
            200..=299 => Ok(unwrap_sse(&text)),
            401 | 403 => Err(CrmError::Key),
            // The CRM is being restarted or updated.
            502..=504 => Err(CrmError::Net(format!("HTTP {status}"))),
            _ => Err(CrmError::Other(format!("HTTP {status}: {}", text.chars().take(200).collect::<String>()))),
        }
    }

    fn open(&mut self) -> Result<(), CrmError> {
        self.opened = false;
        self.next_id = 1;
        let id = self.take_id();
        let init = self.post(&json!({
            "jsonrpc": "2.0", "id": id, "method": "initialize",
            "params": { "protocolVersion": "2025-03-26", "capabilities": {}, "clientInfo": { "name": "crm-widgets-rs", "version": "0.1" } }
        }))?;
        if !init.contains("\"result\"") {
            return Err(CrmError::Other(format!("The CRM refused the connection: {}", init.chars().take(200).collect::<String>())));
        }
        self.post(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }))?;
        self.opened = true;
        Ok(())
    }

    fn take_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id - 1
    }

    pub fn call(&mut self, tool: &str, args: Value) -> Result<Value, CrmError> {
        if !READ_ONLY_TOOLS.contains(&tool) {
            return Err(CrmError::Other(format!("Blocked: {tool} is not a read-only tool.")));
        }
        self.call_tool(tool, args)
    }

    /// The only write: the status of one existing daily goal line. Never creates a line.
    pub fn set_daily_status(&mut self, date: &str, line_id: &str, status: &str) -> Result<(), CrmError> {
        if !["done", "partial", "notdone", "notstarted"].contains(&status) {
            return Err(CrmError::Other(format!("unknown status {status}")));
        }
        let r = self.call_tool(
            "record_daily_progress",
            json!({ "rows": [{ "date": date, "lineId": line_id, "status": status }], "createIfMissing": false }),
        )?;
        if r["updated"].as_u64() != Some(1) || has_text(&r, "skipped") {
            let why = r["results"][0]["message"].as_str().map(str::to_string).unwrap_or_else(|| r.to_string().chars().take(200).collect());
            return Err(CrmError::Other(why));
        }
        Ok(())
    }

    fn call_tool(&mut self, tool: &str, args: Value) -> Result<Value, CrmError> {
        if !self.opened {
            self.open()?;
        }
        let id = self.take_id();
        let raw = match self.post(&json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call", "params": { "name": tool, "arguments": args } })) {
            Ok(r) => r,
            Err(e) => {
                self.opened = false;
                return Err(e);
            }
        };
        read_tool_result(&raw)
    }
}

fn has_text(v: &Value, word: &str) -> bool {
    match v {
        Value::String(s) => s == word,
        Value::Array(a) => a.iter().any(|x| has_text(x, word)),
        Value::Object(o) => o.values().any(|x| has_text(x, word)),
        _ => false,
    }
}

fn unwrap_sse(text: &str) -> String {
    for line in text.lines() {
        if let Some(rest) = line.trim_end_matches('\r').strip_prefix("data:") {
            return rest.trim().to_string();
        }
    }
    text.to_string()
}

fn read_tool_result(raw: &str) -> Result<Value, CrmError> {
    let v: Value = serde_json::from_str(raw).map_err(|e| CrmError::Other(format!("bad reply: {e}")))?;
    if let Some(msg) = v["error"]["message"].as_str() {
        return Err(CrmError::Other(msg.to_string()));
    }
    let text: String = v["result"]["content"]
        .as_array()
        .map(|a| a.iter().filter(|c| c["type"] == "text").filter_map(|c| c["text"].as_str()).collect())
        .unwrap_or_default();
    if v["result"]["isError"].as_bool() == Some(true) {
        return Err(CrmError::Other(text));
    }
    serde_json::from_str(&text).map_err(|e| CrmError::Other(format!("bad tool reply: {e}")))
}
