// Import the serializer - Purpose: Errors are printed as JSON
use serde::Serialize;

// Derive common behavior - Purpose: Errors are compared in tests
#[derive(Debug, Clone, PartialEq)]
// Define the error kinds - Purpose: Each kind has one exit code
pub enum ErrorKind {
    // A configuration or schema problem - Purpose: Exit code two
    Configuration,
    // An input that cannot be read - Purpose: Exit code three
    Unreadable,
    // A fault inside the tool - Purpose: Exit code four
    Internal,
}

// Derive common behavior - Purpose: Errors are compared and printed
#[derive(Debug, Clone, PartialEq)]
// Define the error type - Purpose: A kind plus a plain message
pub struct AuditError {
    // The kind of failure - Purpose: It selects the exit code
    pub kind: ErrorKind,
    // The plain message - Purpose: It tells the user what to fix
    pub message: String,
}

// Define the shared result type - Purpose: Shorter signatures
pub type Outcome<T> = Result<T, AuditError>;

// Derive serialization - Purpose: This is the published error form
#[derive(Serialize)]
// Define the error response - Purpose: Machine readable errors
pub struct ErrorResponse<'a> {
    // The short code - Purpose: Programs branch on it
    pub error_code: &'a str,
    // The message - Purpose: People read it
    pub message: &'a str,
    // Extra lines - Purpose: Required by the schema, usually empty
    pub details: Vec<String>,
}

// Define a function that builds a configuration error - Purpose: Short call sites
pub fn error_model_configuration(message: impl Into<String>) -> AuditError {
    // Return the error - Purpose: Carry the message
    AuditError { kind: ErrorKind::Configuration, message: message.into() }
}

// Define a function that builds an unreadable input error - Purpose: Short call sites
pub fn error_model_unreadable(message: impl Into<String>) -> AuditError {
    // Return the error - Purpose: Carry the message
    AuditError { kind: ErrorKind::Unreadable, message: message.into() }
}

// Define a function that maps an error to its exit code - Purpose: One table for the whole tool
pub fn error_model_exit_code(kind: &ErrorKind) -> i32 {
    // Choose by kind - Purpose: The codes are part of the contract
    match kind {
        // Configuration and schema errors - Purpose: Code two
        ErrorKind::Configuration => 2,
        // Unreadable input - Purpose: Code three
        ErrorKind::Unreadable => 3,
        // Internal faults - Purpose: Code four
        ErrorKind::Internal => 4,
    }
}

// Define a function that renders an error as JSON - Purpose: Written to standard error
pub fn error_model_response(error: &AuditError) -> String {
    // Choose the short code - Purpose: One word per kind
    let error_code = match error.kind { ErrorKind::Configuration => "configuration_error", ErrorKind::Unreadable => "unreadable_input", ErrorKind::Internal => "internal_error" };
    // Build the response - Purpose: The published shape
    let response = ErrorResponse { error_code, message: &error.message, details: Vec::new() };
    // Serialize it - Purpose: A plain struct of strings cannot fail
    serde_json::to_string(&response).unwrap_or_else(|_| error.message.clone())
}
