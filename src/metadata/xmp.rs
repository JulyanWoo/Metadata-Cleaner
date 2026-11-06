use crate::metadata::models::{MetadataCategory, MetadataField};

#[derive(Debug, Clone, Default)]
pub struct XmpInfo {
    pub is_present: bool,
    pub creator_tool: Option<String>,
    pub description: Option<String>,
    pub creator: Option<String>,
    pub credit: Option<String>,
    pub digital_source_type: Option<String>,
    pub history_events: Vec<String>,
    pub raw_xml: Option<String>,
    pub fields: Vec<MetadataField>,
}

pub struct XmpParser;

impl XmpParser {
    pub fn parse(xml_text: &str) -> XmpInfo {
        let mut info = XmpInfo::default();
        if xml_text.trim().is_empty() {
            return info;
        }

        info.is_present = true;
        info.raw_xml = Some(xml_text.to_string());

        // Extract CreatorTool
        if let Some(val) = Self::extract_xml_tag(xml_text, "xmp:CreatorTool") {
            info.creator_tool = Some(val.clone());
            info.fields.push(MetadataField::new(MetadataCategory::Xmp, "xmp:CreatorTool", val));
        }

        // Extract description
        if let Some(val) = Self::extract_xml_tag(xml_text, "dc:description")
            .or_else(|| Self::extract_xml_tag(xml_text, "rdf:li"))
        {
            info.description = Some(val.clone());
            info.fields.push(MetadataField::new(MetadataCategory::Xmp, "dc:description", val));
        }

        // Extract creator
        if let Some(val) = Self::extract_xml_tag(xml_text, "dc:creator") {
            info.creator = Some(val.clone());
            info.fields.push(MetadataField::new(MetadataCategory::Xmp, "dc:creator", val));
        }

        // Extract credit
        if let Some(val) = Self::extract_xml_tag(xml_text, "photoshop:Credit") {
            info.credit = Some(val.clone());
            info.fields.push(MetadataField::new(MetadataCategory::Xmp, "photoshop:Credit", val));
        }

        // Extract digitalSourceType
        if let Some(val) = Self::extract_xml_tag(xml_text, "Iptc4xmpExt:DigitalSourceType")
            .or_else(|| Self::extract_xml_tag(xml_text, "digitalSourceType"))
        {
            info.digital_source_type = Some(val.clone());
            info.fields.push(MetadataField::new(MetadataCategory::Xmp, "Digital Source Type", val));
        } else if xml_text.contains("trainedAlgorithmicMedia") {
            info.digital_source_type = Some("trainedAlgorithmicMedia".to_string());
            info.fields.push(MetadataField::new(
                MetadataCategory::Xmp,
                "Digital Source Type",
                "trainedAlgorithmicMedia",
            ));
        }

        // Look for XMP history
        if xml_text.contains("stEvt:action") {
            let mut actions = Vec::new();
            for part in xml_text.split("stEvt:action=\"") {
                if let Some(end) = part.find('"') {
                    let act = &part[..end];
                    if !act.is_empty() && !actions.contains(&act.to_string()) {
                        actions.push(act.to_string());
                    }
                }
            }
            if !actions.is_empty() {
                info.history_events = actions.clone();
                info.fields.push(MetadataField::new(
                    MetadataCategory::Xmp,
                    "XMP History Actions",
                    actions.join(", "),
                ));
            }
        }

        // Extract AI prompts/parameters if embedded in XMP
        for ai_tag in &["sd-metadata", "prompt", "parameters", "generation_info", "MidjourneyJobId"] {
            if let Some(val) = Self::extract_xml_tag(xml_text, ai_tag) {
                info.fields.push(MetadataField::new(
                    MetadataCategory::Xmp,
                    format!("XMP AI Tag: {ai_tag}"),
                    val,
                ));
            }
        }

        info
    }

    fn extract_xml_tag(xml: &str, tag: &str) -> Option<String> {
        // Match <tag>value</tag> or <tag ...>value</tag> or tag="value"
        let open_tag = format!("<{tag}");
        if let Some(start_idx) = xml.find(&open_tag) {
            let rest = &xml[start_idx..];
            if let Some(gt_idx) = rest.find('>') {
                let after_gt = &rest[gt_idx + 1..];
                let close_tag = format!("</{tag}>");
                if let Some(close_idx) = after_gt.find(&close_tag) {
                    let content = &after_gt[..close_idx];
                    let cleaned = strip_xml_markup(content).trim().to_string();
                    if !cleaned.is_empty() {
                        return Some(cleaned);
                    }
                }
            }
        }

        // Match attribute syntax tag="value"
        let attr_str = format!("{tag}=\"");
        if let Some(attr_idx) = xml.find(&attr_str) {
            let rest = &xml[attr_idx + attr_str.len()..];
            if let Some(quote_idx) = rest.find('"') {
                let content = rest[..quote_idx].trim().to_string();
                if !content.is_empty() {
                    return Some(content);
                }
            }
        }

        None
    }
}

fn strip_xml_markup(input: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for c in input.chars() {
        if c == '<' {
            in_tag = true;
        } else if c == '>' {
            in_tag = false;
        } else if !in_tag {
            out.push(c);
        }
    }
    out
}

