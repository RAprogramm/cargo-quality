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
    println!("Parent contents (first 3000 chars):");
    println!("{}", &plan.parent_contents[..3000.min(plan.parent_contents.len())]);
}
