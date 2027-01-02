//! Minimal standalone use of bd-terminal.
fn main() {
    // Geometry inspection never enters raw mode.
    let (columns, rows) = bd_terminal::size();
    println!("{columns} x {rows}");
}
