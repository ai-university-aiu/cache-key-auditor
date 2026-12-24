// Import the path helpers - Purpose: Text only path work
use crate::location::{location_join, location_normalize, location_resolve};
// Import the step - Purpose: Command words and embedded code
use crate::pipeline_model::StepRecord;
// Import the listed file - Purpose: Only listed files are ever read
use crate::storage_adapter::ListedFile;
// Import the ordered map - Purpose: Fast lookup in a stable order
use std::collections::BTreeMap;

// Define the source tree - Purpose: The listing of the source folder
pub struct SourceTree {
    // Root location - Purpose: Where files are read from
    pub root: String,
    // Root path inside the project - Purpose: Compare with declared paths
    pub project_prefix: String,
    // Files and whether each is a link - Purpose: The only readable names
    pub files: BTreeMap<String, bool>,
}

// Implement the tree - Purpose: Lookups used by the locator and audit
impl SourceTree {
    // Build from a listing - Purpose: Drop ignored patterns
    pub fn source_locator_tree(root: &str, project_prefix: &str, listed: Vec<ListedFile>, ignore: &[String]) -> SourceTree {
        // Keep the files not ignored - Purpose: The configuration decides
        let files = listed.into_iter().filter(|f| !ignore.iter().any(|p| source_locator_glob(p, &f.relative_path))).map(|f| (f.relative_path, f.is_link)).collect();
        // Return the tree - Purpose: Done
        SourceTree { root: root.into(), project_prefix: project_prefix.into(), files }
    }

    // Give the full location of a file - Purpose: For reading
    pub fn source_locator_location(&self, relative: &str) -> String { location_join(&self.root, relative) }

    // Give the project path of a file - Purpose: For comparison with declared paths
    pub fn source_locator_project_path(&self, relative: &str) -> String { location_resolve(&self.project_prefix, relative) }
}

// Define a function that matches a star pattern - Purpose: Ignore patterns and waiver locations
pub fn source_locator_glob(pattern: &str, text: &str) -> bool {
    // Split on stars - Purpose: The fixed pieces must appear in order
    let pieces: Vec<&str> = pattern.split('*').collect();
    // Without a star the texts must be equal - Purpose: Exact match
    if pieces.len() == 1 { return pattern == text; }
    // The first piece starts the text - Purpose: Anchored start
    let Some(mut rest) = text.strip_prefix(pieces[0]) else { return false };
    // Find each middle piece - Purpose: In order
    for piece in &pieces[1..pieces.len() - 1] { match rest.find(piece) { Some(at) => rest = &rest[at + piece.len()..], None => return false } }
    // The last piece ends the text - Purpose: Anchored end
    rest.ends_with(pieces[pieces.len() - 1])
}

// Define a function that finds a script named by a command word - Purpose: Try the working folder, the root, then a suffix
pub fn source_locator_find_script(tree: &SourceTree, working_folder: &str, word: &str) -> Option<String> {
    // Resolve from the working folder inside the project - Purpose: How the command runs
    let project = location_resolve(working_folder, word);
    // Strip the source prefix - Purpose: Names in the listing are relative to the root
    let inside = if tree.project_prefix.is_empty() { Some(project.as_str()) } else { project.strip_prefix(&format!("{}/", tree.project_prefix)) };
    // Use it when listed - Purpose: Exact hit
    if let Some(found) = inside.filter(|p| !word.starts_with('/') && tree.files.contains_key(*p)) { return Some(found.to_string()); }
    // Try the word under the root - Purpose: Source folder given directly
    let direct = location_normalize(word.trim_start_matches('/'));
    // Use it when listed - Purpose: Exact hit
    if tree.files.contains_key(&direct) { return Some(direct); }
    // Accept a path inside an image when exactly one file ends it - Purpose: /app/train.py names train.py
    let mut suffixes = tree.files.keys().filter(|name| direct.ends_with(&format!("/{name}")));
    // Take the longest only when unique - Purpose: Never guess between two
    match (suffixes.next(), suffixes.next()) { (Some(one), None) if word.starts_with('/') => Some(one.clone()), _ => None }
}

// Derive common behavior - Purpose: Returned to the audit
#[derive(Debug, Default)]
// Define what a command names - Purpose: Scripts found and parts that cannot be scanned
pub struct EntryScripts {
    // Scripts found - Purpose: To scan
    pub found: Vec<String>,
    // Reasons and words not scanned - Purpose: Never silently dropped
    pub missed: Vec<(String, String)>,
}

// Define a function that reads the command of a step - Purpose: Each shell part is judged alone
pub fn source_locator_entry_scripts(tree: &SourceTree, step: &StepRecord) -> EntryScripts {
    // Start empty - Purpose: The result
    let mut entries = EntryScripts::default();
    // Split at shell separators - Purpose: One program per part
    for part in step.command_words.split(|w| matches!(w.as_str(), ";" | "&&" | "||" | "|")) {
        // Skip empty parts - Purpose: Trailing separators
        let Some(program) = part.first() else { continue };
        // Take the program's file name - Purpose: /usr/bin/python3
        let base = program.rsplit('/').next().unwrap_or("");
        // Decide whether it is Python - Purpose: Interpreter or script
        let python = base.starts_with("python") || program.ends_with(".py");
        // Report other programs - Purpose: Their reads are not seen
        if !python { entries.missed.push(("not_python".into(), program.clone())); continue; }
        // Find a module run form - Purpose: python -m package.module
        let module = part.iter().position(|w| w == "-m").and_then(|at| part.get(at + 1)).map(|m| format!("{}.py", m.replace('.', "/")));
        // Find the script word - Purpose: The first .py word
        let Some(word) = module.or_else(|| part.iter().find(|w| w.ends_with(".py")).cloned()) else { entries.missed.push(("source_not_found".into(), part.join(" ").chars().take(80).collect())); continue };
        // Resolve it - Purpose: Only listed files
        match source_locator_find_script(tree, &step.working_folder, &word) { Some(found) => entries.found.push(found), None => entries.missed.push(("source_not_found".into(), word)) }
    }
    // Return the entries - Purpose: Done
    entries
}

// Define a function that finds the local files an import names - Purpose: Follow helpers
pub fn source_locator_imports(tree: &SourceTree, from_file: &str, module: &str, level: usize, names: &[String]) -> Vec<String> {
    // Take the importing file's folder - Purpose: Python searches it first
    let folder = from_file.rsplit_once('/').map(|(f, _)| f).unwrap_or("");
    // Choose the search bases - Purpose: Relative imports climb, others try folder then root
    let bases: Vec<String> = if level > 0 { vec![location_resolve(folder, &"../".repeat(level - 1))] } else { vec![folder.to_string(), String::new()] };
    // Turn the module into a path - Purpose: Dots become folders
    let path = module.replace('.', "/");
    // Try each base - Purpose: First base with a hit wins
    for base in bases {
        // Collect candidate modules - Purpose: The module and its members
        let targets: Vec<String> = std::iter::once(path.clone()).chain(names.iter().map(|n| format!("{path}/{n}"))).collect();
        // Include parent packages - Purpose: Their __init__ files run too
        let parents: Vec<String> = path.match_indices('/').map(|(at, _)| path[..at].to_string()).collect();
        // Keep the files that exist - Purpose: Module or package
        let mut found: Vec<String> = targets.iter().chain(&parents).flat_map(|t| { let joined = location_resolve(&base, t); [format!("{joined}.py"), location_normalize(&format!("{joined}/__init__.py"))] }).filter(|c| tree.files.contains_key(c)).collect();
        // Stop at the first base with a hit - Purpose: Python's own order
        if !found.is_empty() { found.sort(); found.dedup(); return found; }
    }
    // Nothing local - Purpose: An installed library
    Vec::new()
}
