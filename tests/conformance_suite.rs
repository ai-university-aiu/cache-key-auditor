// Import the shared helpers - Purpose: Run the program
mod common;
// Import the schema check - Purpose: Every expected report obeys the schema
use cache_key_auditor::schema_registry::schema_registry_validate;

// Define the recorded cases - Purpose: Folder, definition, source and exit code
const CASES: [(&str, &str, &str, i32); 5] = [("demonstration", "dvc.yaml", "src", 1), ("kubeflow", "pipeline.yaml", "src", 1), ("argo", "workflow.yaml", "src", 1), ("python_pipeline", "pipeline.py", "src", 1), ("broken", "dvc.yaml", ".", 1)];

// Mark as a test - Purpose: Run by cargo
#[test]
// Replay every case byte for byte - Purpose: The same input gives the same report
fn every_recorded_case_gives_the_recorded_report() {
    // Visit each case - Purpose: All definition forms
    for (name, pipeline, source, code) in CASES {
        // Find the case folder - Purpose: Inside the repository
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("conformance/cases").join(name);
        // Run twice - Purpose: Determinism
        let first = common::run(&folder, &["scan", "--pipeline", pipeline, "--source", source]);
        // Run again - Purpose: Byte identical
        assert_eq!(first, common::run(&folder, &["scan", "--pipeline", pipeline, "--source", source]), "{name}");
        // Read the record - Purpose: The expected output
        let expected = std::fs::read_to_string(folder.join("expected_report.json")).unwrap();
        // Compare the output - Purpose: Byte for byte
        assert_eq!(first.1, expected, "{name}");
        // Compare the exit code - Purpose: The contract
        assert_eq!(first.0, code, "{name}");
        // Check the schema - Purpose: Published contract
        schema_registry_validate("audit_report", &serde_json::from_str(&expected).unwrap()).unwrap();
    }
}
