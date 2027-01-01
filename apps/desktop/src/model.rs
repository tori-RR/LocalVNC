use localvnc_core::{address, error::random_token, pve, secrets, vencrypt::SecurityPolicy};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub host: String,
    pub port: u16,
    pub username: String,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Server {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub address: String,
    pub username: String,
    pub origin: String,
    pub node: String,
    pub vmid: u32,
    pub insecure: bool,
    pub security_policy: SecurityPolicy,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ssh: Option<Profile>,
}
impl Default for Server {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            kind: "direct".into(),
            address: String::new(),
            username: String::new(),
            origin: String::new(),
            node: String::new(),
            vmid: 0,
            insecure: false,
            security_policy: SecurityPolicy::PreferTls,
            ssh: None,
        }
    }
}
pub fn uuid() -> String {
    let t = random_token();
    format!(
        "{}-{}-{}-{}-{}",
        &t[..8],
        &t[8..12],
        &t[12..16],
        &t[16..20],
        &t[20..32]
    )
}
pub fn account(value: &str) -> bool {
    !value.is_empty() && !value.contains('\0') && value.len() <= 63
}
impl Server {
    pub fn mode(&self) -> usize {
        usize::from(self.kind == "direct")
    }
    pub fn subtitle(&self) -> String {
        if self.mode() == 0 {
            format!("{} / {}", self.node, self.vmid)
        } else {
            self.address.clone()
        }
    }
    pub fn validate(&mut self) -> Result<(), String> {
        secrets::credential_target(&self.id)?;
        if self.name.trim().is_empty() {
            return Err("请填写显示名称".into());
        }
        if let Some(p) = &self.ssh
            && (p.port == 0 || p.host.trim().is_empty() || p.username.trim().is_empty())
        {
            return Err("SSH 配置不完整".into());
        }
        match self.kind.as_str() {
            "pve" => {
                self.origin = pve::normalize_origin(&self.origin)?;
                self.node = pve::normalize_node(&self.node)?;
                if self.vmid == 0 {
                    return Err("请输入有效 VMID".into());
                }
                if self.username.is_empty() {
                    self.username = "root@pam".into()
                }
            }
            "direct" => {
                address::parse(&self.address)?;
                if !self.username.is_empty() && !account(&self.username) {
                    return Err("用户名最多为 63 个 UTF-8 字节，不能包含空字符".into());
                }
            }
            _ => return Err("未知的服务器类型".into()),
        }
        Ok(())
    }
    pub fn same_target(&self, other: &Self) -> bool {
        self.kind == other.kind
            && self.username == other.username
            && if self.mode() == 0 {
                self.origin == other.origin && self.node == other.node && self.vmid == other.vmid
            } else {
                self.address == other.address
            }
    }
}
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub scale_to_window: bool,
    pub view_only: bool,
    pub shared: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            scale_to_window: true,
            view_only: false,
            shared: true,
        }
    }
}
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Panels {
    pub mode: String,
    pub left_visible: bool,
    pub right_visible: bool,
}
impl Default for Panels {
    fn default() -> Self {
        Self {
            mode: String::new(),
            left_visible: true,
            right_visible: true,
        }
    }
}
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Config {
    #[serde(default = "schema")]
    pub schema_version: u32,
    pub servers: Vec<Server>,
    #[serde(default)]
    pub selected_id: String,
    #[serde(default)]
    pub settings: Settings,
    #[serde(default)]
    pub layout: Panels,
}
fn schema() -> u32 {
    1
}
impl Config {
    pub fn decode(mut v: serde_json::Value) -> Result<Self, String> {
        if let Some(items) = v["servers"].as_array_mut() {
            for item in items {
                if item.get("address").is_none()
                    && let Some(host) = item["host"].as_str()
                {
                    let address = match item["port"]
                        .as_u64()
                        .or_else(|| item["port"].as_str()?.parse().ok())
                    {
                        Some(p) if p > 0 => format!("{host}::{p}"),
                        _ => host.to_owned(),
                    };
                    item["address"] = address.into();
                }
            }
        }
        let mut c: Self = serde_json::from_value(v).map_err(|_| "配置格式无效，已停止保存")?;
        if c.schema_version != 1 {
            return Err("不支持的配置版本".into());
        }
        let mut ids = HashSet::new();
        for s in &mut c.servers {
            s.validate()?;
            if !ids.insert(s.id.to_ascii_lowercase()) {
                return Err("服务器 ID 重复".into());
            }
        }
        Ok(c)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn legacy_and_identity() {
        let c = Config::decode(
            json!({"servers":[{"id":"abc","name":"lab","host":"localhost","port":5902}]}),
        )
        .unwrap();
        let s = &c.servers[0];
        assert_eq!(s.address, "localhost::5902");
        let mut edit = s.clone();
        edit.name = "new".into();
        assert!(s.same_target(&edit));
        edit.username = "other".into();
        assert!(!s.same_target(&edit));
        assert_eq!(
            serde_json::to_value(c).unwrap()["servers"][0]["securityPolicy"],
            "preferTls"
        );
    }
    #[test]
    fn old_pve_profile_and_ssh_host() {
        let c=Config::decode(json!({"servers":[{"id":"abc","kind":"pve","name":"lab","node":"pve","vmid":100,"origin":"[2001:db8::1]:8006","ssh":{"host":"lab","port":2222,"username":"dev"}}]})).unwrap();
        let s = &c.servers[0];
        assert_eq!(pve::host(&s.origin).unwrap(), "2001:db8::1");
        assert_eq!(s.username, "root@pam");
        assert_eq!(s.ssh.as_ref().unwrap().port, 2222);
    }
    #[test]
    fn reject_unknown_and_duplicate() {
        let s = json!({"id":"aaa","name":"A","address":"localhost"});
        assert!(Config::decode(json!({"servers":[s,s]})).is_err());
        assert!(Config::decode(json!({"schemaVersion":2,"servers":[]})).is_err());
        assert!(!account(&"中".repeat(22)));
    }
}
