//! Turns the time of a backup into the name of its file and back.

use jiff::civil::DateTime;
use mentalibra_store::secret_provider::SecretProvider;

const EXTENSION: &str = ".mentalibra";
/// Ends the name of a file that is still being written. Programs that sync a
/// folder leave such files alone.
const UNFINISHED: &str = ".part";
const TIME_FORMAT: &str = "%Y-%m-%d-%H%M%S";

/// What the name of a file says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BackupFileName {
    pub saved_at: DateTime,
    pub is_unfinished: bool,
}

/// Encodes file names. `label` tells the files of this device from those of
/// others. A name says nothing about the household.
#[derive(Debug)]
pub struct BackupFileNameCodec;

impl BackupFileNameCodec {
    /// The beginning of the names of all files of this device.
    pub fn encode_prefix(label: &str) -> String {
        format!("Mentalibra-{label}-")
    }

    pub fn encode(label: &str, saved_at: DateTime) -> String {
        let prefix = Self::encode_prefix(label);
        format!("{prefix}{}{EXTENSION}", saved_at.strftime(TIME_FORMAT))
    }

    /// The name of a file while it is being written. No two are the same, so
    /// that nobody writes to the file of somebody else.
    pub fn encode_unfinished(file_name: &str) -> String {
        let number = SecretProvider::draw_backup_label();
        format!("{file_name}.{number}{UNFINISHED}")
    }

    /// `None` unless this device gave the file its name.
    pub fn decode(file_name: &str, label: &str) -> Option<BackupFileName> {
        let rest = file_name.strip_prefix(&Self::encode_prefix(label))?;
        let (saved_at, end) = rest.split_once(EXTENSION)?;
        let is_unfinished = end.ends_with(UNFINISHED);
        if !is_unfinished && !end.is_empty() {
            return None;
        }
        Some(BackupFileName {
            saved_at: DateTime::strptime(TIME_FORMAT, saved_at).ok()?,
            is_unfinished,
        })
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    const LABEL: &str = "0a1b2c3d";

    #[test]
    fn a_name_is_read_as_it_was_written() {
        let saved_at = date(2027, 1, 5).at(12, 0, 7, 0);
        let name = BackupFileNameCodec::encode(LABEL, saved_at);
        assert_eq!(name, "Mentalibra-0a1b2c3d-2027-01-05-120007.mentalibra");
        let unfinished = BackupFileNameCodec::encode_unfinished(&name);
        assert_ne!(unfinished, BackupFileNameCodec::encode_unfinished(&name));
        for (name, is_unfinished) in [(name, false), (unfinished, true)] {
            let expected = BackupFileName {
                saved_at,
                is_unfinished,
            };
            assert_eq!(BackupFileNameCodec::decode(&name, LABEL), Some(expected));
            assert_eq!(BackupFileNameCodec::decode(&name, "ffffffff"), None);
        }
    }

    #[test]
    fn other_names_are_not_ours() {
        for name in [
            "Mentalibra-0a1b2c3d-holiday.mentalibra",
            "Mentalibra-0a1b2c3d-2019-01-01-120000.txt",
            // Programs that sync a folder make such copies.
            "Mentalibra-0a1b2c3d-2019-01-01-120000 (1).mentalibra",
            "Mentalibra-0a1b2c3d-2019-01-01-120000.mentalibra.bak",
        ] {
            assert_eq!(BackupFileNameCodec::decode(name, LABEL), None, "{name}");
        }
    }
}
