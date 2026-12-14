//! The community apps, generated from the Airwaves OS catalog by
//! tools/gen-catalog.py (catalog.json sits next to this file).

use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Deserialize)]
pub struct Field {
    pub key: String,
    pub kind: String,
    pub required: bool,
    pub default: String,
    pub options: Vec<String>,
    pub label: String,
    pub help: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct App {
    pub id: String,
    pub group: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub image: String,
    pub needs_sdr: bool,
    pub sdr_types: Vec<String>,
    pub ports: Vec<String>,
    pub web_port: String,
    #[allow(dead_code)]
    pub env: BTreeMap<String, String>,
    pub fields: Vec<Field>,
    pub notes: Vec<String>,
}

pub fn load() -> Vec<App> {
    serde_json::from_str(include_str!("catalog.json")).expect("catalog.json is generated and valid")
}
