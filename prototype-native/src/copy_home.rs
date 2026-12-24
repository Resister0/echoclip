//! Home's "Copy for Discord": a size Discord takes, also when the Copy button's own size is Full size. That is the default, and a clip
//! of 30 s has about 75 MB then, which Discord refused (23 Dec 2026). Full size picked by hand stays full.
use serde_json::Value;

/// settings.json: a Copy size was picked as the button's own
pub const PICKED: &str = "copy_picked";

/// copy.rs's key: "" = the button's own size
fn key(st: &Value) -> &'static str {
    let own = st.get("copy_default").and_then(Value::as_str).unwrap_or("full");
    if own == "full" && st.get(PICKED).and_then(Value::as_bool) != Some(true) { "free" } else { "" }
}
pub fn size() -> &'static str {
    key(&crate::library::echo_settings().unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::key;
    use serde_json::json;

    #[test]
    fn it_fits_unless_full_size_was_picked() {
        assert_eq!(key(&json!({})), "free");
        assert_eq!(key(&json!({"copy_default": "full"})), "free", "the default, as the recorder saves it");
        assert_eq!(key(&json!({"copy_default": "full", "copy_picked": true})), "");
        assert_eq!(key(&json!({"copy_default": "nitro"})), "", "the button's own size");
    }
}
