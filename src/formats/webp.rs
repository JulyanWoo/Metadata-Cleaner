use std::io::Write;
use byteorder::{ByteOrder, LittleEndian};

pub const RIFF_SIGNATURE: &[u8; 4] = b"RIFF";
pub const WEBP_SIGNATURE: &[u8; 4] = b"WEBP";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebPChunk {
    pub fourcc: [u8; 4],
    pub data: Vec<u8>,
}

impl WebPChunk {
    pub fn new(fourcc: [u8; 4], data: Vec<u8>) -> Self {
        Self { fourcc, data }
    }

    pub fn fourcc_str(&self) -> String {
        String::from_utf8_lossy(&self.fourcc).to_string()
    }

    pub fn is_type(&self, expected: &[u8; 4]) -> bool {
        &self.fourcc == expected
    }

    pub fn padded_len(&self) -> usize {
        let len = self.data.len();
        if len % 2 == 1 {
            len + 1
        } else {
            len
        }
    }
}

#[derive(Debug, Clone)]
pub struct WebPFile {
    pub chunks: Vec<WebPChunk>,
}

impl WebPFile {
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() < 12 {
            return Err("Archivo WebP demasiado pequeño".to_string());
        }

        if &bytes[0..4] != RIFF_SIGNATURE || &bytes[8..12] != WEBP_SIGNATURE {
            return Err("Firma WebP/RIFF inválida".to_string());
        }

        let mut chunks = Vec::new();
        let mut offset = 12;

        while offset + 8 <= bytes.len() {
            let mut fourcc = [0u8; 4];
            fourcc.copy_from_slice(&bytes[offset..offset + 4]);
            offset += 4;

            let chunk_len = LittleEndian::read_u32(&bytes[offset..offset + 4]) as usize;
            offset += 4;

            if offset + chunk_len > bytes.len() {
                return Err(format!(
                    "Chunk WebP '{}' truncado: longitud {} excede bytes restantes",
                    String::from_utf8_lossy(&fourcc),
                    chunk_len
                ));
            }

            let data = bytes[offset..offset + chunk_len].to_vec();
            offset += chunk_len;

            // Handle 1-byte padding if chunk size is odd
            if chunk_len % 2 == 1 && offset < bytes.len() {
                offset += 1;
            }

            chunks.push(WebPChunk { fourcc, data });
        }

        Ok(WebPFile { chunks })
    }

    pub fn serialize(&self) -> std::io::Result<Vec<u8>> {
        // Calculate total size for RIFF
        let mut body_size = 4; // "WEBP"
        for chunk in &self.chunks {
            body_size += 8 + chunk.padded_len();
        }

        let mut output = Vec::with_capacity(body_size + 8);
        output.extend_from_slice(RIFF_SIGNATURE);

        let mut riff_len_bytes = [0u8; 4];
        LittleEndian::write_u32(&mut riff_len_bytes, body_size as u32);
        output.extend_from_slice(&riff_len_bytes);
        output.extend_from_slice(WEBP_SIGNATURE);

        for chunk in &self.chunks {
            output.write_all(&chunk.fourcc)?;

            let mut len_bytes = [0u8; 4];
            LittleEndian::write_u32(&mut len_bytes, chunk.data.len() as u32);
            output.write_all(&len_bytes)?;
            output.write_all(&chunk.data)?;

            if chunk.data.len() % 2 == 1 {
                output.write_all(&[0x00])?;
            }
        }

        Ok(output)
    }

    pub fn dimensions(&self) -> Option<(u32, u32)> {
        for chunk in &self.chunks {
            if chunk.is_type(b"VP8X") && chunk.data.len() >= 10 {
                // Canvas width: 24-bit integer at 4..7 (+ 1)
                let w = (chunk.data[4] as u32)
                    | ((chunk.data[5] as u32) << 8)
                    | ((chunk.data[6] as u32) << 16);
                let h = (chunk.data[7] as u32)
                    | ((chunk.data[8] as u32) << 8)
                    | ((chunk.data[9] as u32) << 16);
                return Some((w + 1, h + 1));
            } else if chunk.is_type(b"VP8L") && chunk.data.len() >= 5 {
                // Lossless VP8L header
                if chunk.data[0] == 0x2F {
                    let b1 = chunk.data[1] as u32;
                    let b2 = chunk.data[2] as u32;
                    let b3 = chunk.data[3] as u32;
                    let b4 = chunk.data[4] as u32;

                    let width = 1 + (b1 | ((b2 & 0x3F) << 8));
                    let height = 1 + (((b2 >> 6) | (b3 << 2) | ((b4 & 0x0F) << 10)));
                    return Some((width, height));
                }
            } else if chunk.is_type(b"VP8 ") && chunk.data.len() >= 10 {
                // Lossy VP8 header
                // Keyframe check: byte 0 bit 0 is 0
                if chunk.data[0] & 0x01 == 0 && &chunk.data[3..6] == b"\x9D\x01\x2A" {
                    let width = (LittleEndian::read_u16(&chunk.data[6..8]) & 0x3FFF) as u32;
                    let height = (LittleEndian::read_u16(&chunk.data[8..10]) & 0x3FFF) as u32;
                    return Some((width, height));
                }
            }
        }
        None
    }

    pub fn extract_exif(&self) -> Option<&[u8]> {
        for chunk in &self.chunks {
            if chunk.is_type(b"EXIF") {
                return Some(&chunk.data);
            }
        }
        None
    }

    pub fn extract_xmp(&self) -> Option<&str> {
        for chunk in &self.chunks {
            if chunk.is_type(b"XMP ") {
                return std::str::from_utf8(&chunk.data).ok();
            }
        }
        None
    }

    pub fn extract_c2pa(&self) -> Option<&[u8]> {
        for chunk in &self.chunks {
            if chunk.is_type(b"C2PA") || chunk.is_type(b"caBX") || chunk.is_type(b"JUMB") {
                return Some(&chunk.data);
            }
        }
        None
    }

    /// Update VP8X flags when stripping EXIF / XMP chunks
    pub fn update_vp8x_flags(&mut self, has_exif: bool, has_xmp: bool) {
        for chunk in &mut self.chunks {
            if chunk.is_type(b"VP8X") && !chunk.data.is_empty() {
                // EXIF flag is bit 3 (0x08)
                if !has_exif {
                    chunk.data[0] &= !0x08;
                }
                // XMP flag is bit 2 (0x04)
                if !has_xmp {
                    chunk.data[0] &= !0x04;
                }
            }
        }
    }
}

