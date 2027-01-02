use std::io;

use crate::error::{Error, ErrorKind, Result};

/// Checks the bytes of one download, including any resumed prefix.
pub trait Verifier: Sized {
    /// Adds a chunk of the download.
    fn update(&mut self, data: &[u8]);

    /// Includes the existing prefix of a resumed download.
    ///
    /// # Errors
    ///
    /// Propagates errors from the reader.
    fn update_reader<R: io::Read>(&mut self, reader: &mut R) -> Result<()> {
        const READ_BUF_SIZE: usize = 0x2000; // 8KB, which is the same as std::io::copy

        let mut buf = [0; READ_BUF_SIZE];
        loop {
            let n = reader.read(&mut buf)?;
            if n == 0 {
                break;
            }
            self.update(&buf[..n]);
        }
        Ok(())
    }

    /// Finishes verification of this download.
    ///
    /// # Errors
    ///
    /// Returns an error of kind `Verify` if the downloaded bytes do not match.
    fn verify(self) -> Result<()>;
}

impl Verifier for () {
    fn update(&mut self, _data: &[u8]) {}

    fn verify(self) -> Result<()> {
        Ok(())
    }
}

impl<V1: Verifier, V2: Verifier> Verifier for (V1, V2) {
    fn update(&mut self, data: &[u8]) {
        self.0.update(data);
        self.1.update(data);
    }

    fn verify(self) -> Result<()> {
        self.0.verify()?;
        self.1.verify()
    }
}

/// A size verifier that verifies the total size of input data.
#[derive(Debug, Clone)]
pub struct SizeVerifier {
    expected: u64,
    current: u64,
}

impl SizeVerifier {
    /// Create a new size verifier with the expected size in bytes.
    pub fn new(expected: u64) -> Self {
        Self {
            expected,
            current: 0,
        }
    }
}

impl Verifier for SizeVerifier {
    fn update(&mut self, data: &[u8]) {
        self.current += data.len() as u64;
    }

    fn verify(self) -> Result<()> {
        if self.current == self.expected {
            Ok(())
        } else {
            Err(Error::new(ErrorKind::Verify).with_desc(format!(
                "Size mismatch: expected {} bytes, got {} bytes",
                self.expected, self.current
            )))
        }
    }
}

pub mod digest {
    use ::digest::{Digest, Output};

    use super::{Error, ErrorKind, Result, Verifier};

    /// Verifies a download against a digest of the algorithm's output size.
    #[derive(Debug)]
    pub struct DigestVerifier<D: Digest> {
        state: D,
        expected: Output<D>,
    }

    impl<D: Digest> DigestVerifier<D> {
        /// Creates a verifier for a known binary digest.
        pub fn new(expected: Output<D>) -> Self {
            Self {
                state: D::new(),
                expected,
            }
        }

        /// Creates a verifier from raw digest bytes.
        ///
        /// # Errors
        ///
        /// Returns `ErrorKind::Verifier` if the digest has the wrong length.
        pub fn from_slice(bytes: &[u8]) -> Result<Self> {
            let expected = bytes.try_into().map_err(|_| {
                Error::new(ErrorKind::Verifier).with_desc(format!(
                    "Invalid hash output size: expected {}, got {}",
                    <D as Digest>::output_size(),
                    bytes.len()
                ))
            })?;
            Ok(Self::new(expected))
        }

        /// Creates a verifier from a hexadecimal digest.
        ///
        /// # Errors
        ///
        /// Returns `ErrorKind::Verifier` for a malformed digest or incorrect length.
        pub fn from_hex_str(hex: &str) -> Result<Self> {
            let mut buffer = Output::<D>::default();
            let bytes = base16ct::mixed::decode(hex, &mut buffer).map_err(|e| {
                Error::new(ErrorKind::Verifier)
                    .with_source(e)
                    .with_desc("Failed to decode hex string")
            })?;
            Self::from_slice(bytes)
        }
    }

    impl<D: Digest> Verifier for DigestVerifier<D> {
        fn update(&mut self, data: &[u8]) {
            self.state.update(data);
        }

        fn verify(self) -> Result<()> {
            if self.state.finalize() == self.expected {
                Ok(())
            } else {
                Err(Error::new(ErrorKind::Verify).with_desc("digest mismatch"))
            }
        }
    }
}

#[cfg(test)]
#[cfg_attr(coverage_nightly, coverage(off))]
mod tests {
    use super::*;

    #[test]
    fn noop_verifier() {
        let mut verifier = ();
        verifier.update(b"any data");
        assert!(verifier.verify().is_ok());
    }

    #[test]
    fn verifies_size_across_chunks() {
        let mut verifier = SizeVerifier::new(12);
        verifier.update(b"hello ");
        verifier.update(b"world");
        verifier.update(b"\n");
        verifier.verify().unwrap();

        for data in [b"short".as_slice(), b"hello world\nextra"] {
            let mut verifier = SizeVerifier::new(12);
            verifier.update(data);
            assert_eq!(verifier.verify().unwrap_err().kind(), ErrorKind::Verify);
        }
    }

    mod digest_verifier {
        use sha2::Sha256;

        use super::*;
        use crate::{error::ErrorKind, verify::digest::DigestVerifier};

        // This is the hash of "hello world\n" calculated by sha256
        #[rustfmt::skip]
        static HASH: &[u8; 32] = &[
            0xa9, 0x48, 0x90, 0x4f, 0x2f, 0x0f, 0x47, 0x9b,
            0x8f, 0x81, 0x97, 0x69, 0x4b, 0x30, 0x18, 0x4b,
            0x0d, 0x2e, 0xd1, 0xc1, 0xcd, 0x2a, 0x1e, 0xc0,
            0xfb, 0x85, 0xd2, 0x99, 0xa1, 0x92, 0xa4, 0x47,
        ];

        static HASH_STR: &str = "a948904f2f0f479b8f8197694b30184b0d2ed1c1cd2a1ec0fb85d299a192a447";

        #[test]
        fn invalid_hash_length() {
            for result in [
                DigestVerifier::<Sha256>::from_slice(&[1, 2, 3, 4]),
                DigestVerifier::<Sha256>::from_hex_str(&HASH_STR[..62]),
                DigestVerifier::<Sha256>::from_hex_str(&format!("{HASH_STR}00")),
            ] {
                assert_eq!(result.unwrap_err().kind(), ErrorKind::Verifier);
            }
        }

        #[test]
        fn verifies_digest_across_chunks() {
            let mut verifier = DigestVerifier::<Sha256>::from_hex_str(HASH_STR).unwrap();
            verifier.update(b"hello ");
            verifier.update(b"world\n");
            verifier.verify().unwrap();

            let mut verifier = DigestVerifier::<Sha256>::from_slice(HASH).unwrap();
            verifier.update(b"wrong data\n");
            assert_eq!(verifier.verify().unwrap_err().kind(), ErrorKind::Verify);
        }

        #[test]
        fn resumed_download_must_match_both_size_and_digest() {
            let check = |size, tail: &[u8]| {
                let digest = DigestVerifier::<Sha256>::from_slice(HASH).unwrap();
                let mut verifier = (SizeVerifier::new(size), digest);
                verifier.update_reader(&mut b"hello ".as_slice())?;
                verifier.update(tail);
                verifier.verify()
            };
            check(12, b"world\n").unwrap();
            for result in [check(11, b"world\n"), check(12, b"wrong\n")] {
                assert_eq!(result.unwrap_err().kind(), ErrorKind::Verify);
            }
        }
    }
}
