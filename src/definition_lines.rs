// Import the event reader - Purpose: Only it gives the position of every value
use yaml_rust2::parser::{Event, MarkedEventReceiver, Parser};
// Import the position type - Purpose: Carries the line number
use yaml_rust2::scanner::Marker;
// Import the ordered map - Purpose: Look lines up by path
use std::collections::BTreeMap;

// Define the line of every value of one document - Purpose: Paths are written as JSON pointers
pub type DefinitionLineIndex = BTreeMap<String, usize>;

// Derive common behavior - Purpose: Built while events arrive
#[derive(Default)]
// Define the collector - Purpose: Track where each event sits in the document
struct Collector {
    // Finished and current documents - Purpose: One index each
    documents: Vec<DefinitionLineIndex>,
    // Open collections - Purpose: Path, next list position and waiting key
    open: Vec<(String, Option<usize>, Option<String>)>,
}

// Implement the path building - Purpose: One rule for every value kind
impl Collector {
    // Give the path of the value that starts now - Purpose: None when it is a mapping key
    fn definition_lines_place(&mut self, scalar: Option<&str>) -> Option<String> {
        // The top value has the empty path - Purpose: As JSON pointers do
        let Some((path, position, key)) = self.open.last_mut() else { return Some(String::new()) };
        // List items are numbered - Purpose: Count from zero
        if let Some(number) = position { *number += 1; return Some(format!("{path}/{}", *number - 1)); }
        // A waiting key names the value - Purpose: Use it once
        if let Some(name) = key.take() { return Some(format!("{path}/{}", name.replace('~', "~0").replace('/', "~1"))); }
        // Otherwise this is the key itself - Purpose: Remember it
        *key = Some(scalar.unwrap_or("").to_string());
        // Keys have no path - Purpose: Only values are indexed
        None
    }
}

// Implement the event receiver - Purpose: Record the line of each value
impl MarkedEventReceiver for Collector {
    // Take one event - Purpose: Keep the path stack in step
    fn on_event(&mut self, event: Event, mark: Marker) {
        // Choose by event - Purpose: Only values and collections matter
        match event {
            // A new document - Purpose: Start its index
            Event::DocumentStart => { self.documents.push(DefinitionLineIndex::new()); self.open.clear(); }
            // A collection or a value - Purpose: Record where it starts
            Event::Scalar(..) | Event::Alias(..) | Event::MappingStart(..) | Event::SequenceStart(..) => {
                // Take the text of a scalar - Purpose: It may be a key
                let text = if let Event::Scalar(value, ..) = &event { Some(value.as_str()) } else { None };
                // Find the path - Purpose: Keys are skipped
                let path = self.definition_lines_place(text);
                // Store the line - Purpose: Lines count from one
                if let (Some(path), Some(document)) = (&path, self.documents.last_mut()) { document.insert(path.clone(), mark.line()); }
                // Open a mapping - Purpose: Its keys come next
                if matches!(event, Event::MappingStart(..)) { self.open.push((path.clone().unwrap_or_default(), None, None)); }
                // Open a list - Purpose: Its items come next
                if matches!(event, Event::SequenceStart(..)) { self.open.push((path.unwrap_or_default(), Some(0), None)); }
            }
            // A collection ends - Purpose: Leave it
            Event::MappingEnd | Event::SequenceEnd => { self.open.pop(); }
            // Anything else - Purpose: Nothing to record
            _ => {}
        }
    }
}

// Define a function that indexes every document of a file - Purpose: Call only after the strict reader accepted it
pub fn definition_lines_index(text: &str) -> Vec<DefinitionLineIndex> {
    // Start empty - Purpose: The result
    let mut collector = Collector::default();
    // Read the events - Purpose: A failure only loses line numbers
    let _ = Parser::new_from_str(text).load(&mut collector, true);
    // Return the indexes - Purpose: One per document
    collector.documents
}

// Define a function that finds the first line holding a text - Purpose: Start at the step, skip comments
pub fn definition_lines_find(text: &str, start: usize, needle: &str) -> usize {
    // Define what counts as a match - Purpose: A comment line is never the place
    let matches = |line: &str| !line.trim_start().starts_with('#') && line.contains(needle);
    // Search from the step first, then the whole file - Purpose: A constant may be defined earlier
    let found = text.lines().enumerate().skip(start.saturating_sub(1)).find(|(_, line)| matches(line)).or_else(|| text.lines().enumerate().find(|(_, line)| matches(line)));
    // Give the line or zero - Purpose: Zero means not known
    found.map(|(index, _)| index + 1).unwrap_or(0)
}
