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
    println!("Impl facades: {}", plan.impl_facades.len());
    for f in &plan.impl_facades {
        println!("Facade: self_type={}, span=({:?}), methods={:?}", f.self_type, f.span, f.methods);
    }
}
