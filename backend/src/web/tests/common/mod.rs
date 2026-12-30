use serde_json::{Value, json};

/// What an API answer carries: `data` of a success, the whole `{code, message, data}` of an
/// error. Fails if the answer does not have that shape.
pub fn open(status: http::StatusCode, bytes: &[u8]) -> Value {
    let mut body: Value = serde_json::from_slice(bytes)
        .unwrap_or_else(|e| panic!("{status}: {e}: {}", String::from_utf8_lossy(bytes)));
    let keys: Vec<&String> = body.as_object().expect("an object").keys().collect();
    assert_eq!(keys, ["code", "data", "message"], "{body}");
    if status.is_success() {
        assert_eq!((&body["code"], &body["message"]), (&0.into(), &"ok".into()));
        return body["data"].take();
    }
    assert_eq!(body["code"], status.as_u16());
    assert!(body["data"].is_null() && !body["message"].as_str().unwrap().is_empty());
    body
}

/// A request for a discount that everybody uses with the same `code`: the fields of the
/// batch and those of the discount side by side in `fields`.
#[allow(dead_code)]
pub fn shared_discount(fields: Value) -> Value {
    let mut effect = json!({ "kind": "discount", "scope": "plans" });
    let mut req = json!({});
    for (key, value) in fields.as_object().unwrap() {
        let of_batch = [
            "code",
            "name",
            "max_uses",
            "per_user_limit",
            "expires_at",
            "enabled",
        ];
        let to = if of_batch.contains(&key.as_str()) {
            &mut req
        } else {
            &mut effect
        };
        to[key] = value.clone();
    }
    req["effect"] = effect;
    req
}
