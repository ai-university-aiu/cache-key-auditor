// Import the declared inputs - Purpose: What the step declares
use crate::pipeline_model::DeclaredInputs;
// Import the value form - Purpose: What the code passes
use crate::python_reader::CodeValue;

// Define a function that says whether a path is inside a declared input - Purpose: Folders cover their contents
pub fn coverage_test_path_declared(inputs: &DeclaredInputs, project_path: &str) -> bool {
    // Check each declared path - Purpose: Equal or under it
    inputs.input_paths.iter().any(|declared| project_path == declared || project_path.strip_prefix(declared.as_str()).is_some_and(|rest| rest.starts_with('/')))
}

// Define a function that says whether a read of a path is covered - Purpose: Constants inside declared paths or artifact paths
pub fn coverage_test_file_covered(inputs: &DeclaredInputs, working_folder: &str, value: &CodeValue) -> bool {
    // Choose by what is known - Purpose: Unknown values are handled by the caller
    match value {
        // A constant path - Purpose: Resolve from the working folder
        CodeValue::Text(path) => { let full = if path.starts_with('/') || path.contains("://") { path.clone() } else { crate::location::location_resolve(working_folder, path) }; coverage_test_path_declared(inputs, &full) }
        // Taken from an input artifact - Purpose: The framework tracks it
        CodeValue::Computed { root, .. } => inputs.artifact_names.contains(root),
        // A number is not a path - Purpose: A file descriptor
        CodeValue::Literal(_) => true,
    }
}

// Define a function that says whether a reference pins its content - Purpose: Digests never move
pub fn coverage_test_has_digest(text: &str) -> bool {
    // Look for a full digest - Purpose: Sixty four hexadecimal characters
    text.split_once("sha256:").is_some_and(|(_, rest)| rest.len() >= 64 && rest.bytes().take(64).all(|b| b.is_ascii_hexdigit()))
}

// Define a function that says whether a revision is fixed - Purpose: A commit code or a digest
pub fn coverage_test_fixed_revision(text: &str) -> bool {
    // Accept a forty character commit or a digest - Purpose: Branch and tag names move
    (text.len() == 40 && text.bytes().all(|b| b.is_ascii_hexdigit())) || coverage_test_has_digest(text)
}

// Define a function that says whether a seed is fixed or declared - Purpose: Only such seeds are in the key
pub fn coverage_test_seed_covers(inputs: &DeclaredInputs, seed: Option<&CodeValue>) -> bool {
    // Choose by what is known - Purpose: Computed seeds must come from a parameter
    match seed {
        // A constant - Purpose: Part of the code
        Some(CodeValue::Text(_) | CodeValue::Literal(_)) => true,
        // From a declared parameter - Purpose: Part of the key
        Some(CodeValue::Computed { root, .. }) => match root.strip_prefix(crate::python_reader::PARAMETER_FILE).and_then(|rest| rest.rsplit_once(':')) {
            // An entry of a parameter file - Purpose: Both the file and the entry, or a section above it, must be declared
            Some((file, entry)) => inputs.input_paths.iter().any(|p| p == file || p.ends_with(&format!("/{file}"))) && inputs.parameter_names.iter().any(|n| entry == n || entry.strip_prefix(n.as_str()).is_some_and(|rest| rest.starts_with('.'))),
            // A plain name - Purpose: A component parameter
            None => inputs.parameter_names.contains(root),
        },
        // No seed given - Purpose: Seeds from the clock or the system
        None => false,
    }
}
