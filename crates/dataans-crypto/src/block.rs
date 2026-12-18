use sha2::{Digest, Sha256};

use crate::{PlaintextChecksum, Sha256Hash};

/// Sync block checksum calculator.
///
/// The sync block is a sequence of consecutive group operations sorted by creation time.
/// The block checksum is SHA-256 over the concatenated operation checksums:
///
/// ```text
/// block_checksum = SHA-256(checksum[0] | checksum[1] | ... | checksum[N - 1])
/// ```
///
/// The sync server computes block checksums the same way, so the device can find operations it shares with the server.
/// Read more: [Sync server][1], section "Sync algorithm".
///
/// [1]: ../../../doc/sync_server.md#sync-algorithm
#[derive(Default)]
pub struct BlockHasher(Sha256);

impl BlockHasher {
    /// Adds the next operation checksum to the block.
    pub fn update(&mut self, checksum: &PlaintextChecksum) {
        self.0.update(checksum.as_bytes());
    }

    /// Returns the block checksum.
    pub fn finalize(self) -> Sha256Hash {
        self.0.finalize()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn block_checksum_is_sha256_over_concatenated_checksums() {
        let first = PlaintextChecksum::try_from([1; 32].as_slice()).unwrap();
        let second = PlaintextChecksum::try_from([2; 32].as_slice()).unwrap();

        let mut hasher = BlockHasher::default();
        hasher.update(&first);
        hasher.update(&second);

        let expected = Sha256::digest([[1; 32], [2; 32]].concat());
        assert_eq!(hasher.finalize(), expected);
    }
}
