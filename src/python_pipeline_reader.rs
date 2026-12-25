// Import the error helper - Purpose: A file without components is a schema error
use crate::error_model::{error_model_configuration, Outcome};
// Import the model - Purpose: The common form
use crate::pipeline_model::{CachingState, EmbeddedSource, PipelineModel, StepRecord};
// Import the parser front - Purpose: Read the file without importing it
use crate::python_reader::{python_reader_parse, python_reader_components};

// Define a function that reads decorated component functions - Purpose: Python pipeline files
pub fn python_pipeline_reader_parse(location: &str, text: &str) -> Outcome<PipelineModel> {
    // Parse the file - Purpose: A broken definition is a schema error
    let module = python_reader_parse(text).map_err(|reason| error_model_configuration(format!("{location} cannot be parsed: {reason}")))?;
    // Collect the steps - Purpose: One per component function
    let mut steps = Vec::new();
    // Visit each component - Purpose: Found by decorator name
    for component in python_reader_components(&module) {
        // Start the step - Purpose: Named after the function
        let mut step = StepRecord::pipeline_model_step(component.function_name.clone());
        // Set the state - Purpose: Disabled only when every call turns caching off
        step.caching_state = if component.caching_disabled { CachingState::Disabled } else { CachingState::Unknown };
        // Record parameters - Purpose: Part of the key
        step.declared_inputs.parameter_names = component.parameter_names.clone();
        // Record input artifacts - Purpose: Paths taken from them are declared
        step.declared_inputs.artifact_names = component.artifact_names.clone();
        // Record the base image - Purpose: Checked for a digest
        step.image_reference = component.base_image.clone().or_else(|| component.uses_default_image.then(|| "python (default image of the kit)".to_string()));
        // Remember where the component starts - Purpose: Searches begin here
        step.definition_line = component.decorator_line;
        // The default image is written nowhere - Purpose: Point at the decorator
        if component.uses_default_image { step.definition_lines.insert("image".into(), component.decorator_line); }
        // Record the packages - Purpose: Checked for exact versions
        step.package_requirements = component.packages.clone();
        // Point at the function - Purpose: Line numbers are the file's own
        step.embedded_source = Some(EmbeddedSource { location: location.to_string(), text: text.to_string(), line_offset: 0, function_name: Some(component.function_name) });
        // Keep the step - Purpose: Done
        steps.push(step);
    }
    // Refuse a file without components - Purpose: An empty scan must not look clean
    if steps.is_empty() { return Err(error_model_configuration(format!("{location} declares no component function"))); }
    // Return the model - Purpose: Python files compile to Kubeflow caching
    Ok(PipelineModel { framework_name: "python_pipeline".into(), steps })
}
