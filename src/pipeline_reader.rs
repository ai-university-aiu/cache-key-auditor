// Import the error helper - Purpose: An unknown file is a schema error
use crate::error_model::{error_model_configuration, Outcome};
// Import the model - Purpose: The common result
use crate::pipeline_model::PipelineModel;
// Import the strict parser - Purpose: Refuse duplicate keys
use crate::strict_document::strict_document_yaml;
// Import the value type - Purpose: Look at the parsed shape
use serde_json::Value;

// Define a function that reads a pipeline definition - Purpose: Choose the framework by content
pub fn pipeline_reader_read(location: &str, text: &str) -> Outcome<PipelineModel> {
    // Python files declare components with decorators - Purpose: Read without importing
    if location.ends_with(".py") { return crate::python_pipeline_reader::python_pipeline_reader_parse(location, text); }
    // Parse the YAML stream - Purpose: All other forms are YAML
    let documents = strict_document_yaml(text, location)?;
    // Take the first document - Purpose: It names the form
    let first = documents.first().cloned().unwrap_or(Value::Null);
    // Compiled Kubeflow files hold these two sections - Purpose: Recognize them
    if first.get("deploymentSpec").is_some() && first.get("root").is_some() { return crate::kubeflow_reader::kubeflow_reader_parse(location, text, &first); }
    // Argo files name their interface version - Purpose: Recognize them
    if first.get("apiVersion").and_then(Value::as_str).is_some_and(|v| v.starts_with("argoproj.io/")) { return crate::argo_reader::argo_reader_parse(location, text, &documents); }
    // Data Version Control files hold stages - Purpose: Recognize them
    if first.get("stages").is_some_and(Value::is_object) { return crate::data_version_control_reader::data_version_control_reader_parse(location, &first); }
    // Refuse anything else - Purpose: Never report a clean scan of an unknown file
    Err(error_model_configuration(format!("{location} is not a pipeline definition form the tool knows")))
}

// Define a function that reads a scalar as text - Purpose: YAML numbers and booleans are words too
pub fn pipeline_reader_text(value: &Value) -> Option<String> {
    // Choose by shape - Purpose: Lists and mappings have no text
    match value { Value::String(text) => Some(text.clone()), Value::Number(n) => Some(n.to_string()), Value::Bool(b) => Some(b.to_string()), _ => None }
}

// Define a function that reads a list of scalars - Purpose: Commands and arguments
pub fn pipeline_reader_words(value: Option<&Value>) -> Vec<String> {
    // Collect the scalar items - Purpose: Missing lists are empty
    value.and_then(Value::as_array).map(|items| items.iter().filter_map(pipeline_reader_text).collect()).unwrap_or_default()
}

// Define a function that finds the line holding some text - Purpose: Point at definition hazards
pub fn pipeline_reader_line_of(text: &str, needle: &str) -> usize {
    // Return the first matching line, or zero - Purpose: Zero means the line is not known
    text.lines().position(|line| line.contains(needle)).map(|index| index + 1).unwrap_or(0)
}
