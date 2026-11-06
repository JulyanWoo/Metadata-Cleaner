use crate::metadata::models::DetectionState;

#[derive(Debug, Clone)]
pub struct AiSignatureRule {
    pub provider: &'static str,
    pub tool: Option<&'static str>,
    pub patterns: &'static [&'static str],
    pub min_matches: usize,
    pub confidence: f32,
    pub description: &'static str,
}

pub struct SignatureEngine {
    rules: Vec<AiSignatureRule>,
}

impl Default for SignatureEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl SignatureEngine {
    pub fn new() -> Self {
        let rules = vec![
            // 1. OpenAI / ChatGPT / DALL-E / GPT-image
            AiSignatureRule {
                provider: "OpenAI",
                tool: Some("ChatGPT"),
                patterns: &[
                    "openai media service api",
                    "chatgpt",
                    "gpt-image",
                    "openai",
                ],
                min_matches: 1,
                confidence: 0.99,
                description: "Metadatos C2PA o descriptivos oficiales de OpenAI / ChatGPT",
            },
            AiSignatureRule {
                provider: "OpenAI",
                tool: Some("DALL-E"),
                patterns: &["dall·e", "dall-e", "dalle"],
                min_matches: 1,
                confidence: 0.98,
                description: "Generador de imágenes DALL-E de OpenAI",
            },
            // 2. Google Gemini / Imagen
            AiSignatureRule {
                provider: "Google",
                tool: Some("Imagen"),
                patterns: &["google imagen", "imagen 3", "imagen 2", "synthid"],
                min_matches: 1,
                confidence: 0.95,
                description: "Modelo generativo Google Imagen / SynthID",
            },
            AiSignatureRule {
                provider: "Google",
                tool: Some("Gemini"),
                patterns: &["gemini", "google photos ai"],
                min_matches: 1,
                confidence: 0.90,
                description: "Firma asociada al ecosistema Google Gemini",
            },
            // 3. Anthropic Claude
            AiSignatureRule {
                provider: "Anthropic",
                tool: Some("Claude"),
                patterns: &["claude.ai", "anthropic claude"],
                min_matches: 1,
                confidence: 0.95,
                description: "Asistente generativo Anthropic Claude",
            },
            // 4. Midjourney
            AiSignatureRule {
                provider: "Midjourney",
                tool: Some("Midjourney v6/v5"),
                patterns: &[
                    "midjourney",
                    "--v 6",
                    "--v 5",
                    "--ar ",
                    "--stylize",
                    "midjourney.com",
                ],
                min_matches: 1,
                confidence: 0.98,
                description: "Parámetros de renderizado característicos de Midjourney",
            },
            // 5. Stable Diffusion / AUTOMATIC1111 / ComfyUI / Forge / Fooocus
            AiSignatureRule {
                provider: "Stable Diffusion",
                tool: Some("AUTOMATIC1111 / WebUI"),
                patterns: &[
                    "steps: ",
                    "sampler: ",
                    "cfg scale: ",
                    "seed: ",
                    "model hash: ",
                ],
                min_matches: 3,
                confidence: 0.99,
                description: "Bloque de parámetros de generación AUTOMATIC1111 / SD-WebUI",
            },
            AiSignatureRule {
                provider: "Stable Diffusion",
                tool: Some("ComfyUI"),
                patterns: &[
                    "\"ksampler\"",
                    "\"cliptextencode\"",
                    "\"vaedecode\"",
                    "\"class_type\":",
                    "comfyui",
                ],
                min_matches: 2,
                confidence: 0.99,
                description: "Grafo de flujo o prompt estructurado de ComfyUI",
            },
            AiSignatureRule {
                provider: "NovelAI",
                tool: Some("NovelAI Diffusion"),
                patterns: &["novelai", "novelai diffusion"],
                min_matches: 1,
                confidence: 0.95,
                description: "Metadatos generativos NovelAI Diffusion",
            },
            AiSignatureRule {
                provider: "Stable Diffusion",
                tool: Some("InvokeAI / Fooocus"),
                patterns: &["invokeai", "fooocus", "stablediffusion"],
                min_matches: 1,
                confidence: 0.92,
                description: "Herramienta de generación de la familia Stable Diffusion",
            },
            // 6. Adobe Firefly
            AiSignatureRule {
                provider: "Adobe",
                tool: Some("Firefly"),
                patterns: &[
                    "adobe firefly",
                    "firefly",
                    "adobe:generative",
                    "firefly.adobe.com",
                ],
                min_matches: 1,
                confidence: 0.98,
                description: "Modelo generativo Adobe Firefly / Content Authenticity",
            },
            // 7. Flux (Black Forest Labs)
            AiSignatureRule {
                provider: "Black Forest Labs",
                tool: Some("Flux.1"),
                patterns: &["flux.1", "black-forest-labs", "flux schnell", "flux dev"],
                min_matches: 1,
                confidence: 0.95,
                description: "Modelo generativo Flux de Black Forest Labs",
            },
            // 8. Leonardo AI
            AiSignatureRule {
                provider: "Leonardo AI",
                tool: Some("Leonardo Diffusion"),
                patterns: &["leonardo.ai", "leonardo ai"],
                min_matches: 1,
                confidence: 0.95,
                description: "Plataforma generativa Leonardo AI",
            },
            // 9. Ideogram
            AiSignatureRule {
                provider: "Ideogram",
                tool: Some("Ideogram AI"),
                patterns: &["ideogram", "ideogram.ai"],
                min_matches: 1,
                confidence: 0.95,
                description: "Plataforma de generación tipográfica e imagen Ideogram",
            },
            // 10. Microsoft Designer / Image Creator
            AiSignatureRule {
                provider: "Microsoft",
                tool: Some("Designer / Image Creator"),
                patterns: &[
                    "microsoft designer",
                    "bing image creator",
                    "image creator from designer",
                ],
                min_matches: 1,
                confidence: 0.95,
                description: "Generador de imágenes Microsoft Designer",
            },
            // 11. Generic C2PA / IPTC standard AI claims
            AiSignatureRule {
                provider: "IA Genérica (C2PA/IPTC)",
                tool: None,
                patterns: &[
                    "trainedalgorithmicmedia",
                    "algorithmicmedia",
                    "c2pa.trainedalgorithmicmedia",
                ],
                min_matches: 1,
                confidence: 0.92,
                description: "Declaración formal IPTC/C2PA: trainedAlgorithmicMedia",
            },
        ];

        Self { rules }
    }

    /// Match textual metadata corpus against known signatures
    pub fn evaluate(
        &self,
        corpus: &str,
        has_c2pa: bool,
        has_jumbf: bool,
    ) -> DetectionState {
        let corpus_lower = corpus.to_lowercase();
        let mut matched_rules: Vec<(&AiSignatureRule, Vec<&str>)> = Vec::new();

        for rule in &self.rules {
            let mut matches = Vec::new();
            for pattern in rule.patterns {
                if corpus_lower.contains(pattern) {
                    matches.push(*pattern);
                }
            }
            if matches.len() >= rule.min_matches {
                matched_rules.push((rule, matches));
            }
        }

        if let Some((top_rule, hits)) = matched_rules
            .into_iter()
            .max_by(|a, b| a.0.confidence.partial_cmp(&b.0.confidence).unwrap())
        {
            let mut details = Vec::new();
            details.push(top_rule.description.to_string());
            details.push(format!("Patrones coincidentes: {}", hits.join(", ")));
            if has_c2pa {
                details.push("Manifiesto C2PA presente".to_string());
            }
            if has_jumbf {
                details.push("Contenedor JUMBF presente".to_string());
            }

            return DetectionState::AiDetected {
                provider: top_rule.provider.to_string(),
                tool: top_rule.tool.map(|s| s.to_string()),
                confidence: top_rule.confidence,
                details,
            };
        }

        // If no explicit AI signature matched, but C2PA / JUMBF is present:
        if has_c2pa || has_jumbf {
            let mut details = Vec::new();
            details.push("Metadatos de procedencia C2PA/JUMBF detectados".to_string());
            details.push("Nota: No se detectaron declaraciones explícitas de generación por IA".to_string());
            return DetectionState::ProvenanceDetected { details };
        }

        DetectionState::NoKnownFootprints
    }
}
