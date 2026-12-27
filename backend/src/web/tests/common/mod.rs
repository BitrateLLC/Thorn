use serde_json::Value;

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
