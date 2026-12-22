use serde::{Deserialize, Serialize};
use serde_json::json;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelInfo {
    pub id: String,
    pub name: String,
    pub is_free: bool,
    pub context_length: Option<u64>,
    pub pricing_prompt: Option<String>,
    pub pricing_completion: Option<String>,
}

fn is_zero_price(val: Option<&serde_json::Value>) -> bool {
    match val {
        Some(serde_json::Value::String(s)) => {
            let trimmed = s.trim();
            trimmed == "0" || trimmed.parse::<f64>().map(|n| n == 0.0).unwrap_or(false)
        }
        Some(serde_json::Value::Number(n)) => n.as_f64().map(|v| v == 0.0).unwrap_or(false),
        _ => false,
    }
}

fn price_to_string(val: Option<&serde_json::Value>) -> Option<String> {
    match val {
        Some(serde_json::Value::String(s)) => Some(s.clone()),
        Some(serde_json::Value::Number(n)) => Some(n.to_string()),
        _ => None,
    }
}

pub async fn generate_completion(
    base_url: &str,
    api_key: Option<&str>,
    model_id: &str,
    messages: Vec<ChatMessage>,
) -> Result<String, String> {
    let clean_model = model_id.trim();
    if clean_model.is_empty() {
        return Err("No model selected. Please pick a model before sending a request.".into());
    }

    let endpoint = format!("{}/chat/completions", base_url.trim_end_matches('/'));
    let client = reqwest::Client::new();
    let mut req = client
        .post(&endpoint)
        .header("HTTP-Referer", "https://gris.local")
        .header("X-Title", "GRIS Desktop")
        .json(&json!({
            "model": clean_model,
            "messages": messages,
            "temperature": 0.2
        }));

    if let Some(key) = api_key {
        if !key.trim().is_empty() {
            req = req.bearer_auth(key.trim());
        }
    }

    let resp = req.send().await.map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("LLM API error ({}): {}", status, body));
    }

    let data: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
    let content = data
        .get("choices")
        .and_then(|c| c.get(0))
        .and_then(|m| m.get("message"))
        .and_then(|t| t.get("content"))
        .and_then(|s| s.as_str())
        .unwrap_or("")
        .to_string();
    Ok(content)
}

pub async fn generate_completion_stream<F>(
    base_url: &str,
    api_key: Option<&str>,
    model_id: &str,
    messages: Vec<ChatMessage>,
    cancel_flag: std::sync::Arc<std::sync::atomic::AtomicBool>,
    mut on_chunk: F,
) -> Result<String, String>
where
    F: FnMut(&str),
{
    use futures_util::StreamExt;
    use std::sync::atomic::Ordering;

    let clean_model = model_id.trim();
    if clean_model.is_empty() {
        return Err("No model selected. Open Settings and pick a model first.".into());
    }

    let endpoint = format!("{}/chat/completions", base_url.trim_end_matches('/'));
    let client = reqwest::Client::new();
    let mut req = client
        .post(&endpoint)
        .header("HTTP-Referer", "https://gris.local")
        .header("X-Title", "GRIS Desktop")
        .json(&json!({
            "model": clean_model,
            "messages": messages,
            "temperature": 0.2,
            "stream": true
        }));

    if let Some(key) = api_key {
        if !key.trim().is_empty() {
            req = req.bearer_auth(key.trim());
        }
    }

    let resp = req
        .send()
        .await
        .map_err(|e| format!("Network error reaching {}: {}", endpoint, e))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("LLM API error ({}): {}", status, body));
    }

    let content_type = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_lowercase();

    // Graceful fallback if provider ignores stream=true and returns JSON
    if content_type.contains("application/json") {
        let data: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
        let text = data
            .get("choices")
            .and_then(|c| c.get(0))
            .and_then(|m| m.get("message"))
            .and_then(|t| t.get("content"))
            .and_then(|s| s.as_str())
            .unwrap_or("")
            .to_string();
        if !text.is_empty() {
            on_chunk(&text);
        }
        return Ok(text);
    }

    let mut full = String::new();
    let mut buffer = String::new();
    let mut stream = resp.bytes_stream();

    while let Some(item) = stream.next().await {
        if cancel_flag.load(Ordering::Relaxed) {
            break;
        }
        let bytes = item.map_err(|e| format!("Stream read error: {}", e))?;
        buffer.push_str(&String::from_utf8_lossy(&bytes));

        while let Some(nl_pos) = buffer.find('\n') {
            let line = buffer[..nl_pos].trim().to_string();
            buffer.drain(..=nl_pos);

            if line.is_empty() || line.starts_with(':') {
                continue;
            }
            if let Some(data_str) = line.strip_prefix("data:") {
                let payload = data_str.trim();
                if payload == "[DONE]" {
                    return Ok(full);
                }
                if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(payload) {
                    if let Some(delta) = parsed
                        .get("choices")
                        .and_then(|c| c.get(0))
                        .and_then(|d| d.get("delta"))
                        .and_then(|c| c.get("content"))
                        .and_then(|s| s.as_str())
                    {
                        if !delta.is_empty() {
                            full.push_str(delta);
                            on_chunk(delta);
                        }
                    }
                }
            }
        }
    }

    Ok(full)
}

pub async fn fetch_models(base_url: &str, api_key: Option<&str>) -> Result<Vec<ModelInfo>, String> {
    let trimmed_base = base_url.trim_end_matches('/');
    if trimmed_base.is_empty() {
        return Err("Provider base URL is empty.".into());
    }

    let endpoint = format!("{}/models", trimmed_base);
    let client = reqwest::Client::new();
    let mut req = client
        .get(&endpoint)
        .header("HTTP-Referer", "https://gris.local")
        .header("X-Title", "GRIS Desktop");

    if let Some(key) = api_key {
        if !key.trim().is_empty() {
            req = req.bearer_auth(key.trim());
        }
    }

    let resp = req.send().await.map_err(|e| format!("Failed to reach {}: {}", endpoint, e))?;
    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("Model list error ({}): {}", status, body));
    }

    let json: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| format!("Invalid model list response: {}", e))?;

    let is_local = trimmed_base.contains("localhost") || trimmed_base.contains("127.0.0.1");
    let is_groq = trimmed_base.contains("groq.com");
    let is_gemini = trimmed_base.contains("generativelanguage.googleapis.com");

    let arr = json
        .get("data")
        .and_then(|d| d.as_array())
        .or_else(|| json.get("models").and_then(|m| m.as_array()));

    let mut models: Vec<ModelInfo> = arr
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    let id = item
                        .get("id")
                        .or_else(|| item.get("name"))
                        .and_then(|v| v.as_str())?
                        .to_string();
                    let name = item
                        .get("name")
                        .and_then(|v| v.as_str())
                        .unwrap_or(&id)
                        .to_string();
                    let context_length = item
                        .get("context_length")
                        .or_else(|| item.get("context_window"))
                        .and_then(|v| v.as_u64());

                    let pricing = item.get("pricing");
                    let prompt_val = pricing.and_then(|p| p.get("prompt"));
                    let completion_val = pricing.and_then(|p| p.get("completion"));

                    let id_lower = id.to_lowercase();
                    let pricing_is_free = pricing.is_some()
                        && is_zero_price(prompt_val)
                        && is_zero_price(completion_val);

                    let is_free = is_local
                        || id_lower.contains(":free")
                        || pricing_is_free
                        || (is_groq && !id_lower.contains("whisper"))
                        || (is_gemini && id_lower.contains("flash"));

                    Some(ModelInfo {
                        id,
                        name,
                        is_free,
                        context_length,
                        pricing_prompt: price_to_string(prompt_val),
                        pricing_completion: price_to_string(completion_val),
                    })
                })
                .collect()
        })
        .unwrap_or_default();

    models.sort_by(|a, b| b.is_free.cmp(&a.is_free).then_with(|| a.id.cmp(&b.id)));
    Ok(models)
}
