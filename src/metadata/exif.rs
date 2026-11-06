use byteorder::{BigEndian, ByteOrder, LittleEndian};
use crate::metadata::models::{MetadataCategory, MetadataField};

#[derive(Debug, Clone, Default)]
pub struct ExifInfo {
    pub is_present: bool,
    pub software: Option<String>,
    pub artist: Option<String>,
    pub copyright: Option<String>,
    pub image_description: Option<String>,
    pub user_comment: Option<String>,
    pub orientation: Option<u16>,
    pub date_time: Option<String>,
    pub make: Option<String>,
    pub model: Option<String>,
    pub has_gps: bool,
    pub fields: Vec<MetadataField>,
}

pub struct ExifParser;

impl ExifParser {
    pub fn parse(bytes: &[u8]) -> ExifInfo {
        let mut info = ExifInfo::default();
        if bytes.len() < 8 {
            return info;
        }

        // Determine endianness
        let is_le = if &bytes[0..2] == b"II" {
            true
        } else if &bytes[0..2] == b"MM" {
            false
        } else {
            return info;
        };

        let magic = if is_le {
            LittleEndian::read_u16(&bytes[2..4])
        } else {
            BigEndian::read_u16(&bytes[2..4])
        };

        if magic != 42 {
            return info;
        }

        info.is_present = true;

        let ifd0_offset = if is_le {
            LittleEndian::read_u32(&bytes[4..8]) as usize
        } else {
            BigEndian::read_u32(&bytes[4..8]) as usize
        };

        let mut sub_ifds = Vec::new();
        Self::parse_ifd(bytes, ifd0_offset, is_le, &mut info, &mut sub_ifds);

        for (offset, is_gps) in sub_ifds {
            if is_gps {
                info.has_gps = true;
                info.fields.push(MetadataField::new(
                    MetadataCategory::Exif,
                    "GPS Info",
                    "Coordenadas GPS incrustadas",
                ));
            } else {
                let mut dummy = Vec::new();
                Self::parse_ifd(bytes, offset, is_le, &mut info, &mut dummy);
            }
        }

        info
    }

    fn parse_ifd(
        bytes: &[u8],
        offset: usize,
        is_le: bool,
        info: &mut ExifInfo,
        sub_ifds: &mut Vec<(usize, bool)>,
    ) {
        if offset + 2 > bytes.len() {
            return;
        }

        let num_entries = if is_le {
            LittleEndian::read_u16(&bytes[offset..offset + 2]) as usize
        } else {
            BigEndian::read_u16(&bytes[offset..offset + 2]) as usize
        };

        let entries_start = offset + 2;
        let mut cursor = entries_start;

        for _ in 0..num_entries {
            if cursor + 12 > bytes.len() {
                break;
            }

            let tag = if is_le {
                LittleEndian::read_u16(&bytes[cursor..cursor + 2])
            } else {
                BigEndian::read_u16(&bytes[cursor..cursor + 2])
            };

            let dtype = if is_le {
                LittleEndian::read_u16(&bytes[cursor + 2..cursor + 4])
            } else {
                BigEndian::read_u16(&bytes[cursor + 2..cursor + 4])
            };

            let count = if is_le {
                LittleEndian::read_u32(&bytes[cursor + 4..cursor + 8]) as usize
            } else {
                BigEndian::read_u32(&bytes[cursor + 4..cursor + 8]) as usize
            };

            let val_or_offset = &bytes[cursor + 8..cursor + 12];
            cursor += 12;

            // Handle Sub-IFDs
            if tag == 0x8769 {
                // ExifIFDPointer
                let ptr = if is_le {
                    LittleEndian::read_u32(val_or_offset) as usize
                } else {
                    BigEndian::read_u32(val_or_offset) as usize
                };
                sub_ifds.push((ptr, false));
                continue;
            } else if tag == 0x8825 {
                // GPSInfoPointer
                let ptr = if is_le {
                    LittleEndian::read_u32(val_or_offset) as usize
                } else {
                    BigEndian::read_u32(val_or_offset) as usize
                };
                sub_ifds.push((ptr, true));
                continue;
            }

            // Extract string or value
            let val_str = Self::extract_value(bytes, dtype, count, val_or_offset, is_le);

            match tag {
                0x0131 => {
                    // Software
                    if let Some(ref s) = val_str {
                        info.software = Some(s.clone());
                        info.fields.push(MetadataField::new(MetadataCategory::Exif, "Software", s));
                    }
                }
                0x010E => {
                    // ImageDescription
                    if let Some(ref s) = val_str {
                        info.image_description = Some(s.clone());
                        info.fields.push(MetadataField::new(MetadataCategory::Exif, "ImageDescription", s));
                    }
                }
                0x010F => {
                    // Make
                    if let Some(ref s) = val_str {
                        info.make = Some(s.clone());
                        info.fields.push(MetadataField::new(MetadataCategory::Exif, "Make", s));
                    }
                }
                0x0110 => {
                    // Model
                    if let Some(ref s) = val_str {
                        info.model = Some(s.clone());
                        info.fields.push(MetadataField::new(MetadataCategory::Exif, "Model", s));
                    }
                }
                0x0112 => {
                    // Orientation
                    let ori = if is_le {
                        LittleEndian::read_u16(&val_or_offset[0..2])
                    } else {
                        BigEndian::read_u16(&val_or_offset[0..2])
                    };
                    info.orientation = Some(ori);
                    info.fields.push(MetadataField::new(
                        MetadataCategory::Exif,
                        "Orientation",
                        format!("{ori}"),
                    ));
                }
                0x0132 => {
                    // DateTime
                    if let Some(ref s) = val_str {
                        info.date_time = Some(s.clone());
                        info.fields.push(MetadataField::new(MetadataCategory::Exif, "DateTime", s));
                    }
                }
                0x013B => {
                    // Artist
                    if let Some(ref s) = val_str {
                        info.artist = Some(s.clone());
                        info.fields.push(MetadataField::new(MetadataCategory::Exif, "Artist", s));
                    }
                }
                0x8298 => {
                    // Copyright
                    if let Some(ref s) = val_str {
                        info.copyright = Some(s.clone());
                        info.fields.push(MetadataField::new(MetadataCategory::Exif, "Copyright", s));
                    }
                }
                0x9286 => {
                    // UserComment
                    let comment = Self::extract_user_comment(bytes, count, val_or_offset, is_le);
                    if let Some(c) = comment {
                        info.user_comment = Some(c.clone());
                        info.fields.push(MetadataField::new(MetadataCategory::Exif, "UserComment", c));
                    }
                }
                _ => {
                    if let Some(ref s) = val_str {
                        if !s.trim().is_empty() {
                            info.fields.push(MetadataField::new(
                                MetadataCategory::Exif,
                                format!("Tag 0x{tag:04X}"),
                                s,
                            ));
                        }
                    }
                }
            }
        }
    }

    fn extract_value(
        bytes: &[u8],
        dtype: u16,
        count: usize,
        val_or_offset: &[u8],
        is_le: bool,
    ) -> Option<String> {
        // dtype 2 = ASCII string
        if dtype == 2 {
            let string_bytes = if count <= 4 {
                &val_or_offset[0..count.min(4)]
            } else {
                let offset = if is_le {
                    LittleEndian::read_u32(val_or_offset) as usize
                } else {
                    BigEndian::read_u32(val_or_offset) as usize
                };
                if offset + count <= bytes.len() {
                    &bytes[offset..offset + count]
                } else {
                    return None;
                }
            };

            let s = String::from_utf8_lossy(string_bytes)
                .trim_matches(char::from(0))
                .trim()
                .to_string();
            return Some(s);
        }

        // dtype 3 = SHORT (u16)
        if dtype == 3 {
            let val = if is_le {
                LittleEndian::read_u16(&val_or_offset[0..2])
            } else {
                BigEndian::read_u16(&val_or_offset[0..2])
            };
            return Some(format!("{val}"));
        }

        // dtype 4 = LONG (u32)
        if dtype == 4 {
            let val = if is_le {
                LittleEndian::read_u32(val_or_offset)
            } else {
                BigEndian::read_u32(val_or_offset)
            };
            return Some(format!("{val}"));
        }

        None
    }

    fn extract_user_comment(
        bytes: &[u8],
        count: usize,
        val_or_offset: &[u8],
        is_le: bool,
    ) -> Option<String> {
        let payload = if count <= 4 {
            &val_or_offset[0..count.min(4)]
        } else {
            let offset = if is_le {
                LittleEndian::read_u32(val_or_offset) as usize
            } else {
                BigEndian::read_u32(val_or_offset) as usize
            };
            if offset + count <= bytes.len() {
                &bytes[offset..offset + count]
            } else {
                return None;
            }
        };

        if payload.len() > 8 {
            // First 8 bytes is character code (e.g. ASCII\0\0\0 or UNICODE\0)
            let comment_bytes = &payload[8..];
            let s = String::from_utf8_lossy(comment_bytes)
                .trim_matches(char::from(0))
                .trim()
                .to_string();
            if !s.is_empty() {
                return Some(s);
            }
        }

        None
    }
}

