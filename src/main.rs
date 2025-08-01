use clap::{ArgAction, Parser};
use walkdir::WalkDir;
use std::{fs, path::PathBuf, collections::HashMap};
use chrono::NaiveDateTime;
use log::{info, warn, error};
use exif::{Reader, Tag, In, Value};

#[derive(Parser)]
#[command(name = "img_renamer")]
#[command(version = "0.1")]
#[command(about = "Renames images based on EXIF date metadata", long_about = None)]
struct Cli {
    /// Directory to scan
    #[arg(short, long)]
    directory: String,

    /// Prefix to add to the filename
    #[arg(short, long, default_value = "")]
    prefix: String,

    /// Suffix to add to the filename
    #[arg(short, long, default_value = "")]
    suffix: String,

    /// Format for renaming (default: "%Y-%m-%d_%H-%M-%S")
    #[arg(short, long, default_value = "%Y-%m-%d_%H-%M-%S")]
    format: String,

    /// Perform a dry run (don't rename files)
    #[arg(long, action = ArgAction::SetTrue)]
    dry_run: bool,

    /// Verbose logging
    #[arg(short, long, action = ArgAction::Count)]
    verbose: u8,
}

fn main() {
    let cli = Cli::parse();

    // Set up logging
    let log_level = match cli.verbose {
        0 => "warn",
        1 => "info",
        _ => "debug",
    };
    std::env::set_var("RUST_LOG", log_level);
    env_logger::init();

    let path = PathBuf::from(&cli.directory);
    if !path.is_dir() {
        error!("Provided path is not a directory.");
        std::process::exit(1);
    }

    let mut existing_names: HashMap<String, usize> = HashMap::new();

    for entry in WalkDir::new(&path).into_iter().filter_map(Result::ok) {
        if !entry.file_type().is_file() {
            continue;
        }

        let ext = entry.path().extension().and_then(|s| s.to_str()).unwrap_or("").to_lowercase();
        if !["jpg", "jpeg", "png", "tiff", "heic", "webp"].contains(&ext.as_str()) {
            continue;
        }

        match fs::File::open(entry.path()) {
            Ok(file) => {
                let exifreader = Reader::new();
                match exifreader.read_from_container(&mut std::io::BufReader::new(&file)) {
                    Ok(exif) => {
                        let datetime_field = exif.get_field(Tag::DateTimeOriginal, In::PRIMARY)
                            .or_else(|| exif.get_field(Tag::DateTime, In::PRIMARY));

                        if let Some(field) = datetime_field {
                            // Extract raw EXIF date string from the Value::Ascii variant
                            let exif_str_opt = match &field.value {
                                Value::Ascii(vec) if !vec.is_empty() => {
                                    Some(String::from_utf8_lossy(&vec[0]).trim().to_string())
                                }
                                _ => None,
                            };

                            if let Some(exif_str) = exif_str_opt {
                                if let Ok(date) = parse_exif_datetime(&exif_str) {
                                    let formatted = date.format(&cli.format).to_string();
                                    let new_name = format!("{}{}{}", cli.prefix, formatted, cli.suffix);
                                    let ext = entry.path().extension().unwrap().to_string_lossy();

                                    let mut final_name = format!("{}.{}", new_name, ext);
                                    let mut count = 1;

                                    while existing_names.contains_key(&final_name) || entry.path().with_file_name(&final_name).exists() {
                                        final_name = format!("{}_{}.{}", new_name, count, ext);
                                        count += 1;
                                    }

                                    existing_names.insert(final_name.clone(), 1);

                                    let new_path = entry.path().with_file_name(&final_name);
                                    if cli.dry_run {
                                        info!("[dry-run] Rename: {:?} -> {:?}", entry.path(), new_path);
                                    } else {
                                        match fs::rename(entry.path(), &new_path) {
                                            Ok(_) => info!("Renamed: {:?} -> {:?}", entry.path(), new_path),
                                            Err(e) => warn!("Failed to rename {:?}: {}", entry.path(), e),
                                        }
                                    }
                                } else {
                                    warn!("Could not parse EXIF date from {:?}", entry.path());
                                }
                            } else {
                                warn!("Could not get EXIF date string from {:?}", entry.path());
                            }
                        } else {
                            warn!("No EXIF date for {:?}", entry.path());
                        }
                    }
                    Err(_) => {
                        warn!("No EXIF data for {:?}", entry.path());
                    }
                }
            }
            Err(e) => {
                warn!("Failed to open file {:?}: {}", entry.path(), e);
            }
        }
    }
}

fn parse_exif_datetime(s: &str) -> Result<NaiveDateTime, chrono::ParseError> {
    // EXIF date format: "YYYY:MM:DD HH:MM:SS"
    NaiveDateTime::parse_from_str(s.trim(), "%Y:%m:%d %H:%M:%S")
}
