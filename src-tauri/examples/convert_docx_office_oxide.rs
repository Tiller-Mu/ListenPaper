use std::{env, fs, path::PathBuf};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = env::args().collect::<Vec<_>>();
    if args.len() != 3 {
        eprintln!("usage: convert_docx_office_oxide <input.docx> <output.md>");
        std::process::exit(2);
    }

    let input = PathBuf::from(&args[1]);
    let output = PathBuf::from(&args[2]);
    if let Some(parent) = output.parent() {
        fs::create_dir_all(parent)?;
    }

    let document = office_oxide::Document::open(&input)?;
    fs::write(output, document.to_markdown())?;
    Ok(())
}
