// Import the command entry point - Purpose: The program is a thin shell over the library
use cache_key_auditor::command_line::command_line_run;

// Define the program entry function - Purpose: Run the command and exit with its code
fn main() {
    // Collect the arguments - Purpose: The library parses them
    let arguments: Vec<std::ffi::OsString> = std::env::args_os().collect();
    // Run on a thread with a large stack - Purpose: Deeply nested code must not crash the parser walk
    let worker = std::thread::Builder::new().stack_size(512 * 1024 * 1024).spawn(move || command_line_run(arguments));
    // Join the thread - Purpose: A panic or a failed start is an internal error
    let code = worker.ok().and_then(|handle| handle.join().ok()).unwrap_or(4);
    // Exit with the code - Purpose: Callers such as build services read it
    std::process::exit(code);
}
