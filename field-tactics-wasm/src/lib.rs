use wasm_bindgen::prelude::*;

/// Build metadata from the rules core as a JSON string.
#[wasm_bindgen]
pub fn build_info() -> String {
    serde_json::to_string(&field_tactics_core::build_info()).expect("build info serializes")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_info_is_json() {
        let value: serde_json::Value = serde_json::from_str(&build_info()).unwrap();
        assert_eq!(value["rules_status"], "unconfirmed");
    }
}
