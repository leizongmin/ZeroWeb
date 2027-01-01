//! W3C WebDriver Cookie endpoints：会话 cookie 存储、校验与页面 document.cookie 同步。

use serde_json::{Map, Value, json};

use crate::session::{DriverError, Session};
use zero_protocol::message::{AutomationOperation, AutomationResult, AutomationValue};

#[derive(Debug, Clone)]
pub(crate) struct StoredCookie {
    pub(crate) name: String,
    pub(crate) value: String,
    pub(crate) path: String,
    pub(crate) domain: String,
    pub(crate) secure: bool,
    pub(crate) http_only: bool,
    pub(crate) same_site: String,
    pub(crate) expiry: Option<u64>,
}

fn invalid(message: &str) -> DriverError {
    DriverError::new("invalid argument", message)
}

fn url_parts(url: &str) -> Option<(String, String, String)> {
    let (scheme, rest) = url.split_once("://")?;
    let scheme = scheme.to_ascii_lowercase();
    if scheme != "http" && scheme != "https" {
        return None;
    }
    let rest = rest.split('#').next().unwrap_or(rest);
    let (authority, tail) = match rest.find('/') {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, "/"),
    };
    let host_port = authority.rsplit('@').next().unwrap_or(authority);
    let host = host_port.split(':').next().unwrap_or("").to_ascii_lowercase();
    if host.is_empty() {
        return None;
    }
    let path = tail.split('?').next().unwrap_or("/").to_string();
    let path = if path.is_empty() { "/".to_string() } else { path };
    Some((host, path, scheme))
}

fn default_path(path: &str) -> String {
    let Some(index) = path.rfind('/') else {
        return "/".to_string();
    };
    if index == 0 {
        return "/".to_string();
    }
    path[..index].to_string()
}

fn domain_matches(host: &str, domain: &str) -> bool {
    let d = domain.trim_start_matches('.').to_ascii_lowercase();
    if d.is_empty() {
        return false;
    }
    if host == d {
        return true;
    }
    if d.parse::<std::net::Ipv4Addr>().is_ok() || d.contains(':') {
        return false;
    }
    host.ends_with(&format!(".{d}"))
}

fn path_matches(request_path: &str, cookie_path: &str) -> bool {
    if request_path == cookie_path {
        return true;
    }
    if !request_path.starts_with(cookie_path) {
        return false;
    }
    cookie_path.ends_with('/') || request_path.as_bytes().get(cookie_path.len()) == Some(&b'/')
}

fn sync_page_cookies(session: &mut Session) {
    let Some((host, path, _)) = url_parts(session.current_url_value().as_str()) else {
        return;
    };
    let jar_script = "var out=[];try{if(globalThis.__zwCookieJarBridge&&typeof globalThis.__zwCookieJarBridge.getJar==='function'){\
        var jar=globalThis.__zwCookieJarBridge.getJar();for(var i=0;i<jar.length;i++){var c=jar[i];\
          out.push({name:c.name,value:c.value,domain:c.domain,path:c.path,secure:!!c.secure,httpOnly:!!c.httpOnly,\
            expiry:c.expiry==null?null:Math.floor(c.expiry/1000),sameSite:c.sameSite||'None'});}}}catch(e){}\
        return JSON.stringify(out);";
    let jar = session
        .request(AutomationOperation::ExecuteScript {
            script: jar_script.into(),
            arguments: Vec::new(),
        })
        .ok()
        .and_then(|result| match result {
            AutomationResult::Value(AutomationValue::String(text)) => serde_json::from_str::<Value>(&text).ok(),
            _ => None,
        })
        .and_then(|value| value.as_array().cloned())
        .unwrap_or_default();
    if !jar.is_empty() {
        for entry in jar {
            let name = entry.get("name").and_then(Value::as_str).unwrap_or("");
            if name.is_empty() {
                continue;
            }
            let value = entry.get("value").and_then(Value::as_str).unwrap_or("").to_string();
            let domain = entry.get("domain").and_then(Value::as_str).unwrap_or(&host).to_string();
            let cookie_path = entry
                .get("path")
                .and_then(Value::as_str)
                .map(str::to_string)
                .unwrap_or_else(|| default_path(&path));
            let secure = entry.get("secure").and_then(Value::as_bool).unwrap_or(false);
            let http_only = entry.get("httpOnly").and_then(Value::as_bool).unwrap_or(false);
            let expiry = entry.get("expiry").and_then(Value::as_u64);
            let same_site = entry
                .get("sameSite")
                .and_then(Value::as_str)
                .unwrap_or("None")
                .to_string();
            if let Some(existing) = session.cookies.iter_mut().find(|cookie| {
                cookie.name == name && (cookie.domain == domain || domain_matches(&host, &cookie.domain))
            }) {
                existing.value = value;
                existing.domain = domain;
                existing.path = cookie_path;
                existing.secure = secure;
                existing.http_only = http_only;
                existing.expiry = expiry;
                existing.same_site = same_site;
            } else {
                session.cookies.push(StoredCookie {
                    name: name.to_string(),
                    value,
                    path: cookie_path,
                    domain,
                    secure,
                    http_only,
                    same_site,
                    expiry,
                });
            }
        }
    }
}

fn clear_page_cookies(session: &mut Session) {
    let script = "try{var raw=String(document.cookie||'');\
                  var parts=raw.split(';');\
                  for(var i=0;i<parts.length;i++){var p=parts[i].trim();if(!p)continue;\
                    var n=p.split('=')[0].trim();if(!n)continue;\
                    document.cookie=n+'=;expires=Thu, 01 Jan 1970 00:00:00 GMT;path=/';\
                    document.cookie=n+'=;expires=Thu, 01 Jan 1970 00:00:00 GMT;path=/common';\
                  }}catch(e){}return 1;";
    let _ = session.request(AutomationOperation::ExecuteScript {
        script: script.into(),
        arguments: Vec::new(),
    });
}

fn validate_cookie(session: &Session, body: &Value) -> Result<StoredCookie, DriverError> {
    let cookie = body
        .get("cookie")
        .and_then(Value::as_object)
        .ok_or_else(|| invalid("cookie must be an object"))?;
    let name = cookie
        .get("name")
        .and_then(Value::as_str)
        .ok_or_else(|| invalid("cookie name must be a string"))?
        .to_string();
    let value = cookie
        .get("value")
        .and_then(Value::as_str)
        .ok_or_else(|| invalid("cookie value must be a string"))?
        .to_string();
    if name.is_empty() {
        return Err(invalid("cookie name must not be empty"));
    }
    let current_url = session.current_url_value();
    let (host, request_path, _) = url_parts(&current_url)
        .ok_or_else(|| DriverError::new("invalid cookie domain", "current URL does not support cookies"))?;
    let domain = if let Some(raw) = cookie.get("domain") {
        let raw = raw
            .as_str()
            .ok_or_else(|| DriverError::new("invalid cookie domain", "cookie domain must be a string"))?;
        if raw.is_empty() || raw.contains('/') || raw.contains(':') || raw.chars().any(|c| c.is_whitespace()) {
            return Err(DriverError::new("invalid cookie domain", "invalid cookie domain"));
        }
        let cleaned = raw.trim_start_matches('.').to_ascii_lowercase();
        if !domain_matches(&host, &cleaned) {
            return Err(DriverError::new(
                "invalid cookie domain",
                "cookie domain does not match current document domain",
            ));
        }
        cleaned
    } else {
        host.clone()
    };
    let path = match cookie.get("path") {
        Some(Value::String(path)) => path.clone(),
        Some(_) => return Err(invalid("cookie path must be a string")),
        None => default_path(&request_path),
    };
    let between = |key: &str| -> Result<Option<u64>, DriverError> {
        match cookie.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(value) => crate::capabilities::timeout_number(value)
                .map(Some)
                .ok_or_else(|| invalid("cookie expiry must be a non-negative safe integer")),
        }
    };
    let expiry = between("expiry")?;
    let secure = match cookie.get("secure") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(value)) => *value,
        Some(_) => return Err(invalid("cookie secure must be a boolean")),
    };
    let http_only = match cookie.get("httpOnly") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(value)) => *value,
        Some(_) => return Err(invalid("cookie httpOnly must be a boolean")),
    };
    let same_site = match cookie.get("sameSite") {
        None | Some(Value::Null) => "None".to_string(),
        Some(Value::String(value)) if ["None", "Lax", "Strict"].contains(&value.as_str()) => value.clone(),
        Some(_) => return Err(invalid("cookie sameSite must be None, Lax or Strict")),
    };
    Ok(StoredCookie {
        name,
        value,
        path,
        domain,
        secure,
        http_only,
        same_site,
        expiry,
    })
}

fn cookie_json(cookie: &StoredCookie) -> Value {
    let mut map = Map::new();
    map.insert("name".into(), json!(cookie.name));
    map.insert("value".into(), json!(cookie.value));
    map.insert("path".into(), json!(cookie.path));
    map.insert("domain".into(), json!(cookie.domain));
    map.insert("secure".into(), json!(cookie.secure));
    map.insert("httpOnly".into(), json!(cookie.http_only));
    map.insert("sameSite".into(), json!(cookie.same_site));
    if let Some(expiry) = cookie.expiry {
        map.insert("expiry".into(), json!(expiry));
    }
    Value::Object(map)
}

pub(crate) fn add_cookie(session: &mut Session, body: &Value) -> Result<(), DriverError> {
    let cookie = validate_cookie(session, body)?;
    session.cookies.retain(|existing| {
        !(existing.name == cookie.name && existing.domain == cookie.domain && existing.path == cookie.path)
    });
    session.cookies.push(cookie);
    Ok(())
}

pub(crate) fn delete_cookie(session: &mut Session, name: &str) -> Result<(), DriverError> {
    session.cookies.retain(|cookie| cookie.name != name);
    let clear_root = serde_json::to_string(&format!("{name}=;expires=Thu, 01 Jan 1970 00:00:00 GMT;path=/"))
        .unwrap_or_else(|_| "\"\"".into());
    let clear_common = serde_json::to_string(&format!("{name}=;expires=Thu, 01 Jan 1970 00:00:00 GMT;path=/common"))
        .unwrap_or_else(|_| "\"\"".into());
    let script = format!("try{{document.cookie={clear_root};document.cookie={clear_common};}}catch(e){{}}return 1;");
    let _ = session.request(AutomationOperation::ExecuteScript {
        script,
        arguments: Vec::new(),
    });
    Ok(())
}

pub(crate) fn delete_all_cookies(session: &mut Session) -> Result<(), DriverError> {
    session.cookies.clear();
    clear_page_cookies(session);
    Ok(())
}

fn active_cookies(session: &mut Session) -> Vec<StoredCookie> {
    sync_page_cookies(session);
    let Some((host, request_path, _)) = url_parts(session.current_url_value().as_str()) else {
        return Vec::new();
    };
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    session
        .cookies
        .retain(|cookie| cookie.expiry.is_none_or(|expiry| expiry > now));
    let mut visible: Vec<StoredCookie> = session
        .cookies
        .iter()
        .filter(|cookie| domain_matches(&host, &cookie.domain) && path_matches(&request_path, &cookie.path))
        .cloned()
        .collect();
    visible.sort_by_key(|cookie| std::cmp::Reverse(cookie.path.len()));
    visible
}

pub(crate) fn get_all_cookies(session: &mut Session) -> Result<Value, DriverError> {
    Ok(Value::Array(active_cookies(session).iter().map(cookie_json).collect()))
}

pub(crate) fn get_named_cookie(session: &mut Session, name: &str) -> Result<Value, DriverError> {
    active_cookies(session)
        .into_iter()
        .find(|cookie| cookie.name == name)
        .map(|cookie| cookie_json(&cookie))
        .ok_or_else(|| DriverError::new("no such cookie", "no cookie found with given name"))
}
