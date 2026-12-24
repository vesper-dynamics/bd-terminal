//! Minimal standalone use of bd-terminal.
fn main() {
    // Geometry inspection never enters raw mode.
    println!("{} x {}", bd_terminal::cols(), bd_terminal::rows());
}
