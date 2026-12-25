// Import the syntax tree types - Purpose: The parser's own forms
use rustpython_parser::ast::{self, Expr, Ranged, Stmt};
// Import the parsing entry points - Purpose: Parse whole modules and count tokens
use rustpython_parser::{lexer::lex, Mode, Parse, Tok};
// Import the ordered collections - Purpose: Stable order
use std::collections::{BTreeMap, BTreeSet};

// Define the largest number of tokens in one statement - Purpose: Longer ones could nest too deeply to walk
const MAXIMUM_STATEMENT_TOKENS: usize = 20_000;
// Define the deepest bracket or block nesting - Purpose: Hostile code must not crash the tool
const MAXIMUM_NESTING: usize = 100;
// Define the largest number of elif arms in one file - Purpose: Each arm nests one level deeper
const MAXIMUM_ELIF: usize = 1_000;
// Define the builtins a variable may be bound to without losing the rules that name them bare - Purpose: g = getattr must still be seen as getattr
const BARE_BUILTIN_ALIASES: [&str; 6] = ["getattr", "eval", "exec", "compile", "__import__", "open"];

// Derive common behavior - Purpose: Compared in coverage tests
#[derive(Debug, Clone, PartialEq)]
// Define what is known about a value without running code - Purpose: Paths, names and seeds
pub enum CodeValue {
    // A constant string - Purpose: A path, address or name
    Text(String),
    // Another constant - Purpose: A number or boolean seed
    Literal(String),
    // Something computed - Purpose: The first name it comes from and any constant start
    Computed { root: String, start: String },
}

// Derive common behavior - Purpose: Passed to the scanner
#[derive(Debug, Clone, PartialEq)]
// Define one call - Purpose: The resolved name and what is known about its arguments
pub struct CodeCall {
    // Name with import renames undone - Purpose: Rules match the real name
    pub full_name: String,
    // Positional arguments - Purpose: Paths and seeds
    pub arguments: Vec<CodeValue>,
    // Keyword arguments - Purpose: revision, random_state and more
    pub keywords: Vec<(String, CodeValue)>,
    // Value the method was called on - Purpose: Path objects
    pub receiver: Option<CodeValue>,
    // Function whose result the method was called on - Purpose: Caching options of tasks
    pub receiver_producer: String,
    // Line in the unit - Purpose: Point at the hazard
    pub line: usize,
}

// Derive common behavior - Purpose: Passed to the scanner
#[derive(Debug, Clone, PartialEq)]
// Define what the scanner sees, in reading order - Purpose: One walk, many checks
pub enum CodeEvent {
    // An import statement - Purpose: Local files are followed
    Import { module: String, level: usize, names: Vec<String>, line: usize },
    // A function or method call - Purpose: Most rules match calls
    Call(CodeCall),
    // A read of the environment without a call - Purpose: Subscripts and whole mapping reads
    EnvironmentRead { variable: Option<String>, line: usize },
}

// Define a parsed module - Purpose: The tree and the line table
pub struct PythonModule {
    // Statements - Purpose: The tree
    suite: Vec<Stmt>,
    // Byte offset of each line start - Purpose: Turn offsets into lines
    line_starts: Vec<usize>,
}

// Define a function that refuses code too deeply nested to walk - Purpose: A clear reason instead of a crash
fn python_reader_guard(text: &str) -> Result<(), String> {
    // Start the counters - Purpose: Statement length, brackets, blocks and elif arms
    let (mut tokens, mut brackets, mut blocks, mut elifs) = (0usize, 0usize, 0usize, 0usize);
    // Visit every token - Purpose: The lexer does not recurse
    for item in lex(text, Mode::Module) {
        // Stop at the first lexing error - Purpose: The file is unparseable
        let (token, _) = item.map_err(|_| "unparseable".to_string())?;
        // Count by kind - Purpose: Track nesting
        match token {
            // A statement ends - Purpose: Reset its length
            Tok::Newline | Tok::Semi => tokens = 0,
            // An opening bracket - Purpose: One level deeper
            Tok::Lpar | Tok::Lsqb | Tok::Lbrace => brackets += 1,
            // A closing bracket - Purpose: One level up
            Tok::Rpar | Tok::Rsqb | Tok::Rbrace => brackets = brackets.saturating_sub(1),
            // A block opens - Purpose: One level deeper
            Tok::Indent => blocks += 1,
            // A block closes - Purpose: One level up
            Tok::Dedent => blocks = blocks.saturating_sub(1),
            // An elif arm - Purpose: Nested in the tree
            Tok::Elif => elifs += 1,
            // Anything else - Purpose: Only counted below
            _ => {}
        }
        // Count the token - Purpose: Long chains nest deeply
        tokens += 1;
        // Refuse past any limit - Purpose: Listed as unscanned
        if tokens > MAXIMUM_STATEMENT_TOKENS || brackets > MAXIMUM_NESTING || blocks > MAXIMUM_NESTING || elifs > MAXIMUM_ELIF { return Err("too_deeply_nested".into()); }
    }
    // Accept - Purpose: Safe to parse
    Ok(())
}

// Define a function that parses Python text - Purpose: Never imports or runs anything
pub fn python_reader_parse(text: &str) -> Result<PythonModule, String> {
    // Drop a byte order mark - Purpose: Python accepts it
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    // Check the limits first - Purpose: Protect the walk
    python_reader_guard(text)?;
    // Parse the module - Purpose: Syntax errors are reported by name only
    let suite = ast::Suite::parse(text, "<step>").map_err(|_| "unparseable".to_string())?;
    // Record line starts - Purpose: Line numbers
    let line_starts = std::iter::once(0).chain(text.match_indices('\n').map(|(at, _)| at + 1)).collect();
    // Return the module - Purpose: Done
    Ok(PythonModule { suite, line_starts })
}

// Define the walker - Purpose: Collect events while tracking names
struct Walker<'a> {
    // Line table - Purpose: Line numbers
    line_starts: &'a [usize],
    // Import renames - Purpose: Local name to real name
    aliases: BTreeMap<String, String>,
    // Values of simple variables - Purpose: Follow constants and artifact paths
    variables: BTreeMap<String, CodeValue>,
    // Function that produced each variable - Purpose: Task objects
    producers: BTreeMap<String, String>,
    // Open file handles and their constant paths - Purpose: Know which parameter file is loaded
    opened: BTreeMap<String, String>,
    // Events in reading order - Purpose: The result
    events: Vec<CodeEvent>,
}

// Implement the walker - Purpose: One method per tree level
impl Walker<'_> {
    // Give the line of a node - Purpose: Binary search of the line table
    fn python_reader_line(&self, node: &impl Ranged) -> usize { self.line_starts.partition_point(|start| *start <= node.range().start().to_usize()) }

    // Give the real dotted name of a name chain - Purpose: Undo import renames
    fn python_reader_name(&self, node: &Expr) -> Option<String> {
        // Choose by shape - Purpose: Only names and attributes form a chain
        match node {
            // A bare name - Purpose: Replace an import rename
            Expr::Name(name) => Some(self.aliases.get(name.id.as_str()).cloned().unwrap_or_else(|| name.id.to_string())),
            // An attribute - Purpose: Extend the chain
            Expr::Attribute(attribute) => self.python_reader_name(&attribute.value).map(|base| format!("{base}.{}", attribute.attr)),
            // A call inside a chain - Purpose: Keep the constructor's name
            Expr::Call(call) => self.python_reader_name(&call.func).map(|base| format!("{base}()")),
            // Anything else - Purpose: No name
            _ => None,
        }
    }

    // Evaluate what is known about an expression - Purpose: Constants, joins and artifact paths
    fn python_reader_value(&self, node: &Expr, depth: usize) -> CodeValue {
        // Define the unknown value - Purpose: Used by many arms
        let unknown = || CodeValue::Computed { root: String::new(), start: String::new() };
        // Stop deep chains - Purpose: Bounded work
        if depth > 40 { return unknown(); }
        // Choose by shape - Purpose: Follow the common path building forms
        match node {
            // A constant - Purpose: Text or other literal
            Expr::Constant(constant) => match &constant.value { ast::Constant::Str(text) => CodeValue::Text(text.clone()), ast::Constant::None => unknown(), other => CodeValue::Literal(format!("{other:?}")) },
            // A variable - Purpose: Its tracked value or its own name
            Expr::Name(name) => self.variables.get(name.id.as_str()).cloned().unwrap_or_else(|| CodeValue::Computed { root: name.id.to_string(), start: String::new() }),
            // An attribute - Purpose: Comes from its base
            Expr::Attribute(attribute) => match self.python_reader_value(&attribute.value, depth + 1) { CodeValue::Computed { root, .. } => CodeValue::Computed { root, start: String::new() }, _ => unknown() },
            // A formatted string - Purpose: Join the pieces
            Expr::JoinedStr(joined) => self.python_reader_combine(joined.values.iter().collect(), "", depth),
            // A formatted piece - Purpose: Its inner value
            Expr::FormattedValue(piece) => self.python_reader_value(&piece.value, depth + 1),
            // Addition or path division - Purpose: Join both sides
            Expr::BinOp(operation) if matches!(operation.op, ast::Operator::Add | ast::Operator::Div) => self.python_reader_combine(vec![&operation.left, &operation.right], if operation.op == ast::Operator::Div { "/" } else { "" }, depth),
            // A path building call - Purpose: os.path.join, Path and str keep their parts
            Expr::Call(call) if self.python_reader_name(&call.func).is_some_and(|n| matches!(n.as_str(), "os.path.join" | "pathlib.Path" | "str" | "os.fspath")) => self.python_reader_combine(call.args.iter().collect(), "/", depth),
            // An entry of a loaded parameter file - Purpose: A seed read from it is part of the key
            Expr::Subscript(entry) => { let base = self.python_reader_value(&entry.value, depth + 1); let key = self.python_reader_value(&entry.slice, depth + 1); python_reader_entry(base, key) }
            // A loaded parameter file, or one entry asked for by name - Purpose: The other common reading forms
            Expr::Call(call) => match (self.python_reader_loaded(call), call.func.as_ref()) {
                // A whole parameter file - Purpose: Remember which one
                (Some(file), _) => CodeValue::Computed { root: format!("{PARAMETER_FILE}{file}:"), start: String::new() },
                // The get method of a mapping - Purpose: Same meaning as a subscript
                (None, Expr::Attribute(method)) if method.attr.as_str() == "get" && !call.args.is_empty() => python_reader_entry(self.python_reader_value(&method.value, depth + 1), self.python_reader_value(&call.args[0], depth + 1)),
                // Any other call - Purpose: Unknown
                _ => unknown(),
            },
            // Anything else - Purpose: Unknown
            _ => unknown(),
        }
    }

    // Give the constant path of an open call or an open handle - Purpose: Both ways of loading a file
    fn python_reader_opened(&self, node: &Expr) -> Option<String> {
        // Choose by shape - Purpose: A call or a bound name
        match node {
            // A direct open - Purpose: Take its constant first argument
            Expr::Call(call) if self.python_reader_name(&call.func).as_deref() == Some("open") => match call.args.first().map(|a| self.python_reader_value(a, 0)) { Some(CodeValue::Text(path)) => Some(path), _ => None },
            // A handle bound earlier - Purpose: From a with block or an assignment
            Expr::Name(name) => self.opened.get(name.id.as_str()).cloned(),
            // Anything else - Purpose: Unknown
            _ => None,
        }
    }

    // Say which parameter file a call loads - Purpose: Only the usual loaders are known
    fn python_reader_loaded(&self, call: &ast::ExprCall) -> Option<String> {
        // Choose by the real name - Purpose: Import renames are undone
        match self.python_reader_name(&call.func)?.as_str() {
            // A loader given an open file - Purpose: YAML and JSON parameter files
            "yaml.safe_load" | "yaml.full_load" | "yaml.load" | "json.load" => self.python_reader_opened(call.args.first()?),
            // The framework's own reader - Purpose: It reads the default file
            "dvc.api.params_show" if call.args.is_empty() => Some("params.yaml".into()),
            // Anything else - Purpose: Not a loader
            _ => None,
        }
    }

    // Join several expressions - Purpose: All constant gives a constant
    fn python_reader_combine(&self, parts: Vec<&Expr>, separator: &str, depth: usize) -> CodeValue {
        // Collect the text so far - Purpose: The constant start
        let mut text = String::new();
        // Visit each part - Purpose: Stop at the first computed one
        for (index, part) in parts.iter().enumerate() {
            // Add the separator - Purpose: Only between parts
            if index > 0 && !text.ends_with(separator) { text.push_str(separator); }
            // Evaluate the part - Purpose: Constant or computed
            match self.python_reader_value(part, depth + 1) {
                // Append text - Purpose: Still constant
                CodeValue::Text(piece) => text.push_str(&piece),
                // Append a number - Purpose: Still constant
                CodeValue::Literal(piece) => text.push_str(&piece),
                // Computed - Purpose: Keep where it comes from and what came before
                CodeValue::Computed { root, start } => return CodeValue::Computed { root, start: format!("{text}{start}") },
            }
        }
        // Return the constant - Purpose: Done
        CodeValue::Text(text)
    }

    // Walk a list of statements - Purpose: Reading order
    fn python_reader_block(&mut self, body: &[Stmt]) {
        // Visit each statement - Purpose: In order
        for statement in body { self.python_reader_statement(statement); }
    }

    // Record a simple assignment - Purpose: Later reads can follow it
    fn python_reader_assign(&mut self, target: &Expr, value: &Expr) {
        // Only plain names are tracked - Purpose: Other targets are walked as code
        let Expr::Name(name) = target else { return self.python_reader_expression(target) };
        // Evaluate before storing - Purpose: The old value may be used
        let known = self.python_reader_value(value, 0);
        // Remember a renamed function - Purpose: now = datetime.now, or g = getattr
        match self.python_reader_name(value) {
            // A name reached through an earlier import - Purpose: now = datetime.now
            Some(real) if real.contains('.') && !real.contains("()") && self.aliases.values().any(|a| real.starts_with(a.as_str())) => { self.aliases.insert(name.id.to_string(), real); }
            // A bare builtin that a hazard rule names without a dot - Purpose: g = getattr must still read as getattr
            Some(real) if BARE_BUILTIN_ALIASES.contains(&real.as_str()) => { self.aliases.insert(name.id.to_string(), real); }
            // Anything else - Purpose: No longer a known alias
            _ => { self.aliases.remove(name.id.as_str()); }
        }
        // Remember which function produced it - Purpose: Task objects
        if let Expr::Call(call) = value && let Some(producer) = self.python_reader_name(&call.func) { self.producers.insert(name.id.to_string(), producer); }
        // Remember or forget an open handle - Purpose: A later load reads that path
        match self.python_reader_opened(value) { Some(path) => { self.opened.insert(name.id.to_string(), path); } None => { self.opened.remove(name.id.as_str()); } }
        // Store the value - Purpose: Done
        self.variables.insert(name.id.to_string(), known);
    }

    // Walk a function body with its own names - Purpose: Parameters shadow outer variables
    fn python_reader_function(&mut self, arguments: &ast::Arguments, decorators: &[Expr], body: &[Stmt]) {
        // Walk decorators and defaults - Purpose: They run when the module loads
        for decorator in decorators { self.python_reader_expression(decorator); }
        // Walk default values - Purpose: A default can read the clock
        for default in arguments.posonlyargs.iter().chain(&arguments.args).chain(&arguments.kwonlyargs).filter_map(|a| a.default.as_deref()) { self.python_reader_expression(default); }
        // Save the outer variables - Purpose: Restore after the body
        let saved = self.variables.clone();
        // Forget shadowed names - Purpose: A parameter is its own root
        for argument in arguments.posonlyargs.iter().chain(&arguments.args).chain(&arguments.kwonlyargs) { self.variables.remove(argument.def.arg.as_str()); }
        // Walk the body - Purpose: In order
        self.python_reader_block(body);
        // Restore - Purpose: Leave the scope
        self.variables = saved;
    }

    // Walk one statement - Purpose: Visit every expression in it
    fn python_reader_statement(&mut self, statement: &Stmt) {
        // Find the line - Purpose: Imports need it
        let line = self.python_reader_line(statement);
        // Choose by statement kind - Purpose: Every kind is handled
        match statement {
            // A plain import - Purpose: Record renames
            Stmt::Import(import) => for alias in &import.names {
                // Take the real name - Purpose: The dotted module
                let real = alias.name.to_string();
                // Without a rename only the first part is bound - Purpose: import os.path binds os
                match &alias.asname { Some(short) => self.aliases.insert(short.to_string(), real.clone()), None => { let first = real.split('.').next().unwrap_or("").to_string(); self.aliases.insert(first.clone(), first) } };
                // Emit the import - Purpose: Local files are followed
                self.events.push(CodeEvent::Import { module: real, level: 0, names: Vec::new(), line });
            },
            // A from import - Purpose: Record renames of members
            Stmt::ImportFrom(import) => {
                // Take the module and level - Purpose: Relative imports count dots
                let (module, level) = (import.module.as_ref().map(ToString::to_string).unwrap_or_default(), import.level.map(|l| l.to_u32() as usize).unwrap_or(0));
                // Bind each member - Purpose: Short name to full name
                for alias in &import.names { self.aliases.insert(alias.asname.as_ref().unwrap_or(&alias.name).to_string(), if module.is_empty() { alias.name.to_string() } else { format!("{module}.{}", alias.name) }); }
                // Emit the import - Purpose: Members may be submodules
                self.events.push(CodeEvent::Import { module, level, names: import.names.iter().map(|a| a.name.to_string()).collect(), line });
            }
            // Functions - Purpose: Own scope
            Stmt::FunctionDef(f) => self.python_reader_function(&f.args, &f.decorator_list, &f.body),
            // Asynchronous functions - Purpose: Own scope
            Stmt::AsyncFunctionDef(f) => self.python_reader_function(&f.args, &f.decorator_list, &f.body),
            // Classes - Purpose: Bases, decorators and body run
            Stmt::ClassDef(c) => { for e in c.decorator_list.iter().chain(&c.bases).chain(c.keywords.iter().map(|k| &k.value)) { self.python_reader_expression(e); } self.python_reader_block(&c.body); }
            // Return - Purpose: Its value
            Stmt::Return(r) => if let Some(value) = &r.value { self.python_reader_expression(value) },
            // Delete - Purpose: Targets may call
            Stmt::Delete(d) => for target in &d.targets { self.python_reader_expression(target) },
            // Assignment - Purpose: Walk the value then track names
            Stmt::Assign(a) => { self.python_reader_expression(&a.value); for target in &a.targets { self.python_reader_assign(target, &a.value); } }
            // Augmented assignment - Purpose: The name is no longer constant
            Stmt::AugAssign(a) => { self.python_reader_expression(&a.value); self.python_reader_expression(&a.target); if let Expr::Name(n) = a.target.as_ref() { self.variables.remove(n.id.as_str()); } }
            // Annotated assignment - Purpose: Same as assignment
            Stmt::AnnAssign(a) => if let Some(value) = &a.value { self.python_reader_expression(value); self.python_reader_assign(&a.target, value); },
            // For loops - Purpose: Iterable then body
            Stmt::For(f) => { self.python_reader_expression(&f.iter); self.python_reader_expression(&f.target); self.python_reader_block(&f.body); self.python_reader_block(&f.orelse); }
            // Asynchronous for loops - Purpose: Same
            Stmt::AsyncFor(f) => { self.python_reader_expression(&f.iter); self.python_reader_expression(&f.target); self.python_reader_block(&f.body); self.python_reader_block(&f.orelse); }
            // While loops - Purpose: Test then body
            Stmt::While(w) => { self.python_reader_expression(&w.test); self.python_reader_block(&w.body); self.python_reader_block(&w.orelse); }
            // Conditionals - Purpose: Every arm is read
            Stmt::If(i) => { self.python_reader_expression(&i.test); self.python_reader_block(&i.body); self.python_reader_block(&i.orelse); }
            // With blocks - Purpose: The context value and the bound name
            Stmt::With(w) => { for item in &w.items { self.python_reader_expression(&item.context_expr); if let Some(t) = &item.optional_vars { self.python_reader_assign(t, &item.context_expr); } } self.python_reader_block(&w.body); }
            // Asynchronous with blocks - Purpose: Same
            Stmt::AsyncWith(w) => { for item in &w.items { self.python_reader_expression(&item.context_expr); } self.python_reader_block(&w.body); }
            // Match statements - Purpose: Subject, guards and bodies
            Stmt::Match(m) => { self.python_reader_expression(&m.subject); for case in &m.cases { if let Some(g) = &case.guard { self.python_reader_expression(g); } self.python_reader_block(&case.body); } }
            // Raise - Purpose: Its values
            Stmt::Raise(r) => for e in r.exc.iter().chain(&r.cause) { self.python_reader_expression(e) },
            // Try blocks - Purpose: Every part
            Stmt::Try(t) => { self.python_reader_block(&t.body); self.python_reader_handlers(&t.handlers); self.python_reader_block(&t.orelse); self.python_reader_block(&t.finalbody); }
            // Exception group try blocks - Purpose: Every part
            Stmt::TryStar(t) => { self.python_reader_block(&t.body); self.python_reader_handlers(&t.handlers); self.python_reader_block(&t.orelse); self.python_reader_block(&t.finalbody); }
            // Assert - Purpose: Test and message
            Stmt::Assert(a) => { self.python_reader_expression(&a.test); if let Some(m) = &a.msg { self.python_reader_expression(m); } }
            // A bare expression - Purpose: Usually a call
            Stmt::Expr(e) => self.python_reader_expression(&e.value),
            // Type aliases, global, nonlocal, pass, break, continue - Purpose: Nothing runs
            _ => {}
        }
    }

    // Walk exception handlers - Purpose: Shared by both try forms
    fn python_reader_handlers(&mut self, handlers: &[ast::ExceptHandler]) {
        // Visit each handler - Purpose: Type and body
        for ast::ExceptHandler::ExceptHandler(handler) in handlers { if let Some(t) = &handler.type_ { self.python_reader_expression(t); } self.python_reader_block(&handler.body); }
    }

    // Walk comprehensions - Purpose: Iterables and conditions
    fn python_reader_generators(&mut self, generators: &[ast::Comprehension]) {
        // Visit each clause - Purpose: In order
        for g in generators { self.python_reader_expression(&g.iter); for c in &g.ifs { self.python_reader_expression(c); } }
    }

    // Walk one call - Purpose: Emit it and walk its parts
    fn python_reader_call(&mut self, call: &ast::ExprCall) {
        // Walk the receiver - Purpose: Chains such as a().b()
        let (receiver, receiver_producer) = match call.func.as_ref() {
            // A method call - Purpose: Walk the object it is called on
            Expr::Attribute(a) => { self.python_reader_expression_quiet(&a.value); let producer = match a.value.as_ref() { Expr::Call(c) => self.python_reader_name(&c.func), Expr::Name(n) => self.producers.get(n.id.as_str()).cloned(), _ => None }; (Some(self.python_reader_value(&a.value, 0)), producer.unwrap_or_default()) }
            // A plain name - Purpose: Nothing to walk
            Expr::Name(_) => (None, String::new()),
            // Something else called - Purpose: Walk it
            other => { self.python_reader_expression(other); (None, String::new()) }
        };
        // Resolve the name - Purpose: An unnamed target keeps only the method
        let full_name = self.python_reader_name(&call.func).unwrap_or_else(|| match call.func.as_ref() { Expr::Attribute(a) => format!("?.{}", a.attr), _ => "?".into() });
        // Evaluate the arguments - Purpose: What is known about each
        let arguments = call.args.iter().map(|a| self.python_reader_value(a, 0)).collect();
        // Evaluate the keywords - Purpose: Only named ones
        let keywords = call.keywords.iter().filter_map(|k| k.arg.as_ref().map(|name| (name.to_string(), self.python_reader_value(&k.value, 0)))).collect();
        // Emit the call - Purpose: In reading order
        self.events.push(CodeEvent::Call(CodeCall { full_name, arguments, keywords, receiver, receiver_producer, line: self.python_reader_line(call) }));
        // Walk the arguments - Purpose: Nested calls
        for argument in call.args.iter().chain(call.keywords.iter().map(|k| &k.value)) { self.python_reader_expression(argument); }
    }

    // Walk a method receiver without reporting a bare environment read - Purpose: os.environ.get is one read, not two
    fn python_reader_expression_quiet(&mut self, node: &Expr) {
        // Skip the environment mapping itself - Purpose: The call reports it
        if self.python_reader_name(node).as_deref() != Some("os.environ") { self.python_reader_expression(node); }
    }

    // Walk one expression - Purpose: Find calls and environment reads
    fn python_reader_expression(&mut self, node: &Expr) {
        // Find the line - Purpose: Environment reads need it
        let line = self.python_reader_line(node);
        // Choose by expression kind - Purpose: Every kind with children is handled
        match node {
            // Calls - Purpose: The main event
            Expr::Call(call) => self.python_reader_call(call),
            // Subscripts - Purpose: os.environ["NAME"]
            Expr::Subscript(s) => {
                // Check for the environment - Purpose: Reads only, not assignments
                if self.python_reader_name(&s.value).as_deref() == Some("os.environ") { if matches!(s.ctx, ast::ExprContext::Load) { let variable = match self.python_reader_value(&s.slice, 0) { CodeValue::Text(t) => Some(t), _ => None }; self.events.push(CodeEvent::EnvironmentRead { variable, line }); } } else { self.python_reader_expression(&s.value); }
                // Walk the index - Purpose: It may call
                self.python_reader_expression(&s.slice);
            }
            // Attributes - Purpose: A bare os.environ reads everything
            Expr::Attribute(a) => if self.python_reader_name(node).as_deref() == Some("os.environ") { self.events.push(CodeEvent::EnvironmentRead { variable: None, line }) } else { self.python_reader_expression(&a.value) },
            // Boolean operators - Purpose: All values
            Expr::BoolOp(b) => for v in &b.values { self.python_reader_expression(v) },
            // Assignment expressions - Purpose: Value then name
            Expr::NamedExpr(n) => { self.python_reader_expression(&n.value); self.python_reader_assign(&n.target, &n.value); }
            // Binary operators - Purpose: Both sides
            Expr::BinOp(b) => { self.python_reader_expression(&b.left); self.python_reader_expression(&b.right); }
            // Unary operators - Purpose: Operand
            Expr::UnaryOp(u) => self.python_reader_expression(&u.operand),
            // Lambdas - Purpose: Body
            Expr::Lambda(l) => self.python_reader_expression(&l.body),
            // Conditional expressions - Purpose: All three
            Expr::IfExp(i) => { self.python_reader_expression(&i.test); self.python_reader_expression(&i.body); self.python_reader_expression(&i.orelse); }
            // Dictionaries - Purpose: Keys and values
            Expr::Dict(d) => for e in d.keys.iter().flatten().chain(&d.values) { self.python_reader_expression(e) },
            // Sets - Purpose: Elements
            Expr::Set(s) => for e in &s.elts { self.python_reader_expression(e) },
            // Lists - Purpose: Elements
            Expr::List(s) => for e in &s.elts { self.python_reader_expression(e) },
            // Tuples - Purpose: Elements
            Expr::Tuple(s) => for e in &s.elts { self.python_reader_expression(e) },
            // List comprehensions - Purpose: Clauses and element
            Expr::ListComp(c) => { self.python_reader_generators(&c.generators); self.python_reader_expression(&c.elt); }
            // Set comprehensions - Purpose: Clauses and element
            Expr::SetComp(c) => { self.python_reader_generators(&c.generators); self.python_reader_expression(&c.elt); }
            // Generator expressions - Purpose: Clauses and element
            Expr::GeneratorExp(c) => { self.python_reader_generators(&c.generators); self.python_reader_expression(&c.elt); }
            // Dictionary comprehensions - Purpose: Clauses, key and value
            Expr::DictComp(c) => { self.python_reader_generators(&c.generators); self.python_reader_expression(&c.key); self.python_reader_expression(&c.value); }
            // Await - Purpose: Inner value
            Expr::Await(a) => self.python_reader_expression(&a.value),
            // Yield - Purpose: Inner value
            Expr::Yield(y) => if let Some(v) = &y.value { self.python_reader_expression(v) },
            // Yield from - Purpose: Inner value
            Expr::YieldFrom(y) => self.python_reader_expression(&y.value),
            // Comparisons - Purpose: All operands
            Expr::Compare(c) => { self.python_reader_expression(&c.left); for e in &c.comparators { self.python_reader_expression(e) } }
            // Formatted pieces - Purpose: Inner value
            Expr::FormattedValue(f) => self.python_reader_expression(&f.value),
            // Formatted strings - Purpose: All pieces
            Expr::JoinedStr(j) => for v in &j.values { self.python_reader_expression(v) },
            // Starred values - Purpose: Inner value
            Expr::Starred(s) => self.python_reader_expression(&s.value),
            // Slices - Purpose: Bounds
            Expr::Slice(s) => for e in s.lower.iter().chain(&s.upper).chain(&s.step) { self.python_reader_expression(e) },
            // Names and constants - Purpose: Nothing runs
            _ => {}
        }
    }
}

// Mark the root of a value taken from a parameter file - Purpose: It can never be a Python name
pub const PARAMETER_FILE: &str = "parameter_file:";

// Define a function that takes one named entry of a parameter file value - Purpose: Build its dotted name
fn python_reader_entry(base: CodeValue, key: CodeValue) -> CodeValue {
    // Choose by what is known - Purpose: Only a parameter file with a constant key is followed
    match (base, key) {
        // Extend the dotted name - Purpose: The declared form is section.name
        (CodeValue::Computed { root, .. }, CodeValue::Text(key)) if root.starts_with(PARAMETER_FILE) => CodeValue::Computed { root: format!("{root}{}{key}", if root.ends_with(':') { "" } else { "." }), start: String::new() },
        // Anything else - Purpose: Unknown
        _ => CodeValue::Computed { root: String::new(), start: String::new() },
    }
}

// Define a function that moves each called function's events to its first call - Purpose: Approximate the running order
fn python_reader_call_order(events: Vec<CodeEvent>, functions: &BTreeMap<String, std::ops::Range<usize>>) -> Vec<CodeEvent> {
    // Collect the names that are called - Purpose: Uncalled functions stay where they are written
    let called: BTreeSet<&str> = events.iter().filter_map(|e| match e { CodeEvent::Call(c) if functions.contains_key(&c.full_name) => Some(c.full_name.as_str()), _ => None }).collect();
    // Mark the events inside called functions - Purpose: They wait for their call
    let mut waits = vec![false; events.len()];
    // Visit each called function - Purpose: Mark its span
    for name in &called { for at in functions[*name].clone() { waits[at] = true; } }
    // Mark the events already placed - Purpose: Each appears once, even with recursion
    let mut placed = vec![false; events.len()];
    // Collect the new order - Purpose: The result
    let mut order = Vec::with_capacity(events.len());
    // Keep the functions already entered - Purpose: Enter each once
    let mut entered: BTreeSet<&str> = BTreeSet::new();
    // Start from the events that do not wait, then any never reached - Purpose: Functions that only call each other are kept
    for start in (0..events.len()).filter(|at| !waits[*at]).chain(0..events.len()) {
        // Keep a stack instead of recursing - Purpose: Long call chains must not overflow
        let mut stack = vec![start];
        // Place events until the stack is empty - Purpose: A call is followed by its body
        while let Some(at) = stack.pop() {
            // Skip placed events - Purpose: Once only
            if std::mem::replace(&mut placed[at], true) { continue; }
            // Place this one - Purpose: In running order
            order.push(at);
            // Follow a call to a function of this file - Purpose: Its body runs now
            if let CodeEvent::Call(c) = &events[at] && let Some((name, span)) = functions.get_key_value(&c.full_name) && entered.insert(name.as_str()) { stack.extend(span.clone().rev()); }
        }
    }
    // Arrange the events - Purpose: Move them without copying
    let mut slots: Vec<Option<CodeEvent>> = events.into_iter().map(Some).collect();
    // Take them in the new order - Purpose: Every index appears once
    order.into_iter().filter_map(|at| slots[at].take()).collect()
}

// Define a function that lists the events of a module or one of its functions - Purpose: The scanner's input
pub fn python_reader_events(module: &PythonModule, function_name: Option<&str>) -> Vec<CodeEvent> {
    // Start the walker - Purpose: Empty name tables
    let mut walker = Walker { line_starts: &module.line_starts, aliases: BTreeMap::new(), variables: BTreeMap::new(), producers: BTreeMap::new(), opened: BTreeMap::new(), events: Vec::new() };
    // Choose what to walk - Purpose: One component or the whole file
    match function_name {
        // The whole file - Purpose: A script, read in the order its own calls run
        None => {
            // Collect where each top level function's events lie - Purpose: They move to the first call
            let mut functions = BTreeMap::new();
            // Visit each statement - Purpose: In order
            for statement in &module.suite {
                // Note where its events start - Purpose: Before walking it
                let start = walker.events.len();
                // Walk it - Purpose: Emit its events
                walker.python_reader_statement(statement);
                // Name a function statement - Purpose: Only these can be moved
                let name = match statement { Stmt::FunctionDef(f) => Some(f.name.to_string()), Stmt::AsyncFunctionDef(f) => Some(f.name.to_string()), _ => None };
                // Remember the span - Purpose: Used by the reorder
                if let Some(name) = name { functions.insert(name, start..walker.events.len()); }
            }
            // Reorder by calls - Purpose: A seed set before a call covers the called helper
            walker.events = python_reader_call_order(walker.events, &functions);
        }
        // One function - Purpose: Module imports and constants, then the function
        Some(wanted) => {
            // Read the module imports and assignments first - Purpose: The function may use them
            for statement in &module.suite { if matches!(statement, Stmt::Import(_) | Stmt::ImportFrom(_) | Stmt::Assign(_)) { walker.python_reader_statement(statement); } }
            // Drop module level reads - Purpose: Only imports are kept
            walker.events.retain(|e| matches!(e, CodeEvent::Import { .. }));
            // Walk the wanted function - Purpose: The component
            for statement in &module.suite { match statement { Stmt::FunctionDef(f) if f.name.as_str() == wanted => walker.python_reader_function(&f.args, &[], &f.body), _ => {} } }
        }
    }
    // Return the events - Purpose: Done
    walker.events
}

// Derive common behavior - Purpose: Returned to the pipeline reader
#[derive(Debug, Clone, PartialEq)]
// Define one component function - Purpose: What a decorator declares
pub struct ComponentInfo {
    // Function name - Purpose: The step name
    pub function_name: String,
    // Plain parameters - Purpose: Part of the key
    pub parameter_names: BTreeSet<String>,
    // Input artifacts - Purpose: Paths from them are declared
    pub artifact_names: BTreeSet<String>,
    // Base image - Purpose: Checked for a digest
    pub base_image: Option<String>,
    // Packages to install - Purpose: Checked for exact versions
    pub packages: Vec<String>,
    // Line of the decorator - Purpose: Point hazards at the component
    pub decorator_line: usize,
    // Whether the kit's own image is used - Purpose: That image has a tag, not a digest
    pub uses_default_image: bool,
    // Whether every call turns caching off - Purpose: Such a step is never reused
    pub caching_disabled: bool,
}

// Define a function that finds component functions - Purpose: Read decorators without importing
pub fn python_reader_components(module: &PythonModule) -> Vec<ComponentInfo> {
    // Walk the whole file for calls - Purpose: Find caching options
    let events = python_reader_events(module, None);
    // Keep the walker tables for decorators - Purpose: Constants such as an image name
    let mut walker = Walker { line_starts: &module.line_starts, aliases: BTreeMap::new(), variables: BTreeMap::new(), producers: BTreeMap::new(), opened: BTreeMap::new(), events: Vec::new() };
    // Collect the components - Purpose: The result
    let mut found = Vec::new();
    // Visit top level statements - Purpose: Components are module functions
    for statement in &module.suite {
        // Follow imports and constants - Purpose: Resolve names
        if !matches!(statement, Stmt::FunctionDef(_)) { if matches!(statement, Stmt::Import(_) | Stmt::ImportFrom(_) | Stmt::Assign(_)) { walker.python_reader_statement(statement); } continue; }
        // Take the function - Purpose: Checked above
        let Stmt::FunctionDef(function) = statement else { continue };
        // Find the component decorator - Purpose: With or without arguments
        let decorator = function.decorator_list.iter().find(|d| { let target = match d { Expr::Call(c) => c.func.as_ref(), other => other }; walker.python_reader_name(target).is_some_and(|n| n.rsplit('.').next() == Some("component")) });
        // Skip other functions - Purpose: Not a step
        let Some(decorator) = decorator else { continue };
        // Start the component - Purpose: Empty declarations
        let mut info = ComponentInfo { function_name: function.name.to_string(), parameter_names: BTreeSet::new(), artifact_names: BTreeSet::new(), base_image: None, packages: Vec::new(), decorator_line: walker.python_reader_line(decorator), uses_default_image: false, caching_disabled: false };
        // Name the decorator - Purpose: Only the Kubeflow kit's default is known
        let decorator_name = walker.python_reader_name(match decorator { Expr::Call(c) => c.func.as_ref(), other => other }).unwrap_or_default();
        // The default applies when no image is named - Purpose: Unpacked settings may name one
        info.uses_default_image = decorator_name.starts_with("kfp.") && !matches!(decorator, Expr::Call(c) if c.keywords.iter().any(|k| k.arg.as_deref().is_none_or(|a| a == "base_image" || a == "target_image")));
        // Read the decorator arguments - Purpose: Image and packages
        if let Expr::Call(call) = decorator { for keyword in &call.keywords { match keyword.arg.as_deref() { Some("base_image") => if let CodeValue::Text(t) = walker.python_reader_value(&keyword.value, 0) { info.base_image = Some(t) }, Some("packages_to_install") => if let Expr::List(list) = &keyword.value { info.packages = list.elts.iter().filter_map(|e| match walker.python_reader_value(e, 0) { CodeValue::Text(t) => Some(t), _ => None }).collect() }, _ => {} } } }
        // Read the parameters - Purpose: Annotations say which are artifacts
        for argument in function.args.posonlyargs.iter().chain(&function.args.args).chain(&function.args.kwonlyargs) {
            // Name the annotation - Purpose: Input, Output or a plain type
            let annotation = argument.def.annotation.as_deref().and_then(|a| walker.python_reader_name(match a { Expr::Subscript(s) => &s.value, Expr::Call(c) => &c.func, other => other })).unwrap_or_default();
            // Sort by kind - Purpose: Outputs are not inputs
            match annotation.rsplit('.').next() { Some("Input" | "InputPath") => { info.artifact_names.insert(argument.def.arg.to_string()); } Some("Output" | "OutputPath") => {} _ => { info.parameter_names.insert(argument.def.arg.to_string()); } }
        }
        // Count calls of the component - Purpose: Every task
        let calls = events.iter().filter(|e| matches!(e, CodeEvent::Call(c) if c.full_name == info.function_name)).count();
        // Count caching switched off - Purpose: set_caching_options(False)
        let off = events.iter().filter(|e| matches!(e, CodeEvent::Call(c) if c.full_name.ends_with(".set_caching_options") && c.receiver_producer == info.function_name && c.arguments.iter().chain(c.keywords.iter().map(|k| &k.1)).any(|v| *v == CodeValue::Literal("Bool(false)".into())))).count();
        // Decide - Purpose: Disabled only when every call is off
        info.caching_disabled = calls > 0 && off >= calls;
        // Keep the component - Purpose: Done
        found.push(info);
    }
    // Return the components - Purpose: Done
    found
}
