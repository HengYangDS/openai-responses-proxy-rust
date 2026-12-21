//! Transaction terminal effects and disposal, ported from `transaction/completion.py`.

use serde_json::Value;

use super::super::py;

/// Port of `reuses_retained_generation` (`transaction/completion.py:187`).
pub fn reuses_retained_generation(journal: &Value) -> Result<bool, String> {
    let transaction_id = py::dict_get(journal, "transaction_id")?.unwrap_or(Value::Null);
    let previous = py::dict_get(journal, "previous_predecessor")?.unwrap_or(Value::Null);
    Ok(py::py_eq(&transaction_id, &previous))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reuses_retained_generation_compares_missing_as_none() {
        assert!(reuses_retained_generation(&json!({})).unwrap());
        assert!(
            reuses_retained_generation(&json!({
                "transaction_id": "a",
                "previous_predecessor": "a"
            }))
            .unwrap()
        );
        assert!(
            !reuses_retained_generation(&json!({
                "transaction_id": "a",
                "previous_predecessor": "b"
            }))
            .unwrap()
        );
    }
}
