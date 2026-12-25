// Declare the reader for Argo files - Purpose: One hidden decision per module
pub mod argo_reader;
// Declare the scan pipeline module - Purpose: It orders the steps and picks the verdict
pub mod audit;
// Declare the blind spot module - Purpose: What the tool cannot see is stated in one place
pub mod blind_spot;
// Declare the clock module - Purpose: The current date can be replaced in tests
pub mod clock;
// Declare the code scanner module - Purpose: It matches rules against what the code does
pub mod code_scanner;
// Declare the command line module - Purpose: Arguments in, exit codes out
pub mod command_line;
// Declare the configuration module - Purpose: Settings from defaults, files and options
pub mod configuration;
// Declare the coverage test module - Purpose: It decides whether a declared input covers a read
pub mod coverage_test;
// Declare the data version control reader - Purpose: Read dvc.yaml stages
pub mod data_version_control_reader;
// Declare the definition checker module - Purpose: Images, packages and unkeyed inputs
pub mod definition_checker;
// Declare the line finder - Purpose: Point hazards at the right line
pub mod definition_lines;
// Declare the error model module - Purpose: Every failure maps to one exit code
pub mod error_model;
// Declare the framework profile module - Purpose: What each framework puts into its key, as data
pub mod framework_profile;
// Declare the hazard rule module - Purpose: Rules are editable data
pub mod hazard_rule;
// Declare the Kubeflow reader - Purpose: Read compiled Kubeflow Pipelines files
pub mod kubeflow_reader;
// Declare the location module - Purpose: Local, Google, Amazon and Azure addresses
pub mod location;
// Declare the pipeline model module - Purpose: The one form every later module sees
pub mod pipeline_model;
// Declare the pipeline reader module - Purpose: Choose the reader for a file
pub mod pipeline_reader;
// Build the cloud adapter only on request - Purpose: The default program holds no cloud code
#[cfg(feature = "cloud_storage")]
// Declare the platform adapter module - Purpose: The only place a cloud library is named
pub mod platform_adapter;
// Declare the Python pipeline reader - Purpose: Read decorated component functions
pub mod python_pipeline_reader;
// Declare the Python reader module - Purpose: It hides the chosen parser
pub mod python_reader;
// Declare the report writer module - Purpose: JSON, text and SARIF output
pub mod report_writer;
// Declare the schema registry module - Purpose: The published schemas are built into the program
pub mod schema_registry;
// Declare the source locator module - Purpose: Connect a step to its source files
pub mod source_locator;
// Declare the storage adapter module - Purpose: The trait for reading, listing and writing
pub mod storage_adapter;
// Declare the strict document module - Purpose: Refuse duplicate keys in JSON and YAML
pub mod strict_document;
// Declare the waiver module - Purpose: Written, dated permissions to set a hazard aside
pub mod waiver;
