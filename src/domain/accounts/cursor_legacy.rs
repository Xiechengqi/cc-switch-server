//! Read the original subscription identity of stored Cursor accounts for historical usage.
use super::store::Account;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use serde_json::Value;

pub fn cursor_subject_from_account(account: &Account) -> Option<String> {
    cursor_subject_from_values(
        account.profile.as_ref(),
        account.raw.as_ref(),
        account.access_token.as_deref(),
    )
}

fn cursor_subject_from_values(
    profile: Option<&Value>,
    raw: Option<&Value>,
    access_token: Option<&str>,
) -> Option<String> {
    for value in [profile, raw].into_iter().flatten() {
        if let Some(subject) = string_at(
            value,
            &[
                "/cursorIdentity/subject",
                "/workosUserId",
                "/sub",
                "/profileRaw/sub",
                "/profile/sub",
            ],
        ) {
            return Some(subject);
        }
        if let Some(token) = string_at(
            value,
            &[
                "/accessToken",
                "/access_token",
                "/token/accessToken",
                "/token/access_token",
            ],
        ) {
            if let Some(subject) = cursor_workos_user_id_from_access_token(&token) {
                return Some(subject);
            }
        }
    }
    access_token.and_then(cursor_workos_user_id_from_access_token)
}

fn cursor_workos_user_id_from_access_token(access_token: &str) -> Option<String> {
    let (composite_subject, access_token) = cursor_access_token_parts(access_token);
    composite_subject.map(str::to_string).or_else(|| {
        let claims = decode_jwt_claims(access_token)?;
        string_at(&claims, &["/sub", "/user_id"])
    })
}

fn cursor_access_token_parts(access_token: &str) -> (Option<&str>, &str) {
    let access_token = access_token.trim();
    if let Some((subject, token)) = access_token.split_once("::") {
        let subject = subject.trim();
        let token = token.trim();
        if !subject.is_empty() && !token.is_empty() {
            return (Some(subject), token);
        }
    }
    if let Some(index) = find_encoded_cursor_token_delimiter(access_token) {
        let subject = access_token[..index].trim();
        let token = access_token[index + 6..].trim();
        if !subject.is_empty() && !token.is_empty() {
            return (Some(subject), token);
        }
    }
    (None, access_token)
}

fn find_encoded_cursor_token_delimiter(value: &str) -> Option<usize> {
    value
        .as_bytes()
        .windows(6)
        .position(|window| window.eq_ignore_ascii_case(b"%3a%3a"))
}

fn decode_jwt_claims(token: &str) -> Option<Value> {
    let payload = token.split('.').nth(1)?;
    let decoded = URL_SAFE_NO_PAD.decode(payload).ok()?;
    serde_json::from_slice(&decoded).ok()
}

fn string_at(value: &Value, pointers: &[&str]) -> Option<String> {
    pointers.iter().find_map(|pointer| {
        value
            .pointer(pointer)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
    })
}
