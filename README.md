# cargo-quality

[![CI](https://github.com/RAprogramm/cargo-quality/actions/workflows/ci.yml/badge.svg)](https://github.com/RAprogramm/cargo-quality/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/RAprogramm/cargo-quality)](https://github.com/RAprogramm/cargo-quality/releases/latest)
[![Crates.io](https://img.shields.io/crates/v/cargo-quality.svg)](https://crates.io/crates/cargo-quality)
[![docs.rs](https://img.shields.io/docsrs/cargo-quality)](https://docs.rs/cargo-quality)
[![codecov](https://codecov.io/gh/RAprogramm/cargo-quality/graph/badge.svg)](https://codecov.io/gh/RAprogramm/cargo-quality)
[![Hits-of-Code](https://hitsofcode.com/github/RAprogramm/cargo-quality?branch=main&exclude=Cargo.lock,.gitignore,CHANGELOG.md)](https://hitsofcode.com/github/RAprogramm/cargo-quality/view?branch=main&exclude=Cargo.lock,.gitignore,CHANGELOG.md)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](https://github.com/RAprogramm/cargo-quality/blob/main/LICENSES/MIT.txt)
[![REUSE](https://api.reuse.software/badge/github.com/RAprogramm/cargo-quality)](https://api.reuse.software/info/github.com/RAprogramm/cargo-quality)

Professional Rust code quality analysis tool with hardcoded standards.

## Table of Contents

- [Overview](#overview)
- [Philosophy & Standards](#philosophy--standards)
- [Features](#features)
- [Installation](#installation)
- [Requirements](#requirements)
- [Usage](#usage)
- [Commands](#commands)
- [Analyzers](#analyzers)
- [Available Analyzers](#available-analyzers)
- [Workflow](#workflow)
- [GitHub Action](#github-action)
  - [Action Inputs](#action-inputs)
  - [Action Outputs](#action-outputs)
  - [PR Comment](#pr-comment)
  - [Advanced Usage](#advanced-usage)
  - [Versioning](#versioning)
- [CI/CD Integration (Manual)](#cicd-integration-manual)
- [Benefits](#benefits)
- [Architecture](#architecture)
- [Development](#development)
- [Coverage](#coverage)
- [Contributing](#contributing)
- [License](#license)
- [Project Information](#project-information)

## Overview

<!-- cargo-rdme start -->

Professional Rust code quality analysis with hardcoded standards.

`cargo-quality` is a zero-configuration code quality tool that enforces
consistent standards across Rust projects. All rules are embedded in the
binary, ensuring uniform analysis across your entire codebase.
### Modules

This library provides:

- **`analyzer`** - Core trait and types for building analyzers
- **`analyzers`** - Built-in analyzers for common code quality issues
- **`formatter`** - Code formatting with hardcoded standards
- **`differ`** - Diff generation and visualization
- **`report`** - Analysis report generation
- **`error`** - Error types for quality operations
- **`splitter`** - Automatic splitting of large Rust files into submodules
- **`pure_code`** - Pure code line counting (excludes tests, docs,
  imports, blanks)

### Quick Start

Analyze code for path imports that should be extracted:

```rust
use cargo_quality::{analyzer::Analyzer, analyzers::PathImportAnalyzer};

let analyzer = PathImportAnalyzer::new();
let code = r#"
    fn main() {
        let content = std::fs::read_to_string("file.txt");
    }
"#;
let ast = syn::parse_file(code).unwrap();
let result = analyzer.analyze(&ast, code).unwrap();

assert!(!result.issues.is_empty());
assert!(result.issues[0].diagnostic.message.contains("Use import"));
```

### Available Analyzers

| Analyzer | Description |
|----------|-------------|
| `PathImportAnalyzer` | Detects `std::fs::read` paths that should use `use` |
| `FormatArgsAnalyzer` | Finds `println!("{}", x)` that should use `{x}` |
| `EmptyLinesAnalyzer` | Finds empty lines in function bodies |
| `InlineCommentsAnalyzer` | Finds `//` comments that should be `///` |


### Running All Analyzers

Use `analyzers::default_analyzers()` to get all built-in analyzers:

```rust
use cargo_quality::{analyzer::Analyzer, analyzers::default_analyzers};

let code = r#"
    fn main() {
        let x = std::fs::read("file");
    }
"#;
let ast = syn::parse_file(code).unwrap();

for analyzer in default_analyzers() {
    let result = analyzer.analyze(&ast, code).unwrap();
    println!("[{}] {} issues", analyzer.name(), result.issues.len());
}
```

### Custom Analyzers

Implement the `analyzer::Analyzer` trait to create custom analyzers:

```rust
use cargo_quality::analyzer::{AnalysisResult, Analyzer};
use masterror::AppResult;
use syn::File;

struct MyAnalyzer;

impl Analyzer for MyAnalyzer {
    fn name(&self) -> &'static str {
        "my_analyzer"
    }

    fn analyze(&self, _ast: &File, _content: &str) -> AppResult<AnalysisResult> {
        Ok(AnalysisResult::default())
    }
}
```

### Feature Flags

This crate has no optional features. All functionality is enabled by
default.

### Standards

This tool enforces standards from [RustManifest](https://github.com/RAprogramm/RustManifest):

- No inline `::` paths in code (use `use` statements)
- Named format arguments for readability
- No empty lines inside function bodies
- Doc comments only (no inline `//` comments)

<!-- cargo-rdme end -->

<img width="1483" height="907" alt="image" src="https://github.com/user-attachments/assets/74a2449e-7231-468d-a660-28d2fedd1c5d" />

<div align="right"><a href="#table-of-contents">Back to top</a></div>

## Philosophy & Standards

This tool is built on principles defined in [RustManifest](https://github.com/RAprogramm/RustManifest) - a comprehensive Rust engineering standards template.

### Why cargo-quality exists

Modern Rust development lacks a unified, zero-configuration quality tool that:

1. **Eliminates Configuration Sprawl** - Projects accumulate `.rustfmt.toml`, `.clippy.toml`, and custom scripts, each requiring maintenance and synchronization across repositories.

2. **Enforces Team Standards** - Without a central tool, each developer interprets "good code" differently, leading to inconsistent code reviews and merge conflicts.

3. **Provides Instant Feedback** - Developers need immediate, actionable feedback on code quality without waiting for CI pipelines or manual reviews.

4. **Bridges the Gap** - While `rustfmt` handles formatting and `clippy` catches bugs, neither enforces higher-level architectural patterns like import organization or argument naming conventions.

### The Solution

cargo-quality embeds battle-tested standards from RustManifest directly into its binary:

- **Single Source of Truth** - All rules versioned with the tool, not scattered across repositories
- **Zero Configuration** - Install once, use everywhere with identical behavior
- **Automated Enforcement** - From local development to CI/CD, same checks, same results
- **Actionable Fixes** - Not just detection, but automatic corrections with preview capabilities

This tool serves teams that value consistency, automation, and professional engineering practices over ad-hoc configurations.

### RustManifest Integration

[RustManifest](https://github.com/RAprogramm/RustManifest) defines:
- Code formatting standards (line width, brace style, import organization)
- Naming conventions (snake_case, PascalCase, SCREAMING_SNAKE_CASE)
- Error handling patterns (Result types, no panics outside tests)
- Documentation practices (/// docblocks, no inline comments)
- Git workflow (issue-linked branches, structured commits)
- Testing requirements (unit, integration, doctests)

cargo-quality implements these standards as enforceable rules, making RustManifest principles executable and verifiable across your entire codebase.

<div align="right"><a href="#table-of-contents">Back to top</a></div>

## Features

- **Hardcoded Quality Standards** - Single source of truth for code quality
- **Zero Configuration** - No .rustfmt.toml or config files needed
- **Code Analysis** - Detect common code quality issues
- **Automatic Fixes** - Apply fixes automatically with dry-run support
- **Selective Execution** - Run specific analyzers with `--analyzer` flag
- **Dual Output Modes** - Compact (grouped) and verbose (detailed) output
- **Format Integration** - Use cargo +nightly fmt with project standards
- **Beautiful CLI** - Colored output with helpful examples
- **CI/CD Ready** - Perfect for automated workflows

<div align="right"><a href="#table-of-contents">Back to top</a></div>

## Installation

Install from crates.io:

```bash
cargo install cargo-quality

# Setup shell completions (recommended)
cargo qual setup
```

Install from source:

```bash
git clone https://github.com/RAprogramm/cargo-quality
cd cargo-quality
cargo install --path .

# Setup shell completions (recommended)
cargo qual setup
```

### Shell Completions

After installation, set up tab completions:

```bash
# Automatic setup (recommended - detects your shell)
cargo qual setup

# Manual setup for specific shell
cargo qual completions fish > ~/.config/fish/completions/cargo.fish
cargo qual completions bash > ~/.local/share/bash-completion/completions/cargo-quality
cargo qual completions zsh > ~/.local/share/zsh/site-functions/_cargo-quality
cargo qual completions nushell > ~/.config/nushell/completions/cargo-qual.nu
cargo qual completions elvish > ~/.config/elvish/lib/cargo-qual.elv
cargo qual completions power-shell > "$PROFILE_DIR/cargo-qual.ps1"
```

**Note:** Completions will be available in new shell sessions. To use immediately, restart your shell or source the completion file.

**Nushell:** after generating the completion file, register it in your config (`nu -c '$env.config-path'`):

```nu
use ~/.config/nushell/completions/cargo-qual.nu
```

**Elvish:** add `source ~/.config/elvish/lib/cargo-qual.elv` to your `rc.elv`.

**PowerShell:** dot-source the generated file in your `$PROFILE`: `. $PROFILE_DIR/cargo-qual.ps1`.

<div align="right"><a href="#table-of-contents">Back to top</a></div>

## Requirements

- Rust 1.100 or higher
- cargo +nightly (for fmt command)

<div align="right"><a href="#table-of-contents">Back to top</a></div>

## Usage

### Quick Start

```bash
# Check code quality (compact output by default)
cargo qual check src/

# Check with detailed output
cargo qual check --verbose src/

# Check specific analyzer only
cargo qual check -a inline_comments

# Preview fixes
cargo qual fix --dry-run

# Apply fixes from specific analyzer
cargo qual fix -a path_import

# Format with hardcoded standards
cargo qual fmt

# Display help
cargo qual help
```

<div align="right"><a href="#table-of-contents">Back to top</a></div>

## Commands

### check

Analyze code quality without modifying files.

```bash
cargo qual check [PATH] [--verbose] [--analyzer <NAME>] [--color]
```

Options:
- `--verbose, -v` - Show detailed output for all files (every issue separately)
- `--analyzer, -a <NAME>` - Run specific analyzer only
- `--color, -c` - Enable colored output with syntax highlighting

**Output Modes:**

**Grouped Mode (Default)** - Groups identical messages together with grid layout:
```
[empty_lines] - 42 issues          [format_args] - 7 issues
────────────────────────────       ────────────────────────────
Empty line in function body...     Use named format arguments...

src/report.rs → Lines:             src/report.rs → Lines: 167
74, 78, 83, 91, 93, 98...         src/differ/display.rs → Lines:
src/main.rs → Lines:               106, 116, 171, 183
49, 88, 102, 105, 113...

════════════════════════════       ════════════════════════════
```

Features:
- **Responsive grid layout** - Automatically arranges analyzers in columns based on terminal width
- **Beautiful separators** - Clear visual boundaries between analyzer blocks
- **Smart grouping** - Identical issues grouped across all files
- **File-by-file breakdown** - Shows which files have each issue

When no issues are found, the summary mode is printed instead:
```
Total issues: 0
Fixable: 0
```

**Verbose Mode (--verbose flag)** - Shows every issue separately with full details:
```
Quality report for: src/report.rs
====================================

[empty_lines]
  74:1 - Empty line in function body indicates untamed complexity
    Fix:
  78:1 - Empty line in function body indicates untamed complexity
    Fix:
  ...

Total issues: 1
Fixable: 0
```

**Colored Output (--color flag)** - Syntax highlighting for better readability:
- Analyzer names: yellow + bold
- Issue counts: cyan
- File paths: blue
- Line numbers: magenta
- Summary: green + bold

**Selective Execution** - Run specific analyzers:
```bash
# Run only inline comments analyzer
cargo qual check -a inline_comments

# Run only path import analyzer
cargo qual check -a path_import
```

Examples:
```bash
# Check with compact output (default)
cargo qual check src/

# Check with detailed output
cargo qual check --verbose .

# Check with colored output
cargo qual check --color src/

# Check only inline comments
cargo qual check -a inline_comments
```

### fix

Apply automatic quality fixes to your code.

```bash
cargo qual fix [PATH] [--dry-run] [--analyzer <NAME>]
```

Options:
- `--dry-run, -d` - Preview changes without modifying files
- `--analyzer, -a <NAME>` - Apply fixes from specific analyzer only

Examples:
```bash
# Preview all fixes
cargo qual fix --dry-run

# Apply all fixes
cargo qual fix src/

# Apply only path import fixes
cargo qual fix -a path_import
```

### fmt

Format code using nightly rustfmt with hardcoded project standards.

```bash
cargo qual fmt [PATH]
```

`PATH` may point to a single Rust file or to a directory; only Rust sources
under that path are formatted. The command uses the nightly toolchain because
several of the settings below are unstable rustfmt options.

This command uses the following hardcoded configuration:
- `max_width = 99`
- `trailing_comma = "Never"`
- `brace_style = "SameLineWhere"`
- `imports_granularity = "Crate"`
- `group_imports = "StdExternalCrate"`
- `struct_field_align_threshold = 20`
- `wrap_comments = true`
- `format_code_in_doc_comments = true`
- `reorder_imports = true`
- `unstable_features = true`

The configuration is passed via command-line arguments and does not create or modify any .rustfmt.toml files.

Examples:
```bash
# Format the whole project
cargo qual fmt

# Format only one directory
cargo qual fmt src/

# Format a single file
cargo qual fmt src/main.rs
```

### format

Format code according to quality analyzer rules.

```bash
cargo qual format [PATH]
```

Examples:
```bash
cargo qual format .
```

### diff

Visualize proposed changes before applying fixes.

```bash
cargo qual diff [PATH] [--summary] [--interactive] [--analyzer <NAME>] [--color]
```

Options:
- `--summary, -s` - Show brief summary of changes per file
- `--interactive, -i` - Interactive mode to select which fixes to apply
- `--analyzer, -a <NAME>` - Show diff for specific analyzer only
- `--color, -c` - Enable colored output with syntax highlighting

Display modes:
- **Full** (default) - Shows complete diff with old/new code side-by-side
- **Summary** - Brief overview of changes grouped by analyzer
- **Interactive** - Review and approve each fix individually

Examples:
```bash
# Full diff view
cargo qual diff src/

# Summary view
cargo qual diff --summary

# Interactive mode
cargo qual diff --interactive

# Show only path import changes
cargo qual diff -a path_import

# Colored output
cargo qual diff --color --summary
```

Output format:
```
Line 529
-    std::fs::write(buffer, data);
+    use std::fs::write;
+    write(buffer, data);
```

### help

Display detailed help with examples and usage patterns.

```bash
cargo qual help
```

### split

Split large Rust files into well-organized submodules using AST-based analysis.

```bash
cargo qual split [PATH] [--dry-run] [--recursive] [--max-lines <N>] [--pure-lines]
```

Options:
- `--dry-run, -d` - Show what would be split without writing files
- `--recursive, -r` - Recursively split all large files in directory
- `--max-lines <N>` - Maximum lines per module file (default: 1000)
- `--max-impl-lines <N>` - Maximum lines per impl block before splitting (default: 500)
- `--strategy <STRATEGY>` - Clustering strategy: `one-per-file`, `type-centric`, `call-graph`, `hybrid` (default: `hybrid`)
- `--snake-case` - Use snake_case for module names; pass `--snake-case=false` to disable
- `--verify` - Run cargo check after split; pass `--verify=false` to disable
- `--pure-lines` - Count pure code lines instead of total lines; pass `--pure-lines=true` to enable
- `--config <PATH>` - Configuration file path; CLI flags override it only when explicitly passed

Defaults come from `SplitConfig`: 1000 lines, 500 impl lines, `hybrid` strategy,
snake_case and verification enabled, pure-line counting disabled.

A configuration file is a TOML document with the same keys:

```toml
# split.toml
max_lines = 500
max_impl_lines = 250
strategy = "hybrid"
snake_case = true
verify = true
dry_run = false
use_pure_lines = false
```

```bash
cargo qual split src/ --recursive --config split.toml
```

Command-line flags always win over the configuration file, and settings that
are not passed on the command line keep the value from the file.

Examples:
```bash
# Preview every oversized file and the exact modules that would be created
cargo qual split src/ --recursive --dry-run --max-lines 500

# Dry run on a single file
cargo qual split src/large_module.rs --dry-run

# Actually split a file
cargo qual split src/large_module.rs

# Recursively split all large files with pure lines threshold
cargo qual split src/ --recursive --pure-lines --max-lines 500

# Use custom strategy and disable verification
cargo qual split src/lib.rs --strategy call-graph --max-lines 300 --verify=false
```

**Preflight report:**

A recursive dry run scans every Rust file, selects files above the threshold,
and reports the resulting module layout without writing anything:

```text
Dry run: no files will be written
Scanned Rust files: 45 in src/
Split threshold: more than 500 total lines
Files requiring a split: 8

src/main.rs: 1180 lines -> 3 modules
  parent after split: 303 lines
  src/functions_0_0.rs: 501 lines, 10 items
  ...

Summary: 8 files, 33 planned modules
```

The preview uses the same thresholds, clustering strategy, and plan builder as
the actual split, so the candidate list and module layout match the files that
would be modified. Reported sizes are measured on rendered contents before
rustfmt runs and may differ slightly from the final files.

**What it does:**
1. Parses the source file with `syn` (AST, not LSP)
2. Classifies top-level items (keep `use`, `mod`, macros; move types, functions, impls)
3. Builds dependency graph (type use, call graph)
4. Clusters items intelligently (type-centric + call-graph for large impls)
5. Widens visibility: `private` → `pub(crate)` for moved items
6. Rewrites paths: `super::` → `super::super::`, `self::` → `super::`
7. Adds re-exports in parent module to preserve public API
8. Runs `cargo check` verification with automatic rollback on failure

### lines

Count pure code lines excluding tests, documentation, imports, module declarations, and blank lines.

```bash
cargo qual lines [PATH] [--include-tests] [--include-docs] [--include-imports] [--include-mods] [--include-blanks] [--min-lines <N>] [--sort <path|total|pure>] [--format <text|json>]
```

Options:
- `--include-tests` - Include test lines in count
- `--include-docs` - Include documentation comment lines
- `--include-imports` - Include import statement lines
- `--include-mods` - Include module declaration lines
- `--include-blanks` - Include blank lines
- `--min-lines <N>` - Show only files with at least N total lines
- `--sort <path|total|pure>` - Sort by path, total lines, or pure lines (default: path)
- `--format <text|json>` - Output format (default: text)

Examples:
```bash
# Count pure code lines (default exclusions)
cargo qual lines src/analyzers/inline_comments.rs
# → 955 total, 364 pure (38.1%), tests=345, docs=198, imports=18, mods=0, blanks=30

# List only large files, largest first
cargo qual lines src/ --min-lines 500 --sort total

# Include everything (total lines)
cargo qual lines src/ --include-tests --include-docs --include-imports --include-mods --include-blanks

# JSON output for CI integration
cargo qual lines src/ --format json
```

**Use case for split thresholds:**
```bash
# Check pure lines before splitting
cargo qual lines src/main.rs
# src/main.rs: 1213 total, 686 pure (55.7%)

# Then split using pure lines threshold
cargo qual split src/main.rs --pure-lines --max-lines 500
```

<div align="right"><a href="#table-of-contents">Back to top</a></div>

## Analyzers

### Path Import Analyzer

Detects direct module path usage that should be moved to import statements.

Bad:
```rust
let content = std::fs::read_to_string("file.txt");
```

Good:
```rust
use std::fs::read_to_string;
let content = read_to_string("file.txt");
```

The analyzer correctly distinguishes between:
- Free functions from modules (should be imported)
- Associated functions on types (should NOT be imported, e.g., `Vec::new`)
- Enum variants (should NOT be imported, e.g., `Option::Some`)
- Associated constants (should NOT be imported, e.g., `u32::MAX`)

### Format Args Analyzer

Detects positional arguments in format macros and suggests named arguments.

Bad:
```rust
println!("Hello {}, you are {}", name, age);
```

Good:
```rust
println!("Hello {name}, you are {age}");
```

### Empty Lines Analyzer

Detects empty lines inside function and method bodies that indicate untamed complexity. Based on principles from [Empty Line Code Smell](https://www.yegor256.com/2014/11/03/empty-line-code-smell.html).

Bad:
```rust
fn process() {
    let x = read();

    let y = transform(x);

    write(y);
}
```

Good:
```rust
fn process() {
    let x = read();
    let y = transform(x);
    write(y);
}
```

When running `cargo qual diff`, empty lines are shown as a summary note:
```
Note: 3 empty lines will be removed from lines: 3, 5, 11
```

### Inline Comments Analyzer

Detects inline comments (`//`) inside function and method bodies. According to professional documentation standards, all explanations should be in doc comments (`///`), specifically in the `# Notes` section with code context.

Bad:
```rust
fn calculate(x: i32, y: i32) -> i32 {
    // Add the numbers
    let sum = x + y;
    // Multiply by 2
    let result = sum * 2;
    // Return final result
    result
}
```

Good:
```rust
/// Calculate something
///
/// # Notes
///
/// - Add the numbers - `let sum = x + y;`
/// - Multiply by 2 - `let result = sum * 2;`
/// - Return final result - `result`
fn calculate(x: i32, y: i32) -> i32 {
    let sum = x + y;
    let result = sum * 2;
    result
}
```

**Important:** This analyzer only detects issues and provides suggestions. It does not apply automatic fixes (`Fix::None`). Use `cargo qual check -a inline_comments` to see all inline comments that should be moved to doc blocks.

When running `cargo qual check -a inline_comments`, the output shows:
```
[inline_comments] - 3 issues
  Inline comment found: "Add the numbers"
Move to doc block # Notes section:
/// - Add the numbers - `let sum = x + y;`
  → Lines: 2

  Inline comment found: "Multiply by 2"
Move to doc block # Notes section:
/// - Multiply by 2 - `let result = sum * 2;`
  → Lines: 4
```

<div align="right"><a href="#table-of-contents">Back to top</a></div>

## Available Analyzers

Run specific analyzers using the `--analyzer` or `-a` flag:

- `path_import` - Path Import Analyzer
- `format_args` - Format Args Analyzer
- `empty_lines` - Empty Lines Analyzer
- `inline_comments` - Inline Comments Analyzer

Example:
```bash
# Check only inline comments
cargo qual check -a inline_comments

# Fix only path imports
cargo qual fix -a path_import

# Show diff only for empty lines
cargo qual diff -a empty_lines
```

<div align="right"><a href="#table-of-contents">Back to top</a></div>

## Workflow

Typical development workflow:

1. Check your code:
```bash
cargo qual check src/
```

2. Preview fixes:
```bash
cargo qual fix --dry-run
```

3. Apply fixes:
```bash
cargo qual fix
```

4. Format code:
```bash
cargo qual fmt
```

<div align="right"><a href="#table-of-contents">Back to top</a></div>

## GitHub Action

Use cargo-quality directly in your CI/CD pipelines:

```yaml
name: Quality Check

on: [pull_request]

jobs:
  quality:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4

      - name: Run cargo-quality
        uses: RAprogramm/cargo-quality@v0
        with:
          path: 'src/'
          fail_on_issues: 'true'
          post_comment: 'true'
```

### Action Inputs

| Input | Description | Default |
|-------|-------------|---------|
| `path` | Path to analyze | `src/` |
| `analyzer` | Specific analyzer to run | (all) |
| `fail_on_issues` | Fail if issues found | `true` |
| `post_comment` | Post results as PR comment | `false` |
| `update_comment` | Update existing comment | `true` |

### Action Outputs

| Output | Description |
|--------|-------------|
| `total_issues` | Total number of issues found |
| `path_import_issues` | Issues from path_import analyzer |
| `format_args_issues` | Issues from format_args analyzer |
| `empty_lines_issues` | Issues from empty_lines analyzer |
| `inline_comments_issues` | Issues from inline_comments analyzer |
| `has_issues` | Whether any issues were found |

### PR Comment

When `post_comment: 'true'` is set, the action posts a detailed report to your PR:

```
## cargo-quality report

> ⚠️ **5 issue(s) found** - Please review the details below

| Analyzer | Issues | Distribution |
|:---------|-------:|:-------------|
| `path_import` | 3 | `██████░░░░` |
| `format_args` | 2 | `████░░░░░░` |
| `empty_lines` | 0 | `░░░░░░░░░░` |
| `inline_comments` | 0 | `░░░░░░░░░░` |
| **Total** | **5** | |

📎 Commit abc1234 | 🚀 CI Run | 📖 Documentation
```

Features:
- Progress bars for visual distribution
- Links to commit, CI run, and documentation
- Collapsible detailed output
- Collapsible analyzer descriptions
- Auto-updates existing comment on new pushes

### Advanced Usage

Run specific analyzer only:

```yaml
- uses: RAprogramm/cargo-quality@v0
  with:
    analyzer: 'path_import'
    fail_on_issues: 'false'
```

Use outputs in subsequent steps:

```yaml
- uses: RAprogramm/cargo-quality@v0
  id: quality

- name: Check results
  if: steps.quality.outputs.has_issues == 'true'
  run: echo "Found ${{ steps.quality.outputs.total_issues }} issues"
```

### Versioning

| Tag | Description |
|-----|-------------|
| `@v0` | Latest 0.x.x release (recommended) |
| `@v0.1.0` | Specific version |
| `@v1` | Latest 1.x.x release (when available) |

<div align="right"><a href="#table-of-contents">Back to top</a></div>

## CI/CD Integration (Manual)

If you prefer manual installation:

```yaml
name: Quality Check

on: [push, pull_request]

jobs:
  quality:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-toolchain@stable
      - uses: dtolnay/rust-toolchain@nightly

      - name: Install cargo-quality
        run: cargo install cargo-quality

      - name: Check code quality
        run: cargo qual check

      - name: Format check
        run: cargo qual fmt
```

`cargo qual check` exits with code `1` when any issues are found and `0`
otherwise, so the step above fails the job on quality issues without extra
scripting.

<div align="right"><a href="#table-of-contents">Back to top</a></div>

## Benefits

- **Consistency** - Same standards across all projects
- **No Configuration Duplication** - Install once, use everywhere
- **Zero File I/O** - Fast execution with command-line arguments
- **Version Controlled Standards** - Update standards by updating the tool
- **Team Alignment** - Everyone uses the same quality rules

<div align="right"><a href="#table-of-contents">Back to top</a></div>

## Architecture

- **Modular Design** - Clean separation of concerns
- **Analyzer Trait** - Easy to add new analyzers
- **Zero-Cost Abstractions** - Efficient implementation
- **Comprehensive Testing** - 105 tests with 86.52% coverage
- **Performance Benchmarks** - Blazing fast (format_args: 160ns, path_import: 857ns)
- **Professional Error Handling** - Using masterror for consistency

<div align="right"><a href="#table-of-contents">Back to top</a></div>

## Development

Build from source:

```bash
cargo build --release
```

Run tests:

```bash
cargo test
```

Run benchmarks:

```bash
cargo bench
```

Check license compliance:

```bash
reuse lint
```

The Overview section of this README is generated from the crate-level docs in
`src/lib.rs` with [`cargo-rdme`](https://github.com/orium/cargo-rdme). After
changing those docs, regenerate it (CI verifies it stays in sync):

```bash
cargo rdme --intralinks-strip-links
```

<div align="right"><a href="#table-of-contents">Back to top</a></div>

## Coverage

<details>
<summary>Coverage Graphs</summary>

### Sunburst

The inner-most circle is the entire project, moving away from the center are folders then, finally, a single file. The size and color of each slice is representing the number of statements and the coverage, respectively.

![Sunburst](https://codecov.io/gh/RAprogramm/cargo-quality/graphs/sunburst.svg?token=pCBAlZR7Bm)

### Grid

Each block represents a single file in the project. The size and color of each block is represented by the number of statements and the coverage, respectively.

![Grid](https://codecov.io/gh/RAprogramm/cargo-quality/graphs/tree.svg?token=pCBAlZR7Bm)

### Icicle

The top section represents the entire project. Proceeding with folders and finally individual files. The size and color of each slice is representing the number of statements and the coverage, respectively.

![Icicle](https://codecov.io/gh/RAprogramm/cargo-quality/graphs/icicle.svg?token=pCBAlZR7Bm)

</details>

<div align="right"><a href="#table-of-contents">Back to top</a></div>

## Contributing

Contributions are welcome. Please ensure:

- All tests pass
- Code follows project quality standards
- Documentation is updated
- SPDX license headers are present

<div align="right"><a href="#table-of-contents">Back to top</a></div>

## License

This project is licensed under the MIT License. See the LICENSE file for details.

SPDX-License-Identifier: MIT

<div align="right"><a href="#table-of-contents">Back to top</a></div>

## Project Information

- **Author**: RAprogramm
- **Repository**: https://github.com/RAprogramm/cargo-quality
- **Documentation**: https://docs.rs/cargo-quality
- **Standards**: [RustManifest](https://github.com/RAprogramm/RustManifest)
- **License**: MIT

<div align="right"><a href="#table-of-contents">Back to top</a></div>
