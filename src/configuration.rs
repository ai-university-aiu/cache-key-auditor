// Import the error type - Purpose: Bad configuration is exit code two
use crate::error_model::{error_model_configuration, Outcome};
// Import the schema check - Purpose: Unknown settings are mistakes
use crate::schema_registry::schema_registry_validate;
// Import the strict parser - Purpose: Refuse duplicate keys
use crate::strict_document::strict_document_json;
// Import the deserializer - Purpose: Read settings
use serde::Deserialize;
// Import the ordered map - Purpose: Stable order
use std::collections::BTreeMap;

// Derive common behavior - Purpose: Read from JSON with defaults
#[derive(Debug, Clone, Deserialize)]
// Fill missing fields from the default - Purpose: Every setting is optional
#[serde(default)]
// Define the settings of a configuration file - Purpose: The published shape
pub struct Configuration {
    // Files to skip - Purpose: Star patterns
    pub ignore_patterns: Vec<String>,
    // Largest file read - Purpose: Bounded work
    pub maximum_file_bytes: usize,
    // Longest waiver - Purpose: Waivers must be renewed
    pub maximum_waiver_days: i64,
    // Step name to source file - Purpose: When the command does not say
    pub step_source_map: BTreeMap<String, String>,
    // Whether blind spots fail the run - Purpose: Strict teams
    pub fail_on_cannot_see: bool,
    // Waiver file - Purpose: Default for the option
    pub waiver_file_location: Option<String>,
}

// Implement the defaults - Purpose: Used without a file
impl Default for Configuration {
    // Give the default settings - Purpose: One mebibyte and ninety days
    fn default() -> Self { Configuration { ignore_patterns: Vec::new(), maximum_file_bytes: 1_048_576, maximum_waiver_days: 90, step_source_map: BTreeMap::new(), fail_on_cannot_see: false, waiver_file_location: None } }
}

// Define a function that reads a configuration file - Purpose: Validate, then read
pub fn configuration_parse(text: &str, name: &str) -> Outcome<Configuration> {
    // Parse strictly - Purpose: Refuse duplicate keys
    let document = strict_document_json(text, name)?;
    // Check the schema - Purpose: Refuse unknown settings
    schema_registry_validate("configuration_file", &document)?;
    // Read the settings - Purpose: Defaults fill the rest
    serde_json::from_value(document).map_err(|_| error_model_configuration(format!("{name} cannot be read as settings")))
}
