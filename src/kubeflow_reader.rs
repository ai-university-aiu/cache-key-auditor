// Import the line index - Purpose: Point hazards at the right line
use crate::definition_lines::definition_lines_index;
// Import the error helper - Purpose: A malformed file is a schema error
use crate::error_model::{error_model_configuration, Outcome};
// Import the model - Purpose: The common form
use crate::pipeline_model::{CachingState, EmbeddedSource, PipelineModel, StepRecord};
// Import the scalar helpers - Purpose: Shared by the readers
use crate::pipeline_reader::{pipeline_reader_text, pipeline_reader_words};
// Import the value type - Purpose: Walk the parsed file
use serde_json::Value;

// Define a function that collects installed packages from a shell script - Purpose: The compiler writes a pip install line
pub fn kubeflow_reader_packages(script: &str) -> Vec<String> {
    // Collect the requirements - Purpose: The result
    let mut packages = Vec::new();
    // Visit each pip install command - Purpose: There may be several
    for (position, _) in script.match_indices("pip install") {
        // Take the text up to the end of the command - Purpose: Stop at the next shell command
        let rest = script[position + "pip install".len()..].split("&&").next().unwrap_or("").split('\n').next().unwrap_or("");
        // Split on single quotes - Purpose: The compiler quotes every requirement
        for (index, piece) in rest.split('\'').enumerate() {
            // Odd pieces are quoted - Purpose: Options are skipped
            if index % 2 == 1 && !piece.starts_with('-') { packages.push(piece.to_string()); }
        }
    }
    // Return the list - Purpose: Done
    packages
}

// Define a function that reads a compiled Kubeflow file - Purpose: Tasks, executors and embedded code
pub fn kubeflow_reader_parse(location: &str, text: &str, document: &Value) -> Outcome<PipelineModel> {
    // Take the components - Purpose: Each task refers to one
    let components = document.get("components").and_then(Value::as_object).ok_or_else(|| error_model_configuration(format!("{location} has no components")))?;
    // Take the executors - Purpose: They hold image and command
    let executors = document.pointer("/deploymentSpec/executors").and_then(Value::as_object);
    // Gather every task list - Purpose: Nested pipelines have their own
    let mut task_lists: Vec<(&str, &Value)> = Vec::new();
    // Add the root tasks - Purpose: The top level
    if let Some(tasks) = document.pointer("/root/dag/tasks") { task_lists.push(("", tasks)); }
    // Add the nested tasks - Purpose: Components that are themselves graphs
    for (name, component) in components { if let Some(tasks) = component.pointer("/dag/tasks") { task_lists.push((name, tasks)); } }
    // Index the lines of every value - Purpose: Hazards name their place
    let lines = definition_lines_index(text).into_iter().next().unwrap_or_default();
    // Collect the steps - Purpose: The result
    let mut steps = Vec::new();
    // Visit every task list - Purpose: All levels
    for (parent, tasks) in task_lists {
        // Visit each task - Purpose: One task is one step
        for (task_name, task) in tasks.as_object().into_iter().flatten() {
            // Find the component - Purpose: A dangling reference is malformed
            let reference = task.pointer("/componentRef/name").and_then(Value::as_str).unwrap_or("");
            // Look it up - Purpose: Required
            let component = components.get(reference).ok_or_else(|| error_model_configuration(format!("task {task_name} in {location} names no component")))?;
            // Graph components are covered by their own tasks - Purpose: No code of their own
            let Some(label) = component.get("executorLabel").and_then(Value::as_str) else { continue };
            // Start the step - Purpose: Nested names carry the parent
            let mut step = StepRecord::pipeline_model_step(if parent.is_empty() { task_name.clone() } else { format!("{}/{task_name}", parent.trim_start_matches("comp-")) });
            // Read the caching setting - Purpose: An empty mapping means disabled
            step.caching_state = match task.get("cachingOptions") { None => CachingState::Unknown, Some(options) if options.get("enableCache").and_then(Value::as_bool) == Some(true) => CachingState::Enabled, Some(_) => CachingState::Disabled };
            // Read parameters passed to the component - Purpose: Part of the key
            for (name, _) in component.pointer("/inputDefinitions/parameters").and_then(Value::as_object).into_iter().flatten() { step.declared_inputs.parameter_names.insert(name.clone()); }
            // Read input artifacts - Purpose: Paths taken from them are declared
            for (name, _) in component.pointer("/inputDefinitions/artifacts").and_then(Value::as_object).into_iter().flatten() { step.declared_inputs.artifact_names.insert(name.clone()); }
            // Find the container - Purpose: Importers and other executors have none
            let Some(container) = executors.and_then(|all| all.get(label)).and_then(|executor| executor.get("container")) else { step.unscannable_reason = Some("no_container_executor".into()); steps.push(step); continue };
            // Name the path of the container - Purpose: Executors may share an image
            let here = format!("/deploymentSpec/executors/{}/container", label.replace('~', "~0").replace('/', "~1"));
            // Remember where it starts - Purpose: Searches begin here
            step.definition_line = lines.get(&here).copied().unwrap_or(0);
            // Remember the image line - Purpose: Point at it
            if let Some(line) = lines.get(&format!("{here}/image")) { step.definition_lines.insert("image".into(), *line); }
            // Read the image - Purpose: Checked for a digest
            step.image_reference = container.get("image").and_then(pipeline_reader_text);
            // Read fixed environment values - Purpose: These are part of the key
            for setting in container.get("env").and_then(Value::as_array).into_iter().flatten() { if let (Some(name), Some(_)) = (setting.get("name").and_then(Value::as_str), setting.get("value")) { step.declared_inputs.environment_settings.insert(name.to_string()); } }
            // Join command and arguments - Purpose: Both are searched
            step.command_words = [pipeline_reader_words(container.get("command")), pipeline_reader_words(container.get("args"))].concat();
            // Read installed packages - Purpose: Checked for exact versions
            step.package_requirements = step.command_words.iter().flat_map(|word| kubeflow_reader_packages(word)).collect();
            // Find the embedded code - Purpose: The word that imports kfp and defines a function
            let code = step.command_words.iter().find(|word| word.contains("import kfp") && word.contains("def "));
            // Keep the code - Purpose: Line numbers are within the embedded text
            step.embedded_source = code.map(|code| EmbeddedSource { location: format!("{location}#{label}"), text: code.clone(), line_offset: 0, function_name: None });
            // Keep the step - Purpose: Done with this task
            steps.push(step);
        }
    }
    // Refuse a file without any task - Purpose: An empty scan must not look clean
    if steps.is_empty() { return Err(error_model_configuration(format!("{location} holds no task with code in its {} lines", text.lines().count()))); }
    // Return the model - Purpose: Name the framework
    Ok(PipelineModel { framework_name: "kubeflow_pipelines".into(), steps })
}
