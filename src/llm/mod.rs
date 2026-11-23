pub mod client;
pub mod types;

#[derive(Debug, Clone, Copy)]
pub struct ProviderPreset {
    pub name: &'static str,
    /// A missing URL tells the CLI wizard to prompt for one.
    pub base_url: Option<&'static str>,
}

pub static PROVIDER_PRESETS: &[ProviderPreset] = &[
    ProviderPreset {
        name: "Venice AI",
        base_url: Some("https://api.venice.ai/api/v1"),
    },
    ProviderPreset {
        name: "NVIDIA NIM",
        base_url: Some("https://integrate.api.nvidia.com/v1"),
    },
    ProviderPreset {
        name: "OpenRouter",
        base_url: Some("https://openrouter.ai/api/v1"),
    },
    ProviderPreset {
        name: "DeepSeek",
        base_url: Some("https://api.deepseek.com/v1"),
    },
    ProviderPreset {
        name: "UncensoredLLM",
        base_url: Some("https://uncensored-llm.sbs/v1"),
    },
    ProviderPreset {
        name: "OpenAI",
        base_url: Some("https://api.openai.com/v1"),
    },
    ProviderPreset {
        name: "Ollama (Local)",
        base_url: Some("http://localhost:11434/v1"),
    },
    ProviderPreset {
        name: "Custom OpenAI-Compatible",
        base_url: None,
    },
];
