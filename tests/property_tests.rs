// Import the shared helpers - Purpose: Run the program
mod common;
// Import the pieces under test - Purpose: Parsers that must never panic
use cache_key_auditor::{location::location_parse, pipeline_reader::pipeline_reader_read, python_reader::{python_reader_events, python_reader_parse}, source_locator::source_locator_glob};
// Import the property tools - Purpose: Generated inputs
use proptest::prelude::*;

// Define lines of code with and without hazards - Purpose: Mixed into programs
const LINES: [&str; 6] = ["import time", "x = time.time()", "y = open('z').read()", "import random", "random.random()", "v = 1"];

// Generate property tests - Purpose: Many inputs each
proptest! {
    // Run fewer cases - Purpose: Each case starts the program
    #![proptest_config(ProptestConfig::with_cases(32))]

    // Mark as a test - Purpose: Run by cargo
    #[test]
    // Comments and blank lines never change which hazards appear - Purpose: Layout does not matter
    fn layout_does_not_change_hazards(picks in prop::collection::vec(0usize..6, 0..8)) {
        // Build the plain program - Purpose: Chosen lines
        let plain: String = picks.iter().map(|i| format!("{}\n", LINES[*i])).collect();
        // Build the padded program - Purpose: Same code, more lines
        let padded: String = picks.iter().map(|i| format!("# note\n\n{}  # more\n", LINES[*i])).collect();
        // Strip line numbers - Purpose: They are expected to move
        let kinds = |code: &str| common::rules_of(&common::scan_script(code).1);
        // Compare - Purpose: Same hazards
        prop_assert_eq!(kinds(&plain), kinds(&padded));
    }

    // Mark as a test - Purpose: Run by cargo
    #[test]
    // Random bytes as a definition are never a clean scan - Purpose: Unknown is never clean
    fn random_definitions_are_never_clean(bytes in prop::collection::vec(any::<u8>(), 0..300)) {
        // Make the project - Purpose: Replace the definition
        let folder = common::project(&[]);
        // Write the bytes - Purpose: Raw
        std::fs::write(folder.join("dvc.yaml"), &bytes).unwrap();
        // Scan it - Purpose: A schema or input error
        let (exit, _, _) = common::run(&folder, &["scan", "--pipeline", "dvc.yaml", "--source", "src"]);
        // Never success or a crash - Purpose: Two or three
        prop_assert!(exit == 2 || exit == 3, "{}", exit);
    }
}

// Generate property tests - Purpose: In process checks
proptest! {
    // Mark as a test - Purpose: Run by cargo
    #[test]
    // The parsers never panic - Purpose: Untrusted text
    fn parsers_never_panic(text in "\\PC{0,200}") {
        // Parse as Python - Purpose: Walk when it parses
        if let Ok(module) = python_reader_parse(&text) { let _ = python_reader_events(&module, None); }
        // Parse as definitions - Purpose: Both forms
        let _ = (pipeline_reader_read("a.yaml", &text), pipeline_reader_read("a.py", &text), location_parse(&text));
    }

    // Mark as a test - Purpose: Run by cargo
    #[test]
    // A star matches any text and a text matches itself - Purpose: Pattern rules
    fn star_patterns_behave(text in "[a-z/._]{0,20}") {
        // Check both - Purpose: Basic laws
        prop_assert!(source_locator_glob("*", &text) && source_locator_glob(&text, &text));
    }
}
