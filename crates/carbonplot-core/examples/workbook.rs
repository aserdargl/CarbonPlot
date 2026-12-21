use carbonplot_core::workbook::WorkbookCore;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let book = WorkbookCore::new();
    println!(
        "Active sheet {}\n{}",
        book.active_sheet(),
        book.snapshot_json()?
    );
    Ok(())
}
