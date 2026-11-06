use std::path::{Path, PathBuf};

pub fn format_file_size(bytes: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = KB * 1024;
    const GB: u64 = MB * 1024;

    if bytes >= GB {
        format!("{:.2} GB", bytes as f64 / GB as f64)
    } else if bytes >= MB {
        format!("{:.2} MB", bytes as f64 / MB as f64)
    } else if bytes >= KB {
        format!("{:.1} KB", bytes as f64 / KB as f64)
    } else {
        format!("{bytes} B")
    }
}

/// Computes the destination path for cleaned files according to the naming pattern.
/// Default pattern: "Image.png" -> "Image_clean.png"
pub fn get_cleaned_output_path(
    original_path: &Path,
    custom_dir: Option<&Path>,
    overwrite: bool,
) -> PathBuf {
    if overwrite {
        return original_path.to_path_buf();
    }

    let parent = match custom_dir {
        Some(dir) => dir.to_path_buf(),
        None => original_path.parent().unwrap_or_else(|| Path::new(".")).to_path_buf(),
    };

    let stem = original_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("image");

    let ext = original_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("png");

    let new_filename = format!("{stem}_clean.{ext}");
    parent.join(new_filename)
}

