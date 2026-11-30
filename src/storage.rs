//! Local persistence: settings (default sender/client/logo, last number)
//! and invoice history, stored as JSON in the user's config directory.
//!
//! Set `INVOICE_BUILDER_DIR` to override the location.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};

use crate::model::{Cents, Invoice, Party};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub sender: Party,
    pub client: Party,
    /// Default logo (managed copy path).
    pub logo: Option<String>,
    /// Number of the last saved invoice, used to suggest the next one.
    pub last_number: Option<String>,
}

/// Lightweight row for the history list.
#[derive(Debug, Clone, PartialEq)]
pub struct InvoiceSummary {
    pub number: String,
    pub client_name: String,
    pub issue_date: String,
    pub total: Cents,
}

#[derive(Debug, Clone)]
pub struct Storage {
    root: PathBuf,
}

impl Storage {
    /// Uses `INVOICE_BUILDER_DIR` if set, otherwise the platform config dir.
    pub fn new() -> Result<Self> {
        let root = match std::env::var_os("INVOICE_BUILDER_DIR") {
            Some(dir) => PathBuf::from(dir),
            None => directories::ProjectDirs::from("com", "gleysonpc", "invoice-builder")
                .ok_or_else(|| anyhow!("could not determine the user config directory"))?
                .config_dir()
                .to_path_buf(),
        };
        Self::with_root(root)
    }

    pub fn with_root(root: PathBuf) -> Result<Self> {
        fs::create_dir_all(root.join("invoices"))
            .with_context(|| format!("creating {}", root.display()))?;
        fs::create_dir_all(root.join("logos"))?;
        Ok(Storage { root })
    }

    #[cfg(test)]
    pub fn root(&self) -> &Path {
        &self.root
    }

    fn settings_path(&self) -> PathBuf {
        self.root.join("settings.json")
    }

    fn invoice_path(&self, number: &str) -> PathBuf {
        self.root.join("invoices").join(format!("{}.json", sanitize(number)))
    }

    pub fn load_settings(&self) -> Settings {
        fs::read(self.settings_path())
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    pub fn save_settings(&self, settings: &Settings) -> Result<()> {
        write_json(&self.settings_path(), settings)
    }

    /// Copies a logo into the config directory (content-addressed) so it keeps
    /// working if the original file is moved or deleted. Returns the new path.
    pub fn import_logo(&self, source: &Path) -> Result<String> {
        let bytes = fs::read(source).with_context(|| format!("reading {}", source.display()))?;
        // Validate that it is a decodable raster image.
        let format = image::guess_format(&bytes).context("unsupported image format (use PNG or JPEG)")?;
        let ext = match format {
            image::ImageFormat::Png => "png",
            image::ImageFormat::Jpeg => "jpg",
            _ => return Err(anyhow!("unsupported image format (use PNG or JPEG)")),
        };
        image::load_from_memory(&bytes).context("could not decode the image")?;
        let dest = self.root.join("logos").join(format!("{:016x}.{ext}", fnv1a(&bytes)));
        if !dest.exists() {
            fs::write(&dest, &bytes)?;
        }
        Ok(dest.to_string_lossy().into_owned())
    }

    pub fn save_invoice(&self, invoice: &Invoice) -> Result<()> {
        if invoice.number.trim().is_empty() {
            return Err(anyhow!("invoice number is required"));
        }
        write_json(&self.invoice_path(&invoice.number), invoice)?;
        let mut settings = self.load_settings();
        settings.last_number = Some(invoice.number.clone());
        self.save_settings(&settings)
    }

    pub fn load_invoice(&self, number: &str) -> Result<Invoice> {
        let bytes = fs::read(self.invoice_path(number))?;
        Ok(serde_json::from_slice(&bytes)?)
    }

    pub fn delete_invoice(&self, number: &str) -> Result<()> {
        fs::remove_file(self.invoice_path(number))?;
        Ok(())
    }

    pub fn invoice_exists(&self, number: &str) -> bool {
        self.invoice_path(number).exists()
    }

    /// Saved invoices, newest first.
    pub fn list_invoices(&self) -> Vec<InvoiceSummary> {
        let Ok(entries) = fs::read_dir(self.root.join("invoices")) else {
            return Vec::new();
        };
        let mut list: Vec<InvoiceSummary> = entries
            .filter_map(|e| e.ok())
            .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
            .filter_map(|e| fs::read(e.path()).ok())
            .filter_map(|bytes| serde_json::from_slice::<Invoice>(&bytes).ok())
            .map(|inv| InvoiceSummary {
                total: inv.total(),
                number: inv.number,
                client_name: inv.client.name,
                issue_date: inv.issue_date,
            })
            .collect();
        list.sort_by(|a, b| {
            b.issue_date
                .cmp(&a.issue_date)
                .then_with(|| b.number.cmp(&a.number))
        });
        list
    }

    /// Next number to suggest for a new invoice.
    pub fn suggest_number(&self) -> String {
        match self.load_settings().last_number {
            Some(last) => crate::model::next_invoice_number(&last),
            None => crate::model::next_invoice_number(""),
        }
    }
}

fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, serde_json::to_vec_pretty(value)?)?;
    fs::rename(&tmp, path)?;
    Ok(())
}

fn sanitize(name: &str) -> String {
    let s: String = name
        .trim()
        .chars()
        .map(|c| if c.is_alphanumeric() || matches!(c, '-' | '_' | '.') { c } else { '_' })
        .collect();
    if s.is_empty() || s.chars().all(|c| c == '.') { "invoice".into() } else { s }
}

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in bytes {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Item;

    fn temp_storage(name: &str) -> Storage {
        let dir = std::env::temp_dir().join(format!("invoice-builder-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        Storage::with_root(dir).unwrap()
    }

    #[test]
    fn settings_round_trip() {
        let s = temp_storage("settings");
        assert_eq!(s.load_settings(), Settings::default());
        let settings = Settings {
            sender: Party { name: "GC Tech solutions".into(), ..Party::default() },
            last_number: Some("0051".into()),
            ..Settings::default()
        };
        s.save_settings(&settings).unwrap();
        assert_eq!(s.load_settings(), settings);
        assert_eq!(s.suggest_number(), "0052");
        let _ = fs::remove_dir_all(s.root());
    }

    #[test]
    fn invoice_history() {
        let s = temp_storage("history");
        let inv = Invoice {
            number: "0051".into(),
            items: vec![Item { product: "x".into(), unit_price: 1_000, ..Item::default() }],
            ..Invoice::default()
        };
        s.save_invoice(&inv).unwrap();
        assert!(s.invoice_exists("0051"));
        assert_eq!(s.load_invoice("0051").unwrap(), inv);
        assert_eq!(s.list_invoices().len(), 1);
        assert_eq!(s.suggest_number(), "0052");
        s.delete_invoice("0051").unwrap();
        assert!(s.list_invoices().is_empty());
        let _ = fs::remove_dir_all(s.root());
    }

    #[test]
    fn sanitizes_file_names() {
        assert_eq!(sanitize("../a/b"), ".._a_b");
        assert_eq!(sanitize(".."), "invoice");
    }
}
