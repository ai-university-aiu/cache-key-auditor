// Import the shared helpers - Purpose: Build projects and run the program
mod common;
// Import the helpers by name - Purpose: Short calls
use common::{project, rules_of, run, scan_script, ONE_STAGE};

// Mark as a test - Purpose: Run by cargo
#[test]
// Plant one hazard of each code kind - Purpose: Each is found on its line
fn every_planted_code_hazard_is_found() {
    // Pair code with the rule expected - Purpose: One case per rule family
    let cases = [
        // Plant code for clock_read - Purpose: That rule must report it
        ("import time\nx = time.time()\n", "clock_read"),
        // Plant code for clock_format_now - Purpose: That rule must report it
        ("import time\nx = time.strftime('%Y')\n", "clock_format_now"),
        // Plant code for environment_read - Purpose: That rule must report it
        ("import os\nx = os.environ['A']\n", "environment_read"),
        // Plant code for environment_read - Purpose: That rule must report it
        ("import os\nx = dict(os.environ)\n", "environment_read"),
        // Plant code for file_read - Purpose: That rule must report it
        ("x = open('other.csv').read()\n", "file_read"),
        // Plant a path object opened directly - Purpose: A common read form
        ("from pathlib import Path\nx = Path('cfg.json').open()\n", "path_object_read"),
        // Plant code for path_object_read - Purpose: That rule must report it
        ("from pathlib import Path\nx = Path('cfg') / 'a'\ny = x.read_text()\n", "path_object_read"),
        // Plant code for external_address - Purpose: That rule must report it
        ("import requests\nrequests.get('https://example.com')\n", "external_address"),
        // Plant code for external_address - Purpose: That rule must report it
        ("import pandas as pd\npd.read_csv('s3://bucket/table.csv')\n", "external_address"),
        // Plant code for floating_reference - Purpose: That rule must report it
        ("from datasets import load_dataset\nload_dataset('squad', revision='main')\n", "floating_reference"),
        // Plant code for numpy_random_unseeded - Purpose: That rule must report it
        ("import numpy as np\nnp.random.shuffle([1])\n", "numpy_random_unseeded"),
        // Plant code for torch_random_unseeded - Purpose: That rule must report it
        ("import torch\ntorch.randn(3)\n", "torch_random_unseeded"),
        // Plant code for tensorflow_random_unseeded - Purpose: That rule must report it
        ("import tensorflow as tf\ntf.random.normal([1])\n", "tensorflow_random_unseeded"),
        // Plant code for generator_without_seed - Purpose: That rule must report it
        ("import random\nr = random.Random()\n", "generator_without_seed"),
        // Plant code for estimator_without_random_state - Purpose: That rule must report it
        ("from sklearn.model_selection import train_test_split\ntrain_test_split([1])\n", "estimator_without_random_state"),
        // Plant code for shuffled_folds_without_random_state - Purpose: That rule must report it
        ("from sklearn.model_selection import KFold\nKFold(shuffle=True)\n", "shuffled_folds_without_random_state"),
        // Plant code for data_sample_without_random_state - Purpose: That rule must report it
        ("frame = load()\nframe.sample(n=3)\n", "data_sample_without_random_state"),
        // Plant code for unseedable_random - Purpose: That rule must report it
        ("import secrets\nsecrets.token_hex()\n", "unseedable_random"),
    ];
    // Check each case - Purpose: Exactly the expected rule
    for (code, rule) in cases {
        // Scan it - Purpose: Real readers and rules
        let (exit, report) = scan_script(code);
        // Expect one hazard - Purpose: No extra noise
        assert_eq!(rules_of(&report), [rule], "{code}");
        // Expect the finding code - Purpose: Exit one
        assert_eq!(exit, 1, "{code}");
        // Expect the last read's line - Purpose: Point at the place
        assert_eq!(report["hazards"][0]["line_number"], code.lines().count(), "{code}");
    }
}

// Mark as a test - Purpose: Run by cargo
#[test]
// Plant a covered twin of each kind - Purpose: Controls stay quiet
fn covered_controls_stay_quiet() {
    // List look alike code that is covered - Purpose: Each must pass
    let cases = [
        // Cover timers and a given time - Purpose: Must stay quiet
        "import time\nx = time.perf_counter()\ny = time.strftime('%Y', (2026,1,1,0,0,0,0,0,0))\n",
        // Cover a declared file - Purpose: Must stay quiet
        "x = open('data/rows.csv').read()\n",
        // Cover write modes - Purpose: Must stay quiet
        "from pathlib import Path\nx = open('anything.txt', 'w')\nx = open('more.txt', mode='a')\nPath('out').open('w')\n",
        // Cover a path inside a declared folder - Purpose: Must stay quiet
        "from pathlib import Path\nx = (Path('data') / 'a').read_bytes()\n",
        // Cover a joined declared path - Purpose: Must stay quiet
        "import os\nx = open(os.path.join('data', 'a.csv'))\n",
        // Cover a fixed revision - Purpose: Must stay quiet
        "from datasets import load_dataset\nload_dataset('squad', revision='0123456789012345678901234567890123456789')\n",
        // Cover a seeded generator - Purpose: Must stay quiet
        "import random\nrandom.seed(7)\nrandom.shuffle([1])\n",
        // Cover seeded arrays and generators - Purpose: Must stay quiet
        "import numpy as np\nnp.random.seed(1)\nnp.random.rand(2)\nnp.random.default_rng(3)\nnp.random.default_rng(seed=3)\n",
        // Cover a given random_state - Purpose: Must stay quiet
        "from sklearn.model_selection import train_test_split\ntrain_test_split([1], random_state=0)\n",
        // Cover an environment write - Purpose: Must stay quiet
        "import os\nos.environ['A'] = 'b'\n",
    ];
    // Check each case - Purpose: Nothing reported
    for code in cases {
        // Scan it - Purpose: Real readers and rules
        let (exit, report) = scan_script(code);
        // Expect no hazard - Purpose: Covered
        assert_eq!(rules_of(&report), Vec::<String>::new(), "{code}");
        // Expect success - Purpose: Exit zero
        assert_eq!((exit, report["verdict"].as_str()), (0, Some("no_hazard_found")), "{code}");
    }
}

// Mark as a test - Purpose: Run by cargo
#[test]
// A renamed import and a renamed function are followed - Purpose: Name resolution
fn renamed_clock_reads_are_found() {
    // Use two kinds of rename - Purpose: Import as and assignment
    let (_, report) = scan_script("from datetime import datetime as moment\nimport datetime as d\nnow = moment.now\nnow()\nd.date.today()\n");
    // Expect both - Purpose: Real names
    assert_eq!(rules_of(&report), ["clock_read", "clock_read"]);
}

// Mark as a test - Purpose: Run by cargo
#[test]
// A helper imported by a step is scanned too - Purpose: Local import following
fn helper_files_are_followed_and_must_be_declared() {
    // The helper reads the clock and is not a dependency - Purpose: Two hazards
    let folder = project(&[("dvc.yaml", ONE_STAGE), ("src/step.py", "from tools import stamp\n"), ("src/tools/__init__.py", ""), ("src/tools/stamp.py", "import time\ntime.time()\n")]);
    // Scan it - Purpose: JSON
    let (exit, out, _) = run(&folder, &["scan", "--pipeline", "dvc.yaml", "--source", "src"]);
    // Read the report - Purpose: Assertions
    let report: serde_json::Value = serde_json::from_str(&out).unwrap();
    // Two undeclared files and one clock read - Purpose: All named
    assert_eq!(rules_of(&report), ["undeclared_local_import", "undeclared_local_import", "clock_read"]);
    // A finding - Purpose: Exit one
    assert_eq!(exit, 1);
}

// Mark as a test - Purpose: Run by cargo
#[test]
// Things that cannot be scanned are never clean - Purpose: Incomplete scans
fn unscannable_steps_are_named() {
    // Broken code, a shell step, a missing script and a templated stage - Purpose: Four reasons
    let definition = "stages:\n  a:\n    cmd: python src/bad.py\n    deps: [src/bad.py]\n  b:\n    cmd: bash run.sh\n    deps: [run.sh]\n  c:\n    cmd: python gone.py\n    deps: [gone.py]\n  d:\n    foreach: [1]\n    do:\n      cmd: python x.py\n";
    // Make the project - Purpose: One broken file
    let folder = project(&[("dvc.yaml", definition), ("src/bad.py", "def (:\n")]);
    // Scan it - Purpose: Text form
    let (exit, out, _) = run(&folder, &["scan", "--pipeline", "dvc.yaml", "--source", "src", "--output_format", "text"]);
    // Expect the incomplete verdict and code one - Purpose: Not clean
    assert!(exit == 1 && out.starts_with("verdict: incomplete_scan"), "{out}");
    // Expect each reason - Purpose: Named
    for reason in ["unparseable", "not_python", "source_not_found", "templated_stage"] { assert!(out.contains(reason), "{reason}: {out}"); }
}

// Mark as a test - Purpose: Run by cargo
#[test]
// Analyzed code is never run - Purpose: Static only
fn analyzed_code_never_runs() {
    // Plant code that would make a marker - Purpose: Import time side effect
    let folder = project(&[("dvc.yaml", ONE_STAGE), ("src/step.py", "open('marker', 'w').write('ran')\n")]);
    // Scan it - Purpose: Read only
    run(&folder, &["scan", "--pipeline", "dvc.yaml", "--source", "src"]);
    // No marker appeared - Purpose: Nothing executed
    assert!(!folder.join("marker").exists() && !folder.join("src/marker").exists());
}

// Mark as a test - Purpose: Run by cargo
#[test]
// Cannot see entries are listed and can fail the run - Purpose: Honest reporting
fn hidden_behavior_is_listed_and_strictness_fails_it() {
    // A dynamic import - Purpose: Unknown module
    let folder = project(&[("dvc.yaml", ONE_STAGE), ("src/step.py", "import importlib\nimportlib.import_module(name)\n")]);
    // Scan normally - Purpose: Clean but listed
    let (exit, out, _) = run(&folder, &["scan", "--pipeline", "dvc.yaml", "--source", "src"]);
    // Expect listing and success - Purpose: Default
    assert!(exit == 0 && out.contains("\"dynamic_import\""));
    // Scan strictly - Purpose: Exit one
    assert_eq!(run(&folder, &["scan", "--pipeline", "dvc.yaml", "--source", "src", "--fail_on_cannot_see"]).0, 1);
}

// Mark as a test - Purpose: Run by cargo
#[test]
// A clock read reached through getattr is never silently clean - Purpose: An independent review found it fell through both the hazard rules and the cannot_see list
fn a_clock_read_through_getattr_is_listed_not_silent() {
    // Reach time.time through getattr instead of calling it directly - Purpose: The indirection that slipped through
    let folder = project(&[("dvc.yaml", ONE_STAGE), ("src/step.py", "import time\nclock = time\nx = getattr(clock, 'time')()\n")]);
    // Scan normally - Purpose: No hazard is named, because the real read is hidden behind getattr
    let (exit, out, _) = run(&folder, &["scan", "--pipeline", "dvc.yaml", "--source", "src"]);
    // Expect it listed as a blind spot and a clean exit by default - Purpose: Honest, not alarmed, without --fail_on_cannot_see
    assert!(exit == 0 && out.contains("\"dynamic_attribute_access\""), "{out}");
    // Scan strictly - Purpose: The same switch that already governs every other blind spot
    assert_eq!(run(&folder, &["scan", "--pipeline", "dvc.yaml", "--source", "src", "--fail_on_cannot_see"]).0, 1);
}

// Mark as a test - Purpose: Run by cargo
#[test]
// The direct form of the same read is still a named hazard - Purpose: getattr must only widen what is listed, never narrow it
fn the_direct_form_of_the_same_clock_read_is_still_a_hazard() {
    // The same read, written directly - Purpose: A control for the getattr case above
    let folder = project(&[("dvc.yaml", ONE_STAGE), ("src/step.py", "import time\nx = time.time()\n")]);
    // Scan normally - Purpose: Still named, not merely listed as a blind spot
    let (exit, out, _) = run(&folder, &["scan", "--pipeline", "dvc.yaml", "--source", "src"]);
    // Expect the named hazard and exit one with no flag needed - Purpose: Unchanged by the getattr rule
    assert!(exit == 1 && out.contains("\"clock_read\""), "{out}");
}

// Mark as a test - Purpose: Run by cargo
#[test]
// A clock read reached through getattr assigned to a plain variable first is still listed - Purpose: An independent review found that binding getattr to a name, not only calling it directly, defeated the earlier getattr fix completely
fn getattr_bound_to_a_variable_first_still_lists_the_hidden_read() {
    // Bind getattr itself to a name before using it - Purpose: The deeper indirection that slipped past the earlier fix
    let folder = project(&[("dvc.yaml", ONE_STAGE), ("src/step.py", "import time\ng = getattr\nclock = time\nx = g(clock, 'time')()\n")]);
    // Scan normally - Purpose: The read must still be listed, never silently clean
    let (exit, out, _) = run(&folder, &["scan", "--pipeline", "dvc.yaml", "--source", "src"]);
    // Expect it listed as a blind spot and a clean exit by default - Purpose: Same honest treatment as the direct getattr case
    assert!(exit == 0 && out.contains("\"dynamic_attribute_access\""), "{out}");
    // Scan strictly - Purpose: The same switch that already governs every other blind spot
    assert_eq!(run(&folder, &["scan", "--pipeline", "dvc.yaml", "--source", "src", "--fail_on_cannot_see"]).0, 1);
}

// Define a waiver file with a chosen expiry and owner - Purpose: Shared by waiver tests
fn waiver(expires: &str, owner: &str) -> String {
    // Build the JSON - Purpose: One clock read waiver
    format!("{{\"waivers\":[{{\"waiver_identifier\":\"w1\",\"rule_name\":\"clock_read\",\"step_name\":\"step\",\"location_pattern\":\"*step.py\",\"owner\":\"{owner}\",\"reason\":\"timing only\",\"expires_at\":\"{expires}\"}}]}}")
}

// Mark as a test - Purpose: Run by cargo
#[test]
// Waivers hide nothing, expire, and need an owner - Purpose: Waive in the open
fn waiver_rules_are_enforced() {
    // Run one waiver on a fixed date - Purpose: Reproducible
    let go = |file: &str| { let folder = project(&[("dvc.yaml", ONE_STAGE), ("src/step.py", "import time\ntime.time()\n"), ("w.json", file)]); run(&folder, &["scan", "--pipeline", "dvc.yaml", "--source", "src", "--waiver_file", "w.json", "--current_date", "2027-01-15"]) };
    // A valid waiver passes and stays visible - Purpose: Marked
    let (exit, out, _) = go(&waiver("2027-02-01", "team"));
    // Check both - Purpose: Waived and listed
    assert!(exit == 0 && out.contains("\"waived\": true") && out.contains("\"w1\""), "{out}");
    // An expired waiver is a finding - Purpose: Void
    let (exit, out, _) = go(&waiver("2027-01-14", "team"));
    // Check the listing - Purpose: Named
    assert!(exit == 1 && out.contains("\"waived\": false"));
    // Ownerless, blank, too far and impossible dates are refused - Purpose: Schema errors
    for bad in [waiver("2027-02-01", ""), waiver("2027-02-01", " "), waiver("2029-01-01", "team"), waiver("2027-02-30", "team")] { assert_eq!(go(&bad).0, 2, "{bad}"); }
}

// Mark as a test - Purpose: Run by cargo
#[test]
// Each failure has its exit code and a JSON error - Purpose: The contract
fn exit_codes_separate_the_failures() {
    // A project with several bad inputs - Purpose: One folder
    let folder = project(&[("dvc.yaml", ONE_STAGE), ("src/step.py", "x=1\n"), ("twice.yaml", "stages:\n  a: {cmd: x}\n  a: {cmd: y}\n"), ("other.yaml", "hello: 1\n"), ("twice.json", "{\"ignore_patterns\":[],\"ignore_patterns\":[]}"), ("unknown.json", "{\"surprise\":1}")]);
    // Pair arguments with codes - Purpose: Table
    for (extra, pipeline, source, code) in [(vec![], "twice.yaml", "src", 2), (vec![], "other.yaml", "src", 2), (vec![], "gone.yaml", "src", 3), (vec![], "dvc.yaml", "gone", 3), (vec!["--configuration", "twice.json"], "dvc.yaml", "src", 2), (vec!["--configuration", "unknown.json"], "dvc.yaml", "src", 2), (vec!["--rules", "gone.json"], "dvc.yaml", "src", 3), (vec!["--rules", "unknown.json"], "dvc.yaml", "src", 2), (vec!["--current_date", "soon"], "dvc.yaml", "src", 2), (vec!["--out", "no/such/place"], "dvc.yaml", "src", 3)] {
        // Build the arguments - Purpose: Scan plus extras
        let arguments: Vec<&str> = ["scan", "--pipeline", pipeline, "--source", source].into_iter().chain(extra).collect();
        // Run it - Purpose: Capture
        let (exit, out, err) = run(&folder, &arguments);
        // Check code, silence and error form - Purpose: Never a half report
        assert!(exit == code && out.is_empty() && err.contains("\"error_code\""), "{arguments:?} {exit} {err}");
    }
    // A mistaken option is code two and help is success - Purpose: Parser behavior
    assert_eq!((run(&folder, &["scan", "--nonsense"]).0, run(&folder, &["--help"]).0), (2, 0));
}

// Mark as a test - Purpose: Run by cargo
#[test]
// Cloud addresses are refused by the default build - Purpose: Local by default
#[cfg(not(feature = "cloud_storage"))]
// Define the refusal check - Purpose: Only the default build has no cloud code
fn default_build_refuses_cloud_addresses() {
    // Try each form - Purpose: Exit three
    for at in ["gs://b/dvc.yaml", "s3://b/dvc.yaml", "abfss://c@a.dfs.core.windows.net/dvc.yaml"] { assert_eq!(run(&project(&[]), &["scan", "--pipeline", at, "--source", "src"]).0, 3); }
}

// Mark as a test - Purpose: Run by cargo
#[test]
// Size limits, ignore patterns and the step source map work - Purpose: Configuration
fn configuration_settings_apply() {
    // A large file and a mapped step - Purpose: Small limit
    let folder = project(&[("dvc.yaml", "stages:\n  step:\n    cmd: ./run\n    deps: [data]\n"), ("src/step.py", "import time\ntime.time()\n"), ("small.json", "{\"maximum_file_bytes\":5,\"step_source_map\":{\"step\":\"step.py\"}}"), ("map.json", "{\"step_source_map\":{\"step\":\"step.py\"}}"), ("ignore.json", "{\"ignore_patterns\":[\"st*\"],\"step_source_map\":{\"step\":\"step.py\"}}")]);
    // Run with a configuration - Purpose: Text output
    let go = |name: &str| run(&folder, &["scan", "--pipeline", "dvc.yaml", "--source", "src", "--configuration", name, "--output_format", "text"]).1;
    // Too large is listed - Purpose: Bounded
    assert!(go("small.json").contains("file_too_large"));
    // The mapped file is scanned - Purpose: Found
    assert!(go("map.json").contains("clock_read"));
    // An ignored file is not found - Purpose: Said so
    assert!(go("ignore.json").contains("source_not_found"));
}

// Mark as a test - Purpose: Run by cargo
#[cfg(unix)]
// Run it as a test - Purpose: Links exist on these systems
#[test]
// A link in the source folder is not followed - Purpose: Stay inside
fn symbolic_links_are_not_followed() {
    // Link the script to a file outside - Purpose: Escape attempt
    let folder = project(&[("dvc.yaml", ONE_STAGE), ("outside.py", "import time\ntime.time()\n")]);
    // Make the link - Purpose: Inside the source folder
    std::os::unix::fs::symlink(folder.join("outside.py"), folder.join("src/step.py")).unwrap();
    // Scan it - Purpose: Listed
    let (exit, out, _) = run(&folder, &["scan", "--pipeline", "dvc.yaml", "--source", "src"]);
    // Expect the reason and no clock read - Purpose: Not read
    assert!(exit == 1 && out.contains("symbolic_link") && !out.contains("clock_read"), "{out}");
}

// Mark as a test - Purpose: Run by cargo
#[test]
// Hostile nesting and expansion are refused without a crash - Purpose: Untrusted input
fn hostile_inputs_do_not_crash() {
    // Very deep and very long expressions - Purpose: Listed as unscanned
    for code in [format!("x = {}1{}\n", "(".repeat(5000), ")".repeat(5000)), format!("x = {}1\n", "-".repeat(100_000)), format!("x = 1{}\n", "+1".repeat(100_000))] { let (exit, report) = scan_script(&code); assert_eq!((exit, report["unscanned_items"][0]["reason"].as_str()), (1, Some("too_deeply_nested"))); }
    // A YAML alias expansion - Purpose: Refused as malformed
    let mut bomb = String::from("a0: &a0 [1,1,1,1,1,1,1,1,1,1]\n");
    // Each level repeats the one before - Purpose: Exponential
    for level in 1..9 { bomb.push_str(&format!("a{level}: &a{level} [{}]\n", vec![format!("*a{}", level - 1); 10].join(","))); }
    // Scan it - Purpose: Schema error
    assert_eq!(run(&project(&[("dvc.yaml", &bomb)]), &["scan", "--pipeline", "dvc.yaml", "--source", "src"]).0, 2);
    // Deep YAML nesting - Purpose: Schema error
    assert_eq!(run(&project(&[("dvc.yaml", &"[".repeat(100_000))]), &["scan", "--pipeline", "dvc.yaml", "--source", "src"]).0, 2);
}

// Mark as a test - Purpose: Run by cargo
#[test]
// Secrets in matched text are masked - Purpose: Reports must not leak
fn secrets_are_masked_in_reports() {
    // Read an address with a password and a key - Purpose: Both forms
    let (_, report) = scan_script("import requests\nrequests.get('https://user:hunter2@example.com/a?key=abc123')\n");
    // Neither value appears - Purpose: Masked
    let text = report.to_string();
    // Check both - Purpose: Hidden
    assert!(!text.contains("hunter2") && !text.contains("abc123"), "{text}");
}

// Mark as a test - Purpose: Run by cargo
#[test]
// The other commands work and write files - Purpose: Full interface
fn listing_validation_and_output_commands_work() {
    // A small project - Purpose: One script
    let folder = project(&[("dvc.yaml", ONE_STAGE), ("src/step.py", "x=1\n"), ("broken.json", "{}")]);
    // Blind spots - Purpose: Always available
    assert!(run(&folder, &["list_blind_spots"]).1.contains("child processes"));
    // Rules - Purpose: Every rule has a line
    assert_eq!(run(&folder, &["list_rules"]).1.lines().count(), 21);
    // Write a report to a file - Purpose: The out option
    assert_eq!(run(&folder, &["scan", "--pipeline", "dvc.yaml", "--source", "src", "--out", "r.json", "--log_level", "info"]).0, 0);
    // Validate it - Purpose: Matches
    assert_eq!(run(&folder, &["validate_document", "--document", "r.json", "--schema", "audit_report"]).0, 0);
    // A wrong document and an unknown schema - Purpose: Code two
    assert_eq!((run(&folder, &["validate_document", "--document", "broken.json", "--schema", "audit_report"]).0, run(&folder, &["validate_document", "--document", "r.json", "--schema", "nothing"]).0), (2, 2));
    // SARIF has the version - Purpose: Readable by review systems
    assert!(run(&folder, &["scan", "--pipeline", "dvc.yaml", "--source", "src", "--output_format", "sarif"]).1.contains("\"2.1.0\""));
}

// Mark as a test - Purpose: Run by cargo
#[test]
// Data version control settings change what is scanned - Purpose: Caching state and parameters
fn caching_states_and_parameters_are_honored() {
    // An always changed stage and a stage without inputs are not cached - Purpose: Nothing stale
    let definition = "stages:\n  a:\n    cmd: python src/step.py\n    deps: [src/step.py]\n    always_changed: true\n  b:\n    cmd: python src/step.py\n  c:\n    cmd: python src/seeded.py\n    deps: [src/seeded.py]\n    params: [seed]\n";
    // The seeded script reads the parameter file - Purpose: Declared by the parameter
    let folder = project(&[("dvc.yaml", definition), ("src/step.py", "import time\ntime.time()\n"), ("src/seeded.py", "open('params.yaml').read()\n")]);
    // Scan it - Purpose: Clean
    let (exit, out, _) = run(&folder, &["scan", "--pipeline", "dvc.yaml", "--source", "src"]);
    // Two disabled steps and no hazard - Purpose: Correct states
    assert!(exit == 0 && out.matches("\"disabled\"").count() == 2, "{out}");
}

// Mark as a test - Purpose: Run by cargo
#[test]
// Point at the right lines of an Argo file - Purpose: Comments and earlier templates must not steal them
fn argo_line_numbers_point_at_the_step_that_has_the_hazard() {
    // Write two templates that share an image and a first line - Purpose: The layout that was reported wrongly
    let text = concat!(
        "# python:3.12 and day are only words here\n",
        "apiVersion: argoproj.io/v1alpha1\n",
        "kind: Workflow\n",
        "metadata: {name: day}\n",
        "spec:\n",
        "  templates:\n",
        "    - name: first\n",
        "      memoize: {key: a}\n",
        "      script:\n",
        "        image: python:3.12\n",
        "        command: [python]\n",
        "        source: |\n",
        "          import os\n",
        "    - name: second\n",
        "      inputs: {parameters: [{name: day}]}\n",
        "      memoize: {key: b}\n",
        "      script:\n",
        "        image: python:3.12\n",
        "        command: [python]\n",
        "        source: |\n",
        "\n",
        "          import os\n",
        "          import time\n",
        "          time.time()\n",
    );
    // Scan the file - Purpose: Real readers
    let folder = project(&[("wf.yaml", text)]);
    // Run the program - Purpose: JSON report
    let (_, out, err) = run(&folder, &["scan", "--pipeline", "wf.yaml", "--source", "src"]);
    // Parse the report - Purpose: Fail with the error text
    let report: serde_json::Value = serde_json::from_str(&out).unwrap_or_else(|_| panic!("no report: {err}"));
    // Collect step, rule and line - Purpose: Compact assertion
    let found: Vec<(String, String, u64)> = report["hazards"].as_array().unwrap().iter().map(|h| (h["step_name"].as_str().unwrap().into(), h["rule_name"].as_str().unwrap().into(), h["line_number"].as_u64().unwrap())).collect();
    // Expect each hazard on its own line - Purpose: A reader must be able to go there
    assert_eq!(found, [("first".into(), "floating_image_tag".into(), 10), ("second".into(), "unkeyed_declared_input".into(), 15), ("second".into(), "floating_image_tag".into(), 18), ("second".into(), "clock_read".into(), 24)]);
}

// Mark as a test - Purpose: Run by cargo
#[test]
// Report run values that a hand written key leaves out - Purpose: They change while the old result is reused
fn argo_workflow_references_outside_the_key_are_reported() {
    // Use two run values and key only one other - Purpose: A false pass before
    let text = concat!(
        "apiVersion: argoproj.io/v1alpha1\n",
        "kind: Workflow\n",
        "spec:\n",
        "  templates:\n",
        "    - name: s\n",
        "      memoize: {key: \"{{workflow.parameters.region}}\"}\n",
        "      container:\n",
        "        image: python@sha256:0000000000000000000000000000000000000000000000000000000000000000\n",
        "        command: [python, src/step.py]\n",
        "        args: [\"{{workflow.parameters.day}}\", \"{{workflow.parameters.region}}\"]\n",
        "        env:\n",
        "          - {name: STARTED, value: \"{{=workflow.creationTimestamp}}\"}\n",
    );
    // Scan the file - Purpose: Real readers
    let folder = project(&[("wf.yaml", text), ("src/step.py", "x = 1\n")]);
    // Run the program - Purpose: JSON report
    let (exit, out, err) = run(&folder, &["scan", "--pipeline", "wf.yaml", "--source", "src"]);
    // Parse the report - Purpose: Fail with the error text
    let report: serde_json::Value = serde_json::from_str(&out).unwrap_or_else(|_| panic!("no report: {err}"));
    // Collect what was matched and where - Purpose: Compact assertion
    let found: Vec<(String, u64)> = report["hazards"].as_array().unwrap().iter().filter(|h| h["rule_name"] == "unkeyed_declared_input").map(|h| (h["matched_text"].as_str().unwrap().into(), h["line_number"].as_u64().unwrap())).collect();
    // Expect the two unkeyed values only - Purpose: The keyed one is covered
    assert_eq!(found, [("workflow.parameters.day".into(), 10), ("workflow.creationTimestamp".into(), 12)]);
    // Expect the finding code - Purpose: Exit one
    assert_eq!(exit, 1);
}

// Mark as a test - Purpose: Run by cargo
#[test]
// Report the floating image a component gets by default - Purpose: The compiled file reports it, so the source must too
fn python_component_without_base_image_uses_a_floating_image() {
    // Write one component without an image - Purpose: The software kit supplies a tag
    let folder = project(&[("pipeline.py", "from kfp import dsl\n\n\n@dsl.component\ndef count(rows: int) -> int:\n    return rows\n")]);
    // Run the program - Purpose: JSON report
    let (_, out, err) = run(&folder, &["scan", "--pipeline", "pipeline.py", "--source", "src"]);
    // Parse the report - Purpose: Fail with the error text
    let report: serde_json::Value = serde_json::from_str(&out).unwrap_or_else(|_| panic!("no report: {err}"));
    // Expect the image hazard - Purpose: The tag can change
    assert_eq!(rules_of(&report), ["floating_image_tag"]);
    // Expect the decorator line - Purpose: Point at the component
    assert_eq!(report["hazards"][0]["line_number"], 4);
}

// Mark as a test - Purpose: Run by cargo
#[test]
// Judge a seed by the order of calls inside one file - Purpose: A helper defined above main was a false alarm
fn a_seed_set_before_the_call_covers_a_helper_defined_earlier() {
    // Seed in the entry function and draw in a helper - Purpose: The common script layout
    let (exit, report) = scan_script("import random\n\ndef draw():\n    return random.random()\n\ndef main():\n    random.seed(7)\n    draw()\n\nif __name__ == \"__main__\":\n    main()\n");
    // Expect a quiet report - Purpose: The seed runs first
    assert!(exit == 0 && rules_of(&report).is_empty(), "{report}");
}

// Mark as a test - Purpose: Run by cargo
#[test]
// Keep reporting draws that no seed reaches first - Purpose: The new order must not hide them
fn a_draw_called_before_the_seed_or_never_called_is_still_reported() {
    // Call the helper before seeding - Purpose: The draw really is unseeded
    let (_, early) = scan_script("import random\n\ndef draw():\n    return random.random()\n\ndef main():\n    draw()\n    random.seed(7)\n\nmain()\n");
    // Expect the hazard - Purpose: Order of calls
    assert_eq!(rules_of(&early), ["python_random_unseeded"]);
    // Leave one function uncalled - Purpose: A seed inside another function says nothing about it
    let (_, unused) = scan_script("import random\n\ndef draw():\n    return random.random()\n\ndef main():\n    random.seed(7)\n\nmain()\n");
    // Expect the hazard - Purpose: No false pass
    assert_eq!(rules_of(&unused), ["python_random_unseeded"]);
}

// Mark as a test - Purpose: Run by cargo
#[test]
// Accept a seed read from a declared entry of the parameter file - Purpose: It is part of the key
fn a_seed_read_from_a_declared_parameter_file_entry_covers_draws() {
    // Declare one seed entry - Purpose: The usual Data Version Control layout
    let definition = "stages:\n  step:\n    cmd: python src/step.py\n    deps: [src/step.py]\n    params: [prepare.seed]\n";
    // Read it in both common ways - Purpose: Inline and through a with block
    for code in ["import random\nimport yaml\np = yaml.safe_load(open(\"params.yaml\"))[\"prepare\"]\nrandom.seed(p[\"seed\"])\nrandom.random()\n", "import random\nimport yaml\nwith open(\"params.yaml\") as f:\n    p = yaml.safe_load(f)\nrandom.seed(p[\"prepare\"].get(\"seed\"))\nrandom.random()\n"] {
        // Make the project - Purpose: One stage
        let folder = project(&[("dvc.yaml", definition), ("src/step.py", code)]);
        // Scan it - Purpose: Real program
        let (exit, out, err) = run(&folder, &["scan", "--pipeline", "dvc.yaml", "--source", "src"]);
        // Expect no hazard - Purpose: The key holds the seed
        assert!(exit == 0 && out.contains("\"hazards\": []"), "{out}{err}");
    }
    // Read an entry that is not declared - Purpose: Changing it keeps the old result
    let folder = project(&[("dvc.yaml", definition), ("src/step.py", "import random\nimport yaml\np = yaml.safe_load(open(\"params.yaml\"))\nrandom.seed(p[\"train\"][\"seed\"])\nrandom.random()\n")]);
    // Scan it - Purpose: Real program
    let (_, out, _) = run(&folder, &["scan", "--pipeline", "dvc.yaml", "--source", "src"]);
    // Expect the hazard - Purpose: No false pass
    assert!(out.contains("python_random_unseeded"), "{out}");
}

// Mark as a test - Purpose: Run by cargo
#[test]
// Read a workflow that has no container or script - Purpose: Such a file is ordinary and was refused
fn argo_workflows_without_runnable_templates_are_read() {
    // Define the shared first lines - Purpose: One header
    let header = "apiVersion: argoproj.io/v1alpha1\nkind: Workflow\nspec:\n";
    // A resource template only - Purpose: Nothing is cached
    let folder = project(&[("wf.yaml", &format!("{header}  templates:\n    - name: r\n      resource: {{action: create, manifest: x}}\n"))]);
    // Scan it - Purpose: Text form
    let (exit, out, err) = run(&folder, &["scan", "--pipeline", "wf.yaml", "--source", "src", "--output_format", "text"]);
    // Expect a clean result that says nothing is cached - Purpose: Not mistaken for a checked cache
    assert!(exit == 0 && out.contains("cached steps: 0 of 1"), "{out}{err}");
    // A reference to a template held elsewhere - Purpose: Its caching cannot be known
    let folder = project(&[("wf.yaml", &format!("{header}  workflowTemplateRef: {{name: other}}\n"))]);
    // Scan it - Purpose: JSON form
    let (exit, out, err) = run(&folder, &["scan", "--pipeline", "wf.yaml", "--source", "src"]);
    // Expect an incomplete scan - Purpose: Never called clean
    assert!(exit == 1 && out.contains("referenced_template"), "{out}{err}");
}

// Mark as a test - Purpose: Run by cargo
#[test]
// Read templates written inline inside a graph - Purpose: A memoized one was left out without a word
fn argo_inline_templates_are_audited() {
    // Put one memoized container inline in a graph and one in steps - Purpose: Both graph forms
    let text = concat!(
        "apiVersion: argoproj.io/v1alpha1\n",
        "kind: Workflow\n",
        "spec:\n",
        "  templates:\n",
        "    - name: g\n",
        "      dag:\n",
        "        tasks:\n",
        "          - name: a\n",
        "            inline:\n",
        "              memoize: {key: k}\n",
        "              container: {image: busybox}\n",
        "    - name: s\n",
        "      steps:\n",
        "        - - name: b\n",
        "            inline:\n",
        "              memoize: {key: k}\n",
        "              container: {image: alpine}\n",
    );
    // Make the project - Purpose: One file
    let folder = project(&[("wf.yaml", text)]);
    // Scan it - Purpose: JSON form
    let (_, out, err) = run(&folder, &["scan", "--pipeline", "wf.yaml", "--source", "src"]);
    // Parse the report - Purpose: Fail with the error text
    let report: serde_json::Value = serde_json::from_str(&out).unwrap_or_else(|_| panic!("no report: {err}"));
    // Collect step and line of each image hazard - Purpose: Both inline images
    let found: Vec<(String, u64)> = report["hazards"].as_array().unwrap().iter().filter(|h| h["rule_name"] == "floating_image_tag").map(|h| (h["step_name"].as_str().unwrap().into(), h["line_number"].as_u64().unwrap())).collect();
    // Expect both at their own lines - Purpose: Names show where they sit
    assert_eq!(found, [("g/a".into(), 11), ("s/b".into(), 17)]);
}

// Mark as a test - Purpose: Run by cargo
#[test]
// List templates referred to from other definitions - Purpose: Unseen ones must never read as clean
fn argo_references_to_templates_elsewhere_are_listed() {
    // Define a task that refers to another definition - Purpose: Beside a readable template
    let task = "apiVersion: argoproj.io/v1alpha1\nkind: Workflow\nspec:\n  templates:\n    - name: main\n      dag:\n        tasks:\n          - {name: a, templateRef: {name: other, template: t}}\n";
    // Scan it alone - Purpose: The reference is unseen
    let folder = project(&[("wf.yaml", task), ("both.yaml", &format!("{task}---\napiVersion: argoproj.io/v1alpha1\nkind: WorkflowTemplate\nmetadata: {{name: other}}\nspec:\n  templates:\n    - name: t\n      resource: {{action: create}}\n"))]);
    // Run the program - Purpose: JSON report
    let (exit, out, err) = run(&folder, &["scan", "--pipeline", "wf.yaml", "--source", "src"]);
    // Expect the reference by name - Purpose: An incomplete scan
    assert!(exit == 1 && out.contains("other/t") && out.contains("referenced_template"), "{out}{err}");
    // A definition in the same file is read - Purpose: No false alarm
    let (exit, out, err) = run(&folder, &["scan", "--pipeline", "both.yaml", "--source", "src"]);
    // Expect a clean report - Purpose: Nothing is hidden
    assert!(exit == 0 && !out.contains("referenced_template"), "{out}{err}");
}
