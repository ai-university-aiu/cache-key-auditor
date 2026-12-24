// Import the error helper - Purpose: A malformed file is a schema error
use crate::error_model::{error_model_configuration, Outcome};
// Import the model - Purpose: The common form
use crate::pipeline_model::{CachingState, EmbeddedSource, PipelineModel, StepRecord};
// Import the scalar helpers - Purpose: Shared by the readers
use crate::pipeline_reader::{pipeline_reader_line_of, pipeline_reader_text, pipeline_reader_words};
// Import the value type - Purpose: Walk the parsed file
use serde_json::Value;

// Define a function that says whether a key mentions an input - Purpose: Argo keys are written by hand
pub fn argo_reader_key_mentions(key: &str, name: &str) -> bool {
    // Build the reference text - Purpose: The documented placeholder form
    let reference = format!("inputs.parameters.{name}");
    // Also accept the bracket form - Purpose: Used by expressions
    let bracket = [format!("inputs.parameters['{name}']"), format!("inputs.parameters[\"{name}\"]")];
    // Match whole names only - Purpose: date must not match date_from
    key.match_indices(&reference).any(|(at, _)| !key[at + reference.len()..].starts_with(|c: char| c.is_alphanumeric() || c == '_' || c == '-')) || bracket.iter().any(|text| key.contains(text.as_str()))
}

// Define a function that reads Argo workflow files - Purpose: Script and container templates and memoization
pub fn argo_reader_parse(location: &str, text: &str, documents: &[Value]) -> Outcome<PipelineModel> {
    // Collect the steps - Purpose: The result
    let mut steps = Vec::new();
    // Visit each document - Purpose: A file may hold several templates sets
    for document in documents {
        // Cron workflows nest their workflow - Purpose: Find the templates
        let specification = document.pointer("/spec/workflowSpec").or_else(|| document.get("spec"));
        // Visit each template - Purpose: One template is one step
        for template in specification.and_then(|s| s.get("templates")).and_then(Value::as_array).into_iter().flatten() {
            // Read the name - Purpose: Required
            let name = template.get("name").and_then(Value::as_str).ok_or_else(|| error_model_configuration(format!("a template in {location} has no name")))?;
            // Find the runnable part - Purpose: A script or a container
            let script = template.get("script");
            // Take either form - Purpose: They share image, command and env
            let runner = script.or_else(|| template.get("container"));
            // Read the memoize setting - Purpose: Without it nothing is reused
            let memoize = template.get("memoize");
            // Graph templates without memoization have no result of their own - Purpose: Their parts are templates
            if runner.is_none() && memoize.is_none() { continue; }
            // Start the step - Purpose: Name it
            let mut step = StepRecord::pipeline_model_step(name);
            // Set the state - Purpose: Only memoized templates are reused
            step.caching_state = if memoize.is_some() { CachingState::Enabled } else { CachingState::Disabled };
            // Read the hand written key - Purpose: It alone decides reuse
            let key = memoize.and_then(|m| m.get("key")).and_then(Value::as_str).unwrap_or("");
            // Refuse memoization without a key - Purpose: The framework requires it
            if memoize.is_some() && key.is_empty() { return Err(error_model_configuration(format!("template {name} in {location} memoizes without a key"))); }
            // Read parameters - Purpose: Those outside the key are unkeyed
            for parameter in template.pointer("/inputs/parameters").and_then(Value::as_array).into_iter().flatten().filter_map(|p| p.get("name").and_then(pipeline_reader_text)) {
                // Note a parameter the key leaves out - Purpose: Changing it would reuse the old result
                if !argo_reader_key_mentions(key, &parameter) { step.declared_inputs.unkeyed_names.insert(parameter.clone()); }
                // Declare it - Purpose: It is still a declared input
                step.declared_inputs.parameter_names.insert(parameter);
            }
            // Read artifacts - Purpose: Their contents never enter the key
            for artifact in template.pointer("/inputs/artifacts").and_then(Value::as_array).into_iter().flatten() {
                // Record the name as unkeyed - Purpose: A key cannot hold the contents
                if let Some(artifact_name) = artifact.get("name").and_then(Value::as_str) { step.declared_inputs.unkeyed_names.insert(artifact_name.to_string()); step.declared_inputs.artifact_names.insert(artifact_name.to_string()); }
                // Record the path - Purpose: Reading it is a declared read
                if let Some(path) = artifact.get("path").and_then(Value::as_str) { step.declared_inputs.input_paths.insert(path.to_string()); }
            }
            // A memoized graph template is not analyzed - Purpose: Say so
            let Some(runner) = runner else { step.unscannable_reason = Some("memoized_graph_template".into()); steps.push(step); continue };
            // Read the image - Purpose: Checked for a digest
            step.image_reference = runner.get("image").and_then(pipeline_reader_text);
            // Read fixed environment values - Purpose: valueFrom can change without the file changing
            for setting in runner.get("env").and_then(Value::as_array).into_iter().flatten() { if let (Some(variable), Some(_)) = (setting.get("name").and_then(Value::as_str), setting.get("value")) { step.declared_inputs.environment_settings.insert(variable.to_string()); } }
            // Join command and arguments - Purpose: They name the script
            step.command_words = [pipeline_reader_words(runner.get("command")), pipeline_reader_words(runner.get("args"))].concat();
            // Read an inline script - Purpose: Code held in the definition
            if let Some(source) = script.and_then(|s| s.get("source")).and_then(Value::as_str) {
                // Find the program that runs it - Purpose: Only Python is read
                let runs_python = step.command_words.first().is_some_and(|word| word.rsplit('/').next().unwrap_or("").starts_with("python"));
                // Place the code - Purpose: Line numbers within the definition file
                let first_line = source.lines().find(|l| !l.trim().is_empty()).map(|l| pipeline_reader_line_of(text, l.trim())).unwrap_or(0);
                // Keep Python code, else report - Purpose: Never treat a shell script as clean
                if runs_python { step.embedded_source = Some(EmbeddedSource { location: format!("{location}#{name}"), text: source.to_string(), line_offset: first_line.saturating_sub(1), function_name: None }); } else { step.unscannable_reason = Some("not_python".into()); }
            }
            // Keep the step - Purpose: Done with this template
            steps.push(step);
        }
    }
    // Refuse a file without any step - Purpose: An empty scan must not look clean
    if steps.is_empty() { return Err(error_model_configuration(format!("{location} holds no container or script template"))); }
    // Return the model - Purpose: Name the framework
    Ok(PipelineModel { framework_name: "argo_workflows".into(), steps })
}
