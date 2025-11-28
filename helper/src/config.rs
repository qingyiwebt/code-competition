use std::{collections::HashMap, fs::File, io::Read, path::Path};

use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct Config {
    pub build_config: BuildConfig,
    pub test_config: TestConfig,
    pub save_config: SaveConfig,
}

#[derive(Debug, Deserialize)]
pub struct BuildConfig {
    pub build_commands: HashMap<String, String>,
    pub input_name: String,
    pub output_name: String,
}

#[derive(Debug, Deserialize)]
pub struct TestConfig {
    pub input_case: String,
    pub output_case: String,
    pub actual_output: String,
    pub time_limit: i32,
    pub output_limit: i32,
}

#[derive(Debug, Deserialize)]
pub struct SaveConfig {
    pub include_files: Vec<String>,
}

impl Config {
    pub fn load(path: impl AsRef<Path>) -> Result<Self, anyhow::Error> {
        let mut file = File::open(path)?;
        let mut content = String::new();
        file.read_to_string(&mut content)?;
        drop(file);

        Ok(toml::from_str(&content)?)
    }
}
