// Allow helpers that one test file does not use - Purpose: Each test file compiles this module separately
#![allow(dead_code)]
// Import the process runner - Purpose: Tests run the real program
use std::process::Command;
// Import paths - Purpose: Temporary folders
use std::path::PathBuf;
// Import the counter - Purpose: Unique folder names
use std::sync::atomic::{AtomicUsize, Ordering};

// Count the folders made - Purpose: Tests run in parallel
static COUNTER: AtomicUsize = AtomicUsize::new(0);

// Define a function that makes a fresh project folder - Purpose: Each test works alone
pub fn project(files: &[(&str, &str)]) -> PathBuf {
    // Build a unique name - Purpose: Process and counter
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("case_{}_{}", std::process::id(), COUNTER.fetch_add(1, Ordering::SeqCst)));
    // Remove leftovers - Purpose: A clean start
    let _ = std::fs::remove_dir_all(&folder);
    // Make the source folder - Purpose: Every case has one
    std::fs::create_dir_all(folder.join("src")).unwrap();
    // Write each file - Purpose: Parents are made as needed
    for (name, text) in files { let path = folder.join(name); std::fs::create_dir_all(path.parent().unwrap()).unwrap(); std::fs::write(path, text).unwrap(); }
    // Return the folder - Purpose: The working directory of the run
    folder
}

// Define a function that runs the program in a folder - Purpose: Exit code, output and errors
pub fn run(folder: &std::path::Path, arguments: &[&str]) -> (i32, String, String) {
    // Run the built binary - Purpose: The real interface
    let output = Command::new(env!("CARGO_BIN_EXE_cache_key_auditor")).args(arguments).current_dir(folder).output().unwrap();
    // Return the three results - Purpose: For assertions
    (output.status.code().unwrap_or(-1), String::from_utf8_lossy(&output.stdout).into_owned(), String::from_utf8_lossy(&output.stderr).into_owned())
}

// Define a one stage pipeline whose script is declared - Purpose: Most tests need only this
pub const ONE_STAGE: &str = "stages:\n  step:\n    cmd: python src/step.py\n    deps:\n      - src/step.py\n      - data\n    outs:\n      - out\n";

// Define a function that scans one script - Purpose: Exit code and parsed report
pub fn scan_script(code: &str) -> (i32, serde_json::Value) {
    // Make the project - Purpose: One stage
    let folder = project(&[("dvc.yaml", ONE_STAGE), ("src/step.py", code)]);
    // Run the scan - Purpose: JSON output
    let (exit, out, err) = run(&folder, &["scan", "--pipeline", "dvc.yaml", "--source", "src"]);
    // Parse the report - Purpose: Fail with the error text
    (exit, serde_json::from_str(&out).unwrap_or_else(|_| panic!("no report: {err}")))
}

// Define a function that lists the rule names of a report - Purpose: Compact assertions
pub fn rules_of(report: &serde_json::Value) -> Vec<String> {
    // Collect each hazard's rule - Purpose: In report order
    report["hazards"].as_array().unwrap().iter().map(|h| h["rule_name"].as_str().unwrap().to_string()).collect()
}
