//! Development CLI for the Lorcana engine.

fn main() {
    println!(
        "lorcana-cli {} (lorcana-core {})",
        env!("CARGO_PKG_VERSION"),
        lorcana_core::ENGINE_VERSION
    );
}
