use std::io::Write;
use byteorder::{BigEndian, ByteOrder};

pub const JPEG_SOI: [u8; 2] = [0xFF, 0xD8];
pub const JPEG_EOI: [u8; 2] = [0xFF, 0xD9];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JpegSegment {
    /// Marker with length and payload
    Marker {
        marker: u8,
        data: Vec<u8>,
    },
    /// Standalone marker (e.g. RST0..RST7, SOI, etc.)
    StandaloneMarker {
        marker: u8,
    },
    /// Raw scan entropy data (after SOS until EOI)
    EntropyData(Vec<u8>),
}

#[derive(Debug, Clone)]
pub struct JpegFile {
    pub segments: Vec<JpegSegment>,
}

impl JpegFile {
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() < 4 || bytes[0] != 0xFF || bytes[1] != 0xD8 {
            return Err("Firma JPEG inválida (falta SOI)".to_string());
        }

        let mut segments = Vec::new();
        let mut cursor = 2; // skip SOI

        while cursor < bytes.len() {
            // Find next marker: must begin with 0xFF
            if bytes[cursor] != 0xFF {
                // If we hit unexpected bytes before SOS, advance or return error
                cursor += 1;
                continue;
            }

            // Skip any fill bytes of 0xFF
            while cursor < bytes.len() && bytes[cursor] == 0xFF {
                cursor += 1;
            }

            if cursor >= bytes.len() {
                break;
            }

            let marker = bytes[cursor];
            cursor += 1;

            if marker == 0xD9 {
                // EOI
                segments.push(JpegSegment::StandaloneMarker { marker: 0xD9 });
                break;
            }

            if marker == 0x00 {
                // Stuffed byte, not a marker
                continue;
            }

            // Standalone markers without length: RST0..RST7 (0xD0..0xD7), SOI (0xD8), TEM (0x01)
            if (0xD0..=0xD7).contains(&marker) || marker == 0xD8 || marker == 0x01 {
                segments.push(JpegSegment::StandaloneMarker { marker });
                continue;
            }

            // All other markers have a 16-bit length (length includes the 2 bytes of length itself)
            if cursor + 2 > bytes.len() {
                return Err("Segmento JPEG truncado al leer la longitud".to_string());
            }

            let len = BigEndian::read_u16(&bytes[cursor..cursor + 2]) as usize;
            if len < 2 {
                return Err(format!("Longitud de segmento JPEG inválida ({len}) para marcador 0x{marker:02X}"));
            }

            let payload_len = len - 2;
            cursor += 2;

            if cursor + payload_len > bytes.len() {
                return Err(format!(
                    "Segmento JPEG 0x{marker:02X} excede el tamaño del archivo ({cursor} + {payload_len} > {})",
                    bytes.len()
                ));
            }

            let data = bytes[cursor..cursor + payload_len].to_vec();
            cursor += payload_len;

            segments.push(JpegSegment::Marker { marker, data });

            // If this was SOS (0xDA), what follows is entropy-coded scan data until EOI (0xFF, 0xD9)
            if marker == 0xDA {
                let scan_start = cursor;
                let mut scan_end = bytes.len();

                // Scan forward looking for 0xFF followed by non-0x00 and non-RST (0xD0..0xD7)
                let mut i = cursor;
                while i + 1 < bytes.len() {
                    if bytes[i] == 0xFF {
                        let next_byte = bytes[i + 1];
                        if next_byte == 0xD9 {
                            // Found EOI
                            scan_end = i;
                            break;
                        } else if next_byte != 0x00 && !(0xD0..=0xD7).contains(&next_byte) && next_byte != 0xFF {
                            // Found another standard marker
                            scan_end = i;
                            break;
                        }
                    }
                    i += 1;
                }

                let scan_data = bytes[scan_start..scan_end].to_vec();
                segments.push(JpegSegment::EntropyData(scan_data));
                cursor = scan_end;
            }
        }

        Ok(JpegFile { segments })
    }

    pub fn serialize(&self) -> std::io::Result<Vec<u8>> {
        let mut output = Vec::new();
        output.extend_from_slice(&JPEG_SOI);

        for seg in &self.segments {
            match seg {
                JpegSegment::StandaloneMarker { marker } => {
                    output.write_all(&[0xFF, *marker])?;
                }
                JpegSegment::Marker { marker, data } => {
                    output.write_all(&[0xFF, *marker])?;
                    let len = (data.len() + 2) as u16;
                    let mut len_bytes = [0u8; 2];
                    BigEndian::write_u16(&mut len_bytes, len);
                    output.write_all(&len_bytes)?;
                    output.write_all(data)?;
                }
                JpegSegment::EntropyData(data) => {
                    output.write_all(data)?;
                }
            }
        }

        // If EOI is not the last marker, ensure it's closed
        if output.len() < 2 || &output[output.len() - 2..] != &JPEG_EOI {
            output.extend_from_slice(&JPEG_EOI);
        }

        Ok(output)
    }

    pub fn dimensions(&self) -> Option<(u32, u32)> {
        for seg in &self.segments {
            if let JpegSegment::Marker { marker, data } = seg {
                // SOF0..SOF15 except SOF4 (DHT), SOF8 (JPG), SOF12 (DAC)
                // 0xC0..=0xC3, 0xC5..=0xC7, 0xC9..=0xCB, 0xCD..=0xCF
                let is_sof = matches!(
                    *marker,
                    0xC0 | 0xC1 | 0xC2 | 0xC3 | 0xC5 | 0xC6 | 0xC7 | 0xC9 | 0xCA | 0xCB | 0xCD | 0xCE | 0xCF
                );
                if is_sof && data.len() >= 5 {
                    let height = BigEndian::read_u16(&data[1..3]) as u32;
                    let width = BigEndian::read_u16(&data[3..5]) as u32;
                    return Some((width, height));
                }
            }
        }
        None
    }

    pub fn extract_app1_exif(&self) -> Option<&[u8]> {
        for seg in &self.segments {
            if let JpegSegment::Marker { marker: 0xE1, data } = seg {
                // Must start with "Exif\0\0"
                if data.len() >= 6 && &data[0..6] == b"Exif\0\0" {
                    return Some(&data[6..]);
                }
            }
        }
        None
    }

    pub fn extract_app1_xmp(&self) -> Option<&str> {
        for seg in &self.segments {
            if let JpegSegment::Marker { marker: 0xE1, data } = seg {
                let xmp_prefix = b"http://ns.adobe.com/xap/1.0/\0";
                if data.len() >= xmp_prefix.len() && &data[0..xmp_prefix.len()] == xmp_prefix {
                    return std::str::from_utf8(&data[xmp_prefix.len()..]).ok();
                }
            }
        }
        None
    }

    pub fn extract_app11_jumbf(&self) -> Vec<&[u8]> {
        let mut result = Vec::new();
        for seg in &self.segments {
            if let JpegSegment::Marker { marker: 0xEB, data } = seg {
                result.push(data.as_slice());
            }
        }
        result
    }

    pub fn extract_comments(&self) -> Vec<String> {
        let mut comments = Vec::new();
        for seg in &self.segments {
            if let JpegSegment::Marker { marker: 0xFE, data } = seg {
                comments.push(String::from_utf8_lossy(data).to_string());
            }
        }
        comments
    }
}

