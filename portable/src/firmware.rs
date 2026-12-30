use rf_fm1_engine::{MAX_PACKAGE_BYTES, accepts_firmware};
use sha2::{Digest, Sha256};

const FELUCCA: &str = "c4d82ec1a7f9fc2bfac3becaae0c871144d9143a7b79659bfce7fd8e7e95688f";

#[derive(Default)]
pub struct Firmware {
    pub data: Vec<u8>,
    pub id: u32,
    incoming: Vec<u8>,
    expected: usize,
    local: bool,
}

impl Firmware {
    pub fn begin(&mut self, id: &str, size: u64) -> bool {
        if !matches!(id, "firmware" | "felucca") || !(1..=MAX_PACKAGE_BYTES as u64).contains(&size)
        {
            return false;
        }
        self.local = id == "firmware";
        self.expected = size as usize;
        self.incoming = Vec::with_capacity(self.expected);
        true
    }

    pub fn write(&mut self, offset: u64, bytes: &[u8]) -> bool {
        if offset != self.incoming.len() as u64 || bytes.len() > self.expected - self.incoming.len()
        {
            return false;
        }
        self.incoming.extend_from_slice(bytes);
        true
    }

    pub fn finish(&mut self) -> bool {
        if self.expected == 0 || self.expected != self.incoming.len() {
            return false;
        }
        self.expected = 0;
        let data = std::mem::take(&mut self.incoming);
        let digest = Sha256::digest(&data);
        if self.local {
            if !accepts_firmware(&data) {
                self.id = 1;
                return !self.data.is_empty();
            }
            self.id = u32::from_le_bytes(digest[..4].try_into().unwrap()).max(2);
        } else {
            if format!("{digest:x}") != FELUCCA {
                return false;
            }
            if self.id >= 2 {
                return true;
            }
        }
        self.data = data;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn delivery_is_bounded_sequential_and_verified() {
        let mut fw = Firmware::default();
        assert!(!fw.begin("other", 3));
        assert!(!fw.begin("felucca", MAX_PACKAGE_BYTES as u64 + 1));
        assert!(fw.begin("felucca", 3));
        assert!(!fw.write(1, &[2]));
        assert!(fw.write(0, &[1, 2]));
        assert!(!fw.finish());
        assert!(!fw.write(2, &[3, 4]));
        assert!(fw.write(2, &[3]));
        assert!(!fw.finish());
        assert!(fw.data.is_empty());
    }
}
