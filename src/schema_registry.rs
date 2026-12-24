// Import the error helper - Purpose: A schema failure is exit code two
use crate::error_model::{error_model_configuration, Outcome};
// Import the value type - Purpose: Documents are JSON values
use serde_json::Value;

// Define the published schemas - Purpose: Built into the program so no file is needed
pub const SCHEMA_REGISTRY_SCHEMAS: [(&str, &str); 6] = [
    // The report schema - Purpose: Output contract
    ("audit_report", include_str!("../schemas/audit_report.schema.json")),
    // The configuration schema - Purpose: Input contract
    ("configuration_file", include_str!("../schemas/configuration_file.schema.json")),
    // The error schema - Purpose: Failure contract
    ("error_response", include_str!("../schemas/error_response.schema.json")),
    // The profile schema - Purpose: Framework data contract
    ("framework_profiles", include_str!("../schemas/framework_profiles.schema.json")),
    // The rule schema - Purpose: Rule data contract
    ("hazard_rules", include_str!("../schemas/hazard_rules.schema.json")),
    // The waiver schema - Purpose: Waiver contract
    ("waiver_file", include_str!("../schemas/waiver_file.schema.json")),
];

// Define a function that checks a document against a named schema - Purpose: Every input and output can be checked
pub fn schema_registry_validate(schema_name: &str, document: &Value) -> Outcome<()> {
    // Find the schema - Purpose: An unknown name is a configuration error
    let text = SCHEMA_REGISTRY_SCHEMAS.iter().find(|(name, _)| *name == schema_name).map(|(_, text)| *text).ok_or_else(|| error_model_configuration(format!("there is no schema named {schema_name}")))?;
    // Parse the schema - Purpose: It ships with the program
    let schema: Value = serde_json::from_str(text).map_err(|_| error_model_configuration("a built in schema is damaged"))?;
    // Compile it - Purpose: No remote references are used
    let validator = jsonschema::validator_for(&schema).map_err(|_| error_model_configuration("a built in schema cannot be compiled"))?;
    // Report the first problem by path only - Purpose: Values might be secrets
    match validator.iter_errors(document).next() { None => Ok(()), Some(problem) => Err(error_model_configuration(format!("the document does not match the {schema_name} schema at \"{}\"", problem.instance_path()))) }
}
