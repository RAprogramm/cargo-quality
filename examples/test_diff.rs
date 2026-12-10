use std::path::Path;
use cargo_quality::splitter::{SplitConfig, dry_run, render::diff_plan};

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
    let diff = diff_plan(&plan, &config);
    println!("{}", diff);
}
