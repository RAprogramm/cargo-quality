use std::path::Path;
use cargo_quality::splitter::{SplitConfig, dry_run};

fn main() {
    let path = Path::new("/home/ra/Projects/RATMA/ratma-modules/rust/ratma-tg-types/crates/codegen/src/types.rs");
    let config = SplitConfig {
        max_lines: 150,
        use_pure_lines: true,
        verify: false,
        format: false,
        ..Default::default()
    };
    let plan = dry_run(path, &config).unwrap();
    println!("Parent contents (first 2000 chars):");
    println!("{}", &plan.parent_contents[..2000.min(plan.parent_contents.len())]);
    println!("---");
    println!("Parent contents (last 2000 chars):");
    let len = plan.parent_contents.len();
    println!("{}", &plan.parent_contents[len.saturating_sub(2000)..]);
}
