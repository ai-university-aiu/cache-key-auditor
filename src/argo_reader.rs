// Import the line finder - Purpose: Point hazards at the right line
use crate::definition_lines::{definition_lines_find, definition_lines_index};
// Import the error helper - Purpose: A malformed file is a schema error
use crate::error_model::{error_model_configuration, Outcome};
// Import the model - Purpose: The common form
use crate::pipeline_model::{CachingState, EmbeddedSource, PipelineModel, StepRecord};
// Import the scalar helpers - Purpose: Shared by the readers
use crate::pipeline_reader::{pipeline_reader_text, pipeline_reader_words};
// Import the value type - Purpose: Walk the parsed file
use serde_json::Value;
// Import the ordered set - Purpose: Each reference once
use std::collections::BTreeSet;

// Define a function that lists run values named inside double braces - Purpose: The framework fills them in for each run
pub fn argo_reader_workflow_references(text: &str) -> BTreeSet<String> {
    // Collect the references - Purpose: The result
    let mut found = BTreeSet::new();
    // Define the characters of a name - Purpose: Stop at the first other one
    let part = |c: char| c.is_alphanumeric() || c == '_' || c == '-';
    // Visit each braced piece - Purpose: Only these are filled in
    for piece in text.split("{{").skip(1) {
        // Stop at the closing braces - Purpose: Later text is literal
        let Some((inner, _)) = piece.split_once("}}") else { continue };
        // Visit each mention of the workflow - Purpose: An expression may hold several
        for (at, _) in inner.match_indices("workflow.") {
            // Skip longer words - Purpose: myworkflow. is something else
            if inner[..at].ends_with(|c: char| part(c) || c == '.') { continue; }
            // Take what follows - Purpose: The value named
            let rest = &inner[at + "workflow.".len()..];
            // Read the first word - Purpose: Which value
            let word: String = rest.chars().take_while(|c| part(*c)).collect();
            // Choose by word - Purpose: Only values that differ between runs
            match word.as_str() {
                // A workflow parameter, dotted or bracketed - Purpose: Name it in one form
                "parameters" => { let tail = &rest[word.len()..]; let name: String = tail.strip_prefix('.').or_else(|| tail.strip_prefix("['")).or_else(|| tail.strip_prefix("[\"")).unwrap_or("").chars().take_while(|c| part(*c)).collect(); found.insert(if name.is_empty() { "workflow.parameters".to_string() } else { format!("workflow.parameters.{name}") }); }
                // Run identity and times - Purpose: New for every run
                "creationTimestamp" | "scheduledTime" | "uid" | "name" => { found.insert(format!("workflow.{word}")); }
                // Anything else - Purpose: Not reported
                _ => {}
            }
        }
    }
    // Return the set - Purpose: Done
    found
}

// Define a function that gathers every text inside a value - Purpose: Command, arguments, script, environment
fn argo_reader_texts<'a>(value: &'a Value, texts: &mut Vec<&'a str>) {
    // Choose by shape - Purpose: Walk lists and mappings
    match value { Value::String(text) => texts.push(text), Value::Array(items) => for item in items { argo_reader_texts(item, texts) }, Value::Object(map) => for item in map.values() { argo_reader_texts(item, texts) }, _ => {} }
}

// Define a function that says whether a key mentions an input - Purpose: Argo keys are written by hand
pub fn argo_reader_key_mentions(key: &str, name: &str) -> bool {
    // Build the reference text - Purpose: The documented placeholder form
    let reference = format!("inputs.parameters.{name}");
    // Also accept the bracket form - Purpose: Used by expressions
    let bracket = [format!("inputs.parameters['{name}']"), format!("inputs.parameters[\"{name}\"]")];
    // Match whole names only - Purpose: date must not match date_from
    key.match_indices(&reference).any(|(at, _)| !key[at + reference.len()..].starts_with(|c: char| c.is_alphanumeric() || c == '_' || c == '-')) || bracket.iter().any(|text| key.contains(text.as_str()))
}

// Define a function that lists a template and every template written inline inside it - Purpose: Inline ones can memoize too
fn argo_reader_templates<'a>(here: String, name: Option<String>, template: &'a Value, found: &mut Vec<(String, Option<String>, &'a Value)>) {
    // Keep this template - Purpose: Parents come before their parts
    found.push((here.clone(), name.clone(), template));
    // List graph tasks - Purpose: Each with its place
    let tasks = template.pointer("/dag/tasks").and_then(Value::as_array).into_iter().flatten().enumerate().map(|(at, task)| (format!("{here}/dag/tasks/{at}"), task));
    // List sequential steps - Purpose: A list of lists
    let stages = template.get("steps").and_then(Value::as_array).into_iter().flatten().enumerate().flat_map(|(row, group)| group.as_array().into_iter().flatten().enumerate().map(move |(at, task)| (row, at, task))).map(|(row, at, task)| (format!("{here}/steps/{row}/{at}"), task));
    // Visit both - Purpose: Only inline entries are templates
    for (path, task) in tasks.chain(stages) {
        // Skip references to named templates - Purpose: Those are listed on their own
        let Some(inline) = task.get("inline") else { continue };
        // Name it by its place - Purpose: Inline templates have no name
        let part = format!("{}/{}", name.as_deref().unwrap_or("?"), task.get("name").and_then(Value::as_str).unwrap_or("?"));
        // Descend - Purpose: Inline templates can hold more
        argo_reader_templates(format!("{path}/inline"), Some(part), inline, found);
    }
}

// Define a function that finds references to templates of other definitions - Purpose: They are not read
fn argo_reader_references(value: &Value, found: &mut BTreeSet<(String, String)>) {
    // Choose by shape - Purpose: Walk lists and mappings
    match value {
        // Visit each list item - Purpose: Tasks and steps are lists
        Value::Array(items) => for item in items { argo_reader_references(item, found) },
        // Visit each entry - Purpose: References are named by their key
        Value::Object(map) => for (key, item) in map {
            // Take the name of a reference - Purpose: Both reference forms
            if (key == "templateRef" || key == "workflowTemplateRef") && let Some(name) = item.get("name").and_then(Value::as_str) { found.insert((name.to_string(), item.get("template").and_then(Value::as_str).unwrap_or("").to_string())); }
            // Look deeper - Purpose: Inline templates nest
            argo_reader_references(item, found);
        },
        // Plain values hold nothing - Purpose: Manifest text is not parsed
        _ => {}
    }
}

// Define a function that reads Argo workflow files - Purpose: Script and container templates and memoization
pub fn argo_reader_parse(location: &str, text: &str, documents: &[Value]) -> Outcome<PipelineModel> {
    // Collect the steps - Purpose: The result
    let mut steps = Vec::new();
    // Index the lines of every value - Purpose: Hazards name their place
    let indexes = definition_lines_index(text);
    // Visit each document - Purpose: A file may hold several templates sets
    for (number, document) in documents.iter().enumerate() {
        // Take the lines of this document - Purpose: Empty when not known
        let lines = indexes.get(number).cloned().unwrap_or_default();
        // Name the path of the specification - Purpose: Cron workflows nest it
        let base = if document.pointer("/spec/workflowSpec").is_some() { "/spec/workflowSpec" } else { "/spec" };
        // Cron workflows nest their workflow - Purpose: Find the templates
        let specification = document.pointer("/spec/workflowSpec").or_else(|| document.get("spec"));
        // Visit each template - Purpose: One template is one step
        let mut templates = Vec::new();
        // Add each listed template and its inline parts - Purpose: One flat list
        for (position, template) in specification.and_then(|s| s.get("templates")).and_then(Value::as_array).into_iter().flatten().enumerate() { argo_reader_templates(format!("{base}/templates/{position}"), template.get("name").and_then(Value::as_str).map(str::to_string), template, &mut templates); }
        // Read each one - Purpose: Path, name and content
        for (here, name, template) in templates {
            // Require the name - Purpose: Schema error
            let name = name.ok_or_else(|| error_model_configuration(format!("a template in {location} has no name")))?;
            // Borrow the name - Purpose: Used several times below
            let name = name.as_str();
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
            // Remember where it starts - Purpose: Searches begin here
            step.definition_line = lines.get(&here).copied().unwrap_or(0);
            // Set the state - Purpose: Only memoized templates are reused
            step.caching_state = if memoize.is_some() { CachingState::Enabled } else { CachingState::Disabled };
            // Read the hand written key - Purpose: It alone decides reuse
            let key = memoize.and_then(|m| m.get("key")).and_then(Value::as_str).unwrap_or("");
            // Refuse memoization without a key - Purpose: The framework requires it
            if memoize.is_some() && key.is_empty() { return Err(error_model_configuration(format!("template {name} in {location} memoizes without a key"))); }
            // Read parameters - Purpose: Those outside the key are unkeyed
            for (index, parameter) in template.pointer("/inputs/parameters").and_then(Value::as_array).into_iter().flatten().enumerate().filter_map(|(at, p)| p.get("name").and_then(pipeline_reader_text).map(|n| (at, n))) {
                // Remember its line - Purpose: Point at the declaration
                if let Some(line) = lines.get(&format!("{here}/inputs/parameters/{index}/name")) { step.definition_lines.insert(format!("input:{parameter}"), *line); }
                // Note a parameter the key leaves out - Purpose: Changing it would reuse the old result
                if !argo_reader_key_mentions(key, &parameter) { step.declared_inputs.unkeyed_names.insert(parameter.clone()); }
                // Declare it - Purpose: It is still a declared input
                step.declared_inputs.parameter_names.insert(parameter);
            }
            // Read artifacts - Purpose: Their contents never enter the key
            for (index, artifact) in template.pointer("/inputs/artifacts").and_then(Value::as_array).into_iter().flatten().enumerate() {
                // Remember its line - Purpose: Point at the declaration
                if let (Some(name), Some(line)) = (artifact.get("name").and_then(Value::as_str), lines.get(&format!("{here}/inputs/artifacts/{index}/name"))) { step.definition_lines.insert(format!("input:{name}"), *line); }
                // Record the name as unkeyed - Purpose: A key cannot hold the contents
                if let Some(artifact_name) = artifact.get("name").and_then(Value::as_str) { step.declared_inputs.unkeyed_names.insert(artifact_name.to_string()); step.declared_inputs.artifact_names.insert(artifact_name.to_string()); }
                // Record the path - Purpose: Reading it is a declared read
                if let Some(path) = artifact.get("path").and_then(Value::as_str) { step.declared_inputs.input_paths.insert(path.to_string()); }
            }
            // A memoized graph template is not analyzed - Purpose: Say so
            let Some(runner) = runner else { step.unscannable_reason = Some("memoized_graph_template".into()); steps.push(step); continue };
            // Name the path of the runnable part - Purpose: Look its lines up
            let inside = format!("{here}/{}", if script.is_some() { "script" } else { "container" });
            // Remember the image line - Purpose: Point at it
            if let Some(line) = lines.get(&format!("{inside}/image")) { step.definition_lines.insert("image".into(), *line); }
            // Gather the texts of a memoized runner - Purpose: They may name run values
            let mut texts = Vec::new();
            // Only reused results can go stale - Purpose: Uncached templates are skipped
            if memoize.is_some() { argo_reader_texts(runner, &mut texts); }
            // Read what the key already covers - Purpose: Compare like with like
            let keyed = argo_reader_workflow_references(key);
            // Report run values the key leaves out - Purpose: They change while the old result is reused
            for reference in texts.iter().flat_map(|t| argo_reader_workflow_references(t)) {
                // A key with all parameters covers each one - Purpose: No false alarm
                if keyed.contains(&reference) || (reference.starts_with("workflow.parameters") && keyed.contains("workflow.parameters")) { continue; }
                // Find the line inside the runner - Purpose: Point at the use
                let from = lines.get(&inside).copied().unwrap_or(step.definition_line);
                // The bracket form differs in the file - Purpose: Search for the last word
                let needle = if texts.iter().any(|t| t.contains(&reference)) && text.contains(&reference) { reference.clone() } else { reference.rsplit('.').next().unwrap_or("").to_string() };
                // Remember the line - Purpose: Used by the checker
                step.definition_lines.insert(format!("input:{reference}"), definition_lines_find(text, from, &needle));
                // Note it as left out of the key - Purpose: Reported like other inputs
                step.declared_inputs.unkeyed_names.insert(reference);
            }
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
                let first_line = source.lines().find(|l| !l.trim().is_empty()).map(|l| definition_lines_find(text, lines.get(&format!("{inside}/source")).copied().unwrap_or(0), l.trim())).unwrap_or(0);
                // Count blank lines the code starts with - Purpose: They are part of the code text
                let blank = source.lines().take_while(|l| l.trim().is_empty()).count();
                // Keep Python code, else report - Purpose: Never treat a shell script as clean
                if runs_python { step.embedded_source = Some(EmbeddedSource { location: format!("{location}#{name}"), text: source.to_string(), line_offset: first_line.saturating_sub(1 + blank), function_name: None }); } else { step.unscannable_reason = Some("not_python".into()); }
            }
            // Keep the step - Purpose: Done with this template
            steps.push(step);
        }
    }
    // Look for references to templates held elsewhere and for templates that run nothing here - Purpose: Both are ordinary files
    let (mut referenced, mut idle) = (Vec::new(), Vec::new());
    // Visit each document - Purpose: A file may hold several
    for document in documents {
        // Take the workflow specification - Purpose: Cron workflows nest it
        let Some(specification) = document.pointer("/spec/workflowSpec").or_else(|| document.get("spec")) else { continue };
        // Gather every reference to a template held elsewhere - Purpose: The whole workflow, a task or a hook
        let mut references = BTreeSet::new();
        // Search the specification - Purpose: References sit at many depths
        argo_reader_references(specification, &mut references);
        // Keep those not defined in this file - Purpose: Their caching cannot be seen from here
        for (holder, template) in references {
            // A definition in the same file has been read - Purpose: Nothing is hidden
            if documents.iter().any(|d| d.get("kind").and_then(Value::as_str).is_some_and(|k| k.ends_with("WorkflowTemplate")) && d.pointer("/metadata/name").and_then(Value::as_str) == Some(holder.as_str())) { continue; }
            // Start the step - Purpose: Name what is referred to
            let mut step = StepRecord::pipeline_model_step(if template.is_empty() { holder } else { format!("{holder}/{template}") });
            // The state is not known - Purpose: Never called clean
            step.caching_state = CachingState::Unknown;
            // Say why - Purpose: Listed as unscanned
            step.unscannable_reason = Some("referenced_template".into());
            // Keep it once - Purpose: Several tasks may share a reference
            if !referenced.iter().any(|kept: &StepRecord| kept.step_name == step.step_name) { referenced.push(step); }
        }
        // Note the other templates - Purpose: Graphs, resources and the like
        for name in specification.get("templates").and_then(Value::as_array).into_iter().flatten().filter_map(|t| t.get("name").and_then(Value::as_str)) {
            // Start the step - Purpose: Name it
            let mut step = StepRecord::pipeline_model_step(name);
            // Nothing is reused - Purpose: It is not memoized
            step.caching_state = CachingState::Disabled;
            // Keep it - Purpose: Used only when nothing else was found
            idle.push(step);
        }
    }
    // Show the idle templates only when the file holds no other step - Purpose: Reports of other files stay the same
    if steps.is_empty() { steps = idle; }
    // Add the references - Purpose: Always listed
    steps.extend(referenced);
    // Refuse a file without any step - Purpose: An empty scan must not look clean
    if steps.is_empty() { return Err(error_model_configuration(format!("{location} holds no container or script template"))); }
    // Return the model - Purpose: Name the framework
    Ok(PipelineModel { framework_name: "argo_workflows".into(), steps })
}
