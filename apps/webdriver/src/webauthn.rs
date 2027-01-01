//! W3C WebDriver WebAuthn 虚拟认证器状态与参数校验。
//!
//! 实现 `POST /webauthn/authenticator` 及其 credentials / props / uv 子端点：
//! 校验 protocol/transport/credential/属性类型，按会话保存虚拟认证器与凭证。

use serde_json::{Map, Value};

use crate::session::{DriverError, Session, VirtualAuthenticator};

fn invalid(message: &str) -> DriverError {
    DriverError::new("invalid argument", message)
}

fn object<'a>(value: &'a Value, what: &str) -> Result<&'a Map<String, Value>, DriverError> {
    value
        .as_object()
        .ok_or_else(|| invalid(&format!("{what} must be an object")))
}

fn required_string<'a>(map: &'a Map<String, Value>, key: &str) -> Result<&'a str, DriverError> {
    map.get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| invalid(&format!("{key} must be a string")))
}

fn optional_bool(map: &Map<String, Value>, key: &str) -> Result<(), DriverError> {
    if let Some(value) = map.get(key)
        && !value.is_boolean()
    {
        return Err(invalid(&format!("{key} must be a boolean")));
    }
    Ok(())
}

fn sign_count_value(value: &Value) -> Result<Option<u64>, DriverError> {
    match value {
        Value::Null => Ok(None),
        Value::Number(number) => number
            .as_u64()
            .filter(|value| *value <= u32::MAX as u64)
            .map(Some)
            .ok_or_else(|| invalid("signCount must be null or a 32-bit unsigned integer")),
        _ => Err(invalid("signCount must be null or a 32-bit unsigned integer")),
    }
}

pub(crate) fn new_authenticator_id(session: &mut Session) -> String {
    let id = format!("auth-{}", session.next_authenticator_id);
    session.next_authenticator_id += 1;
    id
}

pub(crate) fn add_virtual_authenticator(session: &mut Session, body: &Value) -> Result<String, DriverError> {
    let map = object(body, "authenticator config")?;
    let protocol = required_string(map, "protocol")?;
    if !["ctap1/u2f", "ctap2", "ctap2_1"].contains(&protocol) {
        return Err(invalid("invalid protocol"));
    }
    let transport = required_string(map, "transport")?;
    if !["usb", "nfc", "ble", "internal", "hybrid", "smart-card"].contains(&transport) {
        return Err(invalid("invalid transport"));
    }
    for key in [
        "hasResidentKey",
        "hasUserVerification",
        "isUserConsenting",
        "isUserVerified",
    ] {
        optional_bool(map, key)?;
    }
    let id = new_authenticator_id(session);
    let authenticator = VirtualAuthenticator {
        is_user_verified: map.get("isUserVerified").and_then(Value::as_bool).unwrap_or(false),
        credentials: Vec::new(),
    };
    session.virtual_authenticators.insert(id.clone(), authenticator);
    Ok(id)
}

fn authenticator_mut<'a>(
    session: &'a mut Session,
    authenticator_id: &str,
) -> Result<&'a mut VirtualAuthenticator, DriverError> {
    session
        .virtual_authenticators
        .get_mut(authenticator_id)
        .ok_or_else(|| invalid("unknown authenticator id"))
}

pub(crate) fn remove_virtual_authenticator(session: &mut Session, authenticator_id: &str) -> Result<(), DriverError> {
    session
        .virtual_authenticators
        .remove(authenticator_id)
        .map(|_| ())
        .ok_or_else(|| invalid("unknown authenticator id"))
}

pub(crate) fn add_credential(session: &mut Session, authenticator_id: &str, body: &Value) -> Result<(), DriverError> {
    let credential = object(body, "credential")?;
    let credential_id = required_string(credential, "credentialId")?;
    let is_resident = credential
        .get("isResidentCredential")
        .and_then(Value::as_bool)
        .ok_or_else(|| invalid("isResidentCredential must be a boolean"))?;
    let _rp_id = required_string(credential, "rpId")?;
    let _private_key = required_string(credential, "privateKey")?;
    let sign_count = credential
        .get("signCount")
        .ok_or_else(|| invalid("signCount is required"))?;
    sign_count_value(sign_count)?;
    if let Some(user_handle) = credential.get("userHandle")
        && !user_handle.is_string()
    {
        return Err(invalid("userHandle must be a string"));
    }
    if is_resident && credential.get("userHandle").and_then(Value::as_str).is_none() {
        return Err(invalid("resident credential requires userHandle"));
    }
    if let Some(large_blob) = credential.get("largeBlob")
        && !large_blob.is_string()
    {
        return Err(invalid("largeBlob must be a string"));
    }
    let authenticator = authenticator_mut(session, authenticator_id)?;
    if let Some(existing) = authenticator
        .credentials
        .iter_mut()
        .find(|item| item.get("credentialId").and_then(Value::as_str) == Some(credential_id))
    {
        *existing = Value::Object(credential.clone());
    } else {
        authenticator.credentials.push(Value::Object(credential.clone()));
    }
    Ok(())
}

pub(crate) fn get_credentials(session: &mut Session, authenticator_id: &str) -> Result<Value, DriverError> {
    let authenticator = authenticator_mut(session, authenticator_id)?;
    Ok(Value::Array(authenticator.credentials.clone()))
}

pub(crate) fn remove_credential(
    session: &mut Session,
    authenticator_id: &str,
    credential_id: &str,
) -> Result<(), DriverError> {
    let authenticator = authenticator_mut(session, authenticator_id)?;
    let before = authenticator.credentials.len();
    authenticator
        .credentials
        .retain(|item| item.get("credentialId").and_then(Value::as_str) != Some(credential_id));
    if authenticator.credentials.len() == before {
        return Err(invalid("unknown credential id"));
    }
    Ok(())
}

pub(crate) fn remove_all_credentials(session: &mut Session, authenticator_id: &str) -> Result<(), DriverError> {
    let authenticator = authenticator_mut(session, authenticator_id)?;
    authenticator.credentials.clear();
    Ok(())
}

pub(crate) fn set_credential_properties(
    session: &mut Session,
    authenticator_id: &str,
    credential_id: &str,
    body: &Value,
) -> Result<(), DriverError> {
    let properties = object(body, "credential properties")?;
    let authenticator = authenticator_mut(session, authenticator_id)?;
    let credential = authenticator
        .credentials
        .iter_mut()
        .find(|item| item.get("credentialId").and_then(Value::as_str) == Some(credential_id))
        .ok_or_else(|| invalid("unknown credential id"))?;
    if let Some(value) = properties.get("backupEligibility")
        && !value.is_boolean()
    {
        return Err(invalid("backupEligibility must be a boolean"));
    }
    if let Some(value) = properties.get("backupState")
        && !value.is_boolean()
    {
        return Err(invalid("backupState must be a boolean"));
    }
    if let Some(value) = properties.get("signCount") {
        sign_count_value(value)?;
    }
    let map = credential
        .as_object_mut()
        .ok_or_else(|| invalid("stored credential is malformed"))?;
    for key in ["backupEligibility", "backupState", "signCount"] {
        if let Some(value) = properties.get(key) {
            map.insert(key.to_string(), value.clone());
        }
    }
    Ok(())
}

pub(crate) fn set_user_verified(
    session: &mut Session,
    authenticator_id: &str,
    body: &Value,
) -> Result<(), DriverError> {
    let map = object(body, "uv parameters")?;
    let verified = map
        .get("isUserVerified")
        .and_then(Value::as_bool)
        .ok_or_else(|| invalid("isUserVerified must be a boolean"))?;
    let authenticator = authenticator_mut(session, authenticator_id)?;
    authenticator.is_user_verified = verified;
    Ok(())
}
