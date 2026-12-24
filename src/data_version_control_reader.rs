// Import the error helper - Purpose: A malformed file is a schema error
use crate::error_model::{error_model_configuration, Outcome};
// Import the path normalizer - Purpose: Declared paths are relative to the definition
use crate::location::location_normalize;
// Import the model - Purpose: The common form
use crate::pipeline_model::{CachingState, PipelineModel, StepRecord};
// Import the scalar helpers - Purpose: Shared by the readers
use crate::pipeline_reader::pipeline_reader_text;
// Import the value type - Purpose: Walk the parsed file
use serde_json::Value;

// Define a function that joins a working folder and a path - Purpose: Addresses stay as written
fn data_version_control_reader_path(folder: &str, path: &str) -> String {
    // Keep addresses and absolute paths - Purpose: They do not depend on the folder
    if path.contains("://") || path.starts_with('/') { path.to_string() } else { crate::location::location_resolve(folder, path) }
}

// Define a function that reads dvc.yaml stages - Purpose: Commands, dependencies, parameters and outputs
pub fn data_version_control_reader_parse(location: &str, document: &Value) -> Outcome<PipelineModel> {
    // Take the stage mapping - Purpose: Required
    let stages = document.get("stages").and_then(Value::as_object).ok_or_else(|| error_model_configuration(format!("{location} has no stages mapping")))?;
    // Collect the steps - Purpose: The result
    let mut steps = Vec::new();
    // Read each stage - Purpose: One stage is one step
    for (name, stage) in stages {
        // Start the step - Purpose: Name it
        let mut step = StepRecord::pipeline_model_step(name.clone());
        // Refuse a stage that is not a mapping - Purpose: Schema error
        if !stage.is_object() { return Err(error_model_configuration(format!("stage {name} in {location} is not a mapping"))); }
        // Templated stages are not expanded - Purpose: Report them rather than guess
        if stage.get("foreach").is_some() || stage.get("matrix").is_some() { step.unscannable_reason = Some("templated_stage".into()); steps.push(step); continue; }
        // Read the working folder - Purpose: Paths start there
        step.working_folder = stage.get("wdir").and_then(pipeline_reader_text).map(|w| location_normalize(&w)).unwrap_or_default();
        // Read the commands - Purpose: One string or a list of strings
        let commands: Vec<String> = match stage.get("cmd") { Some(Value::Array(list)) => list.iter().filter_map(pipeline_reader_text).collect(), Some(other) => pipeline_reader_text(other).into_iter().collect(), None => Vec::new() };
        // Require a command - Purpose: A stage without one is malformed
        if commands.is_empty() { return Err(error_model_configuration(format!("stage {name} in {location} has no cmd"))); }
        // Templated commands cannot be followed - Purpose: Report them
        if commands.iter().any(|c| c.contains("${")) { step.unscannable_reason = Some("templated_command".into()); }
        // Split into words - Purpose: A separator keeps commands apart
        step.command_words = commands.iter().flat_map(|c| c.split_whitespace().map(str::to_string).chain([";".to_string()])).collect();
        // Read dependencies and outputs - Purpose: Both are declared paths
        for key in ["deps", "outs", "metrics", "plots"] {
            // Visit each entry - Purpose: Text or a one key mapping with options
            for entry in stage.get(key).and_then(Value::as_array).into_iter().flatten() {
                // Take the path - Purpose: The key of a mapping entry
                let path = pipeline_reader_text(entry).or_else(|| entry.as_object().and_then(|m| m.keys().next().cloned()));
                // Record it - Purpose: Reading a declared path is covered
                if let Some(path) = path { step.declared_inputs.input_paths.insert(data_version_control_reader_path(&step.working_folder, &path)); }
            }
        }
        // Read the parameters - Purpose: Names, or a file with names
        for entry in stage.get("params").and_then(Value::as_array).into_iter().flatten() {
            // A plain name refers to params.yaml - Purpose: The default file is then read
            if let Some(parameter) = pipeline_reader_text(entry) { step.declared_inputs.parameter_names.insert(parameter); step.declared_inputs.input_paths.insert(data_version_control_reader_path(&step.working_folder, "params.yaml")); continue; }
            // A mapping names another file - Purpose: Record the file and the names
            for (file, names) in entry.as_object().into_iter().flatten() {
                // Record the file - Purpose: Reading it is covered
                step.declared_inputs.input_paths.insert(data_version_control_reader_path(&step.working_folder, file));
                // Record the names - Purpose: Declared parameters
                step.declared_inputs.parameter_names.extend(names.as_array().into_iter().flatten().filter_map(pipeline_reader_text));
            }
        }
        // Read the always changed flag - Purpose: Such a stage is never reused
        let always = stage.get("always_changed").and_then(Value::as_bool).unwrap_or(false);
        // A stage with no inputs and no outputs always runs - Purpose: The framework's own rule
        let callback = ["deps", "params", "outs", "metrics", "plots"].iter().all(|key| stage.get(*key).and_then(Value::as_array).is_none_or(Vec::is_empty));
        // Set the state - Purpose: Frozen stages stay enabled because they are always reused
        step.caching_state = if always || callback { CachingState::Disabled } else { CachingState::Enabled };
        // Keep the step - Purpose: Done with this stage
        steps.push(step);
    }
    // Return the model - Purpose: Name the framework
    Ok(PipelineModel { framework_name: "data_version_control".into(), steps })
}
