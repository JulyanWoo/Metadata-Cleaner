use std::io::{Read, Write};
use byteorder::{BigEndian, ByteOrder};
use crc32fast::Hasher;
use flate2::read::ZlibDecoder;

pub const PNG_SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PngChunk {
    pub chunk_type: [u8; 4],
    pub data: Vec<u8>,
    pub crc: u32,
}

impl PngChunk {
    pub fn new(chunk_type: [u8; 4], data: Vec<u8>) -> Self {
        let mut hasher = Hasher::new();
        hasher.update(&chunk_type);
        hasher.update(&data);
        let crc = hasher.finalize();

        Self {
            chunk_type,
            data,
            crc,
        }
    }

    pub fn type_name(&self) -> String {
        String::from_utf8_lossy(&self.chunk_type).to_string()
    }

    pub fn is_type(&self, expected: &[u8; 4]) -> bool {
        &self.chunk_type == expected
    }

    pub fn serialize<W: Write>(&self, writer: &mut W) -> std::io::Result<()> {
        let mut len_bytes = [0u8; 4];
        BigEndian::write_u32(&mut len_bytes, self.data.len() as u32);
        writer.write_all(&len_bytes)?;
        writer.write_all(&self.chunk_type)?;
        writer.write_all(&self.data)?;

        // Calculate CRC over type and data
        let mut hasher = Hasher::new();
        hasher.update(&self.chunk_type);
        hasher.update(&self.data);
        let crc = hasher.finalize();

        let mut crc_bytes = [0u8; 4];
        BigEndian::write_u32(&mut crc_bytes, crc);
        writer.write_all(&crc_bytes)?;

        Ok(())
    }
}

#[derive(Debug, Clone)]
pub struct PngTextEntry {
    pub chunk_type: &'static str,
    pub keyword: String,
    pub text: String,
}

#[derive(Debug, Clone)]
pub struct PngFile {
    pub chunks: Vec<PngChunk>,
}

impl PngFile {
    pub fn parse(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() < 8 || &bytes[0..8] != PNG_SIGNATURE {
            return Err("Firma PNG inválida".to_string());
        }

        let mut chunks = Vec::new();
        let mut offset = 8;

        while offset + 8 <= bytes.len() {
            let length = BigEndian::read_u32(&bytes[offset..offset + 4]) as usize;
            offset += 4;

            let mut chunk_type = [0u8; 4];
            chunk_type.copy_from_slice(&bytes[offset..offset + 4]);
            offset += 4;

            if offset + length + 4 > bytes.len() {
                return Err(format!(
                    "Chunk '{}' truncado: longitud declarada {} excede el tamaño del archivo",
                    String::from_utf8_lossy(&chunk_type),
                    length
                ));
            }

            let data = bytes[offset..offset + length].to_vec();
            offset += length;

            let crc = BigEndian::read_u32(&bytes[offset..offset + 4]);
            offset += 4;

            let is_iend = &chunk_type == b"IEND";

            chunks.push(PngChunk {
                chunk_type,
                data,
                crc,
            });

            if is_iend {
                break;
            }
        }

        Ok(PngFile { chunks })
    }

    pub fn serialize(&self) -> std::io::Result<Vec<u8>> {
        let mut output = Vec::with_capacity(self.chunks.iter().map(|c| c.data.len() + 12).sum::<usize>() + 8);
        output.extend_from_slice(PNG_SIGNATURE);

        for chunk in &self.chunks {
            chunk.serialize(&mut output)?;
        }

        Ok(output)
    }

    pub fn dimensions(&self) -> Option<(u32, u32)> {
        for chunk in &self.chunks {
            if chunk.is_type(b"IHDR") && chunk.data.len() >= 8 {
                let width = BigEndian::read_u32(&chunk.data[0..4]);
                let height = BigEndian::read_u32(&chunk.data[4..8]);
                return Some((width, height));
            }
        }
        None
    }

    pub fn extract_text_entries(&self) -> Vec<PngTextEntry> {
        let mut entries = Vec::new();

        for chunk in &self.chunks {
            if chunk.is_type(b"tEXt") {
                // keyword\0text
                if let Some(null_idx) = chunk.data.iter().position(|&b| b == 0) {
                    let keyword = String::from_utf8_lossy(&chunk.data[0..null_idx]).to_string();
                    let text = String::from_utf8_lossy(&chunk.data[null_idx + 1..]).to_string();
                    entries.push(PngTextEntry {
                        chunk_type: "tEXt",
                        keyword,
                        text,
                    });
                }
            } else if chunk.is_type(b"zTXt") {
                // keyword\0compression_method(0)\0compressed_text
                if let Some(null_idx) = chunk.data.iter().position(|&b| b == 0) {
                    let keyword = String::from_utf8_lossy(&chunk.data[0..null_idx]).to_string();
                    if chunk.data.len() > null_idx + 2 {
                        let comp_method = chunk.data[null_idx + 1];
                        if comp_method == 0 {
                            let compressed = &chunk.data[null_idx + 2..];
                            let mut decoder = ZlibDecoder::new(compressed);
                            let mut decompressed = Vec::new();
                            if decoder.read_to_end(&mut decompressed).is_ok() {
                                let text = String::from_utf8_lossy(&decompressed).to_string();
                                entries.push(PngTextEntry {
                                    chunk_type: "zTXt",
                                    keyword,
                                    text,
                                });
                            }
                        }
                    }
                }
            } else if chunk.is_type(b"iTXt") {
                // keyword\0comp_flag\0comp_method\0lang_tag\0trans_keyword\0text
                let data = &chunk.data;
                if let Some(kw_end) = data.iter().position(|&b| b == 0) {
                    let keyword = String::from_utf8_lossy(&data[0..kw_end]).to_string();
                    if data.len() > kw_end + 3 {
                        let comp_flag = data[kw_end + 1];
                        let _comp_method = data[kw_end + 2];
                        let mut cursor = kw_end + 3;

                        // find end of lang tag
                        let lang_end = data[cursor..].iter().position(|&b| b == 0).map(|i| cursor + i).unwrap_or(cursor);
                        cursor = (lang_end + 1).min(data.len());

                        // find end of translated keyword
                        let trans_end = data[cursor..].iter().position(|&b| b == 0).map(|i| cursor + i).unwrap_or(cursor);
                        cursor = (trans_end + 1).min(data.len());

                        let payload = &data[cursor..];
                        let text = if comp_flag == 1 {
                            let mut decoder = ZlibDecoder::new(payload);
                            let mut decomp = Vec::new();
                            if decoder.read_to_end(&mut decomp).is_ok() {
                                String::from_utf8_lossy(&decomp).to_string()
                            } else {
                                String::new()
                            }
                        } else {
                            String::from_utf8_lossy(payload).to_string()
                        };

                        entries.push(PngTextEntry {
                            chunk_type: "iTXt",
                            keyword,
                            text,
                        });
                    }
                }
            }
        }

        entries
    }
}

