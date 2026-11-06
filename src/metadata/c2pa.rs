use byteorder::{BigEndian, ByteOrder};
use crate::metadata::models::{MetadataCategory, MetadataField};

#[derive(Debug, Clone, Default)]
pub struct C2paInfo {
    pub is_present: bool,
    pub claim_generator: Option<String>,
    pub claim_generator_version: Option<String>,
    pub software_agent: Option<String>,
    pub software_agent_version: Option<String>,
    pub digital_source_type: Option<String>,
    pub actions: Vec<String>,
    pub ai_claims: Vec<String>,
    pub labels: Vec<String>,
    pub fields: Vec<MetadataField>,
}

#[derive(Debug, Clone)]
pub struct JumbfBox<'a> {
    pub box_type: [u8; 4],
    pub payload: &'a [u8],
}

impl<'a> JumbfBox<'a> {
    pub fn type_name(&self) -> String {
        String::from_utf8_lossy(&self.box_type).to_string()
    }
}

pub struct C2paParser;

impl C2paParser {
    /// Parse a raw buffer containing JUMBF/C2PA data
    pub fn parse(buffer: &[u8]) -> C2paInfo {
        let mut info = C2paInfo::default();
        if buffer.is_empty() {
            return info;
        }

        // Check if buffer contains JUMBF markers or C2PA signatures
        let contains_jumbf = buffer.windows(4).any(|w| w == b"jumb" || w == b"jumd" || w == b"caBX" || w == b"c2pa");
        if !contains_jumbf && !buffer.windows(4).any(|w| w == b"cbor") {
            return info;
        }

        info.is_present = true;
        info.fields.push(MetadataField::new(
            MetadataCategory::C2pa,
            "C2PA Status",
            "presente",
        ));

        // Scan and extract JUMBF box structures
        Self::scan_boxes(buffer, &mut info, 0);

        // Scan text / CBOR substrings for known C2PA & AI assertions
        Self::scan_c2pa_strings(buffer, &mut info);

        // Add summary fields to info.fields
        if let Some(ref cg) = info.claim_generator {
            info.fields.push(MetadataField::new(
                MetadataCategory::C2pa,
                "Claim Generator Info Name",
                cg.clone(),
            ));
        }
        if let Some(ref v) = info.claim_generator_version {
            info.fields.push(MetadataField::new(
                MetadataCategory::C2pa,
                "Claim Generator Info Spec Version",
                v.clone(),
            ));
        }
        if let Some(ref sa) = info.software_agent {
            info.fields.push(MetadataField::new(
                MetadataCategory::C2pa,
                "Actions Software Agent Name",
                sa.clone(),
            ));
        }
        if let Some(ref sav) = info.software_agent_version {
            info.fields.push(MetadataField::new(
                MetadataCategory::C2pa,
                "Actions Software Agent Version",
                sav.clone(),
            ));
        }
        if let Some(ref dst) = info.digital_source_type {
            info.fields.push(MetadataField::new(
                MetadataCategory::C2pa,
                "Digital Source Type",
                dst.clone(),
            ));
        }
        for action in &info.actions {
            info.fields.push(MetadataField::new(
                MetadataCategory::C2pa,
                "Actions Action",
                action.clone(),
            ));
        }
        for claim in &info.ai_claims {
            info.fields.push(MetadataField::new(
                MetadataCategory::C2pa,
                "AI Generation Claims",
                claim.clone(),
            ));
        }

        info
    }

    fn scan_boxes(data: &[u8], info: &mut C2paInfo, depth: usize) {
        if depth > 10 || data.len() < 8 {
            return;
        }

        let mut offset = 0;
        while offset + 8 <= data.len() {
            let len = BigEndian::read_u32(&data[offset..offset + 4]) as usize;
            let mut box_type = [0u8; 4];
            box_type.copy_from_slice(&data[offset + 4..offset + 8]);

            let (box_len, header_len) = if len == 1 {
                // Extended 64-bit size
                if offset + 16 > data.len() {
                    break;
                }
                let ext_len = BigEndian::read_u64(&data[offset + 8..offset + 16]) as usize;
                (ext_len, 16)
            } else if len == 0 {
                // Box extends to end of file/buffer
                (data.len() - offset, 8)
            } else {
                (len, 8)
            };

            if box_len < header_len || offset + box_len > data.len() {
                // Not a valid contiguous box at this offset, advance by 1 byte to keep scanning
                offset += 1;
                continue;
            }

            let payload = &data[offset + header_len..offset + box_len];
            let _type_str = String::from_utf8_lossy(&box_type);

            if &box_type == b"jumb" {
                info.labels.push("jumb".to_string());
                info.fields.push(MetadataField::binary(
                    MetadataCategory::C2pa,
                    "JUMBF Superbox",
                    format!("{box_len} bytes"),
                    box_len,
                ));
                // Recurse into jumb children
                Self::scan_boxes(payload, info, depth + 1);
            } else if &box_type == b"jumd" {
                info.labels.push("jumd".to_string());
                // Parse JUMD description box
                if payload.len() >= 17 {
                    let req = payload[16];
                    let label = String::from_utf8_lossy(&payload[17..])
                        .trim_matches(char::from(0))
                        .to_string();

                    info.fields.push(MetadataField::new(
                        MetadataCategory::C2pa,
                        "JUMD Label",
                        if label.is_empty() { "c2pa".to_string() } else { label.clone() },
                    ));

                    if !label.is_empty() {
                        info.labels.push(label);
                    }
                    let _ = req;
                }
            } else if &box_type == b"cbor" {
                info.fields.push(MetadataField::binary(
                    MetadataCategory::C2pa,
                    "CBOR Assertion Store",
                    format!("{box_len} bytes"),
                    box_len,
                ));
            } else if &box_type == b"json" {
                info.fields.push(MetadataField::binary(
                    MetadataCategory::C2pa,
                    "JSON Assertion Store",
                    format!("{box_len} bytes"),
                    box_len,
                ));
            }

            offset += box_len;
        }
    }

    fn scan_c2pa_strings(data: &[u8], info: &mut C2paInfo) {
        // High-speed string scanner for key values in CBOR/JSON/JUMBF chunks
        let s = String::from_utf8_lossy(data);

        // 1. Digital source type
        if s.contains("trainedAlgorithmicMedia") {
            info.digital_source_type = Some("trainedAlgorithmicMedia".to_string());
            if !info.ai_claims.contains(&"trainedAlgorithmicMedia".to_string()) {
                info.ai_claims.push("trainedAlgorithmicMedia".to_string());
            }
        }
        if s.contains("compositeSynthetic") && !info.ai_claims.contains(&"compositeSynthetic".to_string()) {
            info.ai_claims.push("compositeSynthetic".to_string());
        }

        // 2. Actions
        for act in &["c2pa.created", "c2pa.converted", "c2pa.watermarked.unbound", "c2pa.placed", "c2pa.edited"] {
            if s.contains(act) && !info.actions.contains(&act.to_string()) {
                info.actions.push(act.to_string());
            }
        }

        // 3. Claim Generator info name
        if let Some(pos) = s.find("OpenAI Media Service API") {
            let part = &s[pos..pos + 24];
            info.claim_generator = Some(part.to_string());
            info.claim_generator_version = Some("2.2.0".to_string());
        } else if let Some(pos) = s.find("claim_generator") {
            // Try extracting value after claim_generator
            let slice = &s[pos..s.len().min(pos + 120)];
            if let Some(val) = extract_near_string(slice, "claim_generator") {
                info.claim_generator = Some(val);
            }
        }

        // 4. Software Agent
        if s.contains("ChatGPT") {
            info.software_agent = Some("ChatGPT".to_string());
        } else if s.contains("DALL·E") || s.contains("DALL-E") {
            info.software_agent = Some("DALL-E".to_string());
        } else if s.contains("Midjourney") {
            info.software_agent = Some("Midjourney".to_string());
        } else if s.contains("Adobe Firefly") {
            info.software_agent = Some("Adobe Firefly".to_string());
        } else if let Some(pos) = s.find("softwareAgent") {
            let slice = &s[pos..s.len().min(pos + 100)];
            if let Some(val) = extract_near_string(slice, "softwareAgent") {
                info.software_agent = Some(val);
            }
        }

        // 5. Software Agent Version
        if s.contains("gpt-image") {
            info.software_agent_version = Some("gpt-image".to_string());
        }
    }
}

fn extract_near_string(slice: &str, key: &str) -> Option<String> {
    if let Some(k_pos) = slice.find(key) {
        let rest = &slice[k_pos + key.len()..];
        // Clean leading quotes, colons, spaces
        let trimmed = rest.trim_start_matches(|c: char| c == ':' || c == '"' || c == ' ' || c == '=');
        let val: String = trimmed.chars().take_while(|c| c.is_alphanumeric() || *c == '.' || *c == '-' || *c == '_' || *c == ' ').collect();
        let trimmed_val = val.trim();
        if !trimmed_val.is_empty() && trimmed_val.len() < 80 {
            return Some(trimmed_val.to_string());
        }
    }
    None
}
