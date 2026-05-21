use serde::Serialize;

pub fn print_header(title: &str) {
    println!("=== {title} ===");
}

pub fn print_key_value(key: &str, value: impl std::fmt::Display) {
    println!("{key}: {value}");
}

pub fn to_json<T: Serialize>(value: &T) -> serde_json::Result<String> {
    serde_json::to_string_pretty(value)
}
