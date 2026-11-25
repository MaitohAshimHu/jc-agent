use std::{collections::BTreeMap, time::Duration};

use anyhow::{bail, ensure, Context, Result};
use futures_util::StreamExt;
use reqwest::{header::CONTENT_TYPE, Client, RequestBuilder, Response, StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::types::{
    ChatCompletionRequest, ChatCompletionResponse, FunctionCall, Message, ToolCall, ToolDefinition,
    Usage,
};
use crate::storage::db::ModelConfig;

#[derive(Debug, Default, Clone)]
pub struct LlmClient {
    http: Client,
}

impl LlmClient {
    pub async fn fetch_available_models(base_url: &str, api_key: &str) -> Result<Vec<String>> {
        let url = endpoint(base_url, "models");
        let http = Client::builder().build()?;
        let result = async {
            with_api_key(http.get(url), api_key)
                .timeout(Duration::from_secs(10))
                .send()
                .await?
                .error_for_status()?
                .json::<ModelList>()
                .await
        }
        .await;

        let Ok(response) = result else {
            return Ok(Vec::new());
        };
        let mut ids: Vec<_> = response.data.into_iter().map(|model| model.id).collect();
        ids.sort_unstable();
        Ok(ids)
    }

    pub async fn chat_completion(
        &self,
        model: &ModelConfig,
        api_key: &str,
        messages: &[Message],
        tools: &[ToolDefinition],
    ) -> Result<(Message, Option<Usage>)> {
        let payload = ChatCompletionRequest {
            model: &model.model_id,
            messages,
            tools,
        };
        let response = self.chat_request(model, api_key, &payload).await?;
        decode_completion(response).await
    }

    pub async fn chat_completion_stream(
        &self,
        model: &ModelConfig,
        api_key: &str,
        messages: &[Message],
        tools: &[ToolDefinition],
        on_delta: &mut (impl FnMut(&str) + Send),
    ) -> Result<(Message, Option<Usage>)> {
        let payload = StreamingRequest {
            chat: ChatCompletionRequest {
                model: &model.model_id,
                messages,
                tools,
            },
            stream: true,
            stream_options: StreamOptions {
                include_usage: true,
            },
        };
        let response = self.chat_request(model, api_key, &payload).await?;
        if matches!(
            response.status(),
            StatusCode::BAD_REQUEST | StatusCode::UNPROCESSABLE_ENTITY
        ) {
            return self.chat_completion(model, api_key, messages, tools).await;
        }
        let response = response
            .error_for_status()
            .context("Chat completion endpoint returned an HTTP error")?;
        let media_type = response
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.split(';').next())
            .unwrap_or_default()
            .trim();
        if !media_type.eq_ignore_ascii_case("text/event-stream") {
            // Providers may ignore the streaming flags and already return the complete JSON reply.
            return decode_completion(response).await;
        }

        let mut stream = response.bytes_stream();
        let mut parser = CompletionStream::default();
        while let Some(bytes) = stream.next().await {
            if parser.feed(
                &bytes.context("Could not read the chat completion stream")?,
                on_delta,
            )? {
                return parser.finish();
            }
        }
        parser.feed(b"\n\n", on_delta)?;
        parser.finish()
    }

    async fn chat_request(
        &self,
        model: &ModelConfig,
        api_key: &str,
        payload: &impl Serialize,
    ) -> Result<Response> {
        with_api_key(
            self.http
                .post(endpoint(&model.base_url, "chat/completions")),
            api_key,
        )
        .json(payload)
        .timeout(Duration::from_secs(120))
        .send()
        .await
        .context("Chat completion request failed")
    }
}

async fn decode_completion(response: Response) -> Result<(Message, Option<Usage>)> {
    let response = response
        .error_for_status()
        .context("Chat completion endpoint returned an HTTP error")?
        .json::<ChatCompletionResponse>()
        .await
        .context("Could not decode the chat completion response")?;
    let message = response
        .choices
        .into_iter()
        .next()
        .context("Chat completion response contained no choices")?
        .message;
    Ok((message, response.usage))
}

#[derive(Serialize)]
struct StreamingRequest<'a> {
    #[serde(flatten)]
    chat: ChatCompletionRequest<'a>,
    stream: bool,
    stream_options: StreamOptions,
}

#[derive(Serialize)]
struct StreamOptions {
    include_usage: bool,
}

#[derive(Deserialize)]
struct StreamChunk {
    #[serde(default)]
    choices: Vec<StreamChoice>,
    usage: Option<Usage>,
    error: Option<Value>,
}

#[derive(Deserialize)]
struct StreamChoice {
    delta: Option<StreamDelta>,
    finish_reason: Option<String>,
}

#[derive(Deserialize)]
struct StreamDelta {
    content: Option<String>,
    tool_calls: Option<Vec<ToolDelta>>,
}

#[derive(Deserialize)]
struct ToolDelta {
    index: usize,
    id: Option<String>,
    r#type: Option<String>,
    function: Option<FunctionDelta>,
}

#[derive(Deserialize)]
struct FunctionDelta {
    name: Option<String>,
    arguments: Option<String>,
}

#[derive(Default)]
struct PendingTool {
    id: String,
    kind: Option<String>,
    name: String,
    arguments: String,
}

#[derive(Default)]
struct CompletionStream {
    pending_bytes: Vec<u8>,
    event_data: Vec<u8>,
    content: String,
    tools: BTreeMap<usize, PendingTool>,
    usage: Option<Usage>,
    saw_choice: bool,
    finished: bool,
    done: bool,
}

impl CompletionStream {
    fn feed(&mut self, bytes: &[u8], on_delta: &mut impl FnMut(&str)) -> Result<bool> {
        let mut buffer = std::mem::take(&mut self.pending_bytes);
        buffer.extend_from_slice(bytes);
        let mut lines = buffer.split_inclusive(|byte| *byte == b'\n');
        for line in &mut lines {
            let Some(line) = line.strip_suffix(b"\n") else {
                self.pending_bytes.extend_from_slice(line);
                break;
            };
            let line = line.strip_suffix(b"\r").unwrap_or(line);
            if line.is_empty() {
                self.dispatch(on_delta)?;
                if self.done {
                    return Ok(true);
                }
            } else if let Some(data) = line.strip_prefix(b"data:") {
                if !self.event_data.is_empty() {
                    self.event_data.push(b'\n');
                }
                self.event_data
                    .extend_from_slice(data.strip_prefix(b" ").unwrap_or(data));
            }
        }
        Ok(false)
    }

    fn dispatch(&mut self, on_delta: &mut impl FnMut(&str)) -> Result<()> {
        if self.event_data.is_empty() {
            return Ok(());
        }
        let data = std::mem::take(&mut self.event_data);
        if data == b"[DONE]" {
            self.done = true;
            return Ok(());
        }
        let chunk: StreamChunk = serde_json::from_slice(&data)
            .context("Could not decode a chat completion stream event")?;
        if let Some(error) = chunk.error {
            bail!("Chat completion stream returned an error: {error}");
        }
        if let Some(usage) = chunk.usage {
            self.usage = Some(usage);
        }
        let Some(choice) = chunk.choices.into_iter().next() else {
            return Ok(());
        };
        self.saw_choice = true;
        if let Some(delta) = choice.delta {
            if let Some(text) = delta.content.filter(|text| !text.is_empty()) {
                self.content.push_str(&text);
                on_delta(&text);
            }
            for delta in delta.tool_calls.unwrap_or_default() {
                let tool = self.tools.entry(delta.index).or_default();
                tool.id.push_str(delta.id.as_deref().unwrap_or_default());
                if let Some(kind) = delta.r#type {
                    tool.kind = Some(kind);
                }
                if let Some(function) = delta.function {
                    tool.name
                        .push_str(function.name.as_deref().unwrap_or_default());
                    tool.arguments
                        .push_str(function.arguments.as_deref().unwrap_or_default());
                }
            }
        }
        if let Some(reason) = choice.finish_reason {
            ensure!(
                !matches!(reason.as_str(), "length" | "content_filter") || self.tools.is_empty(),
                "Tool call was cut off by the provider"
            );
            self.finished = true;
        }
        Ok(())
    }

    fn finish(self) -> Result<(Message, Option<Usage>)> {
        ensure!(
            self.saw_choice,
            "Chat completion stream contained no choices"
        );
        ensure!(
            self.done || self.finished,
            "Chat completion stream ended before a finish event"
        );
        let tools = self
            .tools
            .into_values()
            .map(|tool| {
                ensure!(
                    !tool.id.is_empty() && !tool.name.is_empty(),
                    "Incomplete streamed tool call"
                );
                Ok(ToolCall {
                    id: tool.id,
                    r#type: tool.kind.unwrap_or_else(|| "function".into()),
                    function: FunctionCall {
                        name: tool.name,
                        arguments: tool.arguments,
                    },
                })
            })
            .collect::<Result<Vec<_>>>()?;
        Ok((
            Message {
                role: "assistant".into(),
                content: (!self.content.is_empty()).then_some(self.content),
                tool_calls: (!tools.is_empty()).then_some(tools),
                tool_call_id: None,
            },
            self.usage,
        ))
    }
}

#[derive(Deserialize)]
struct ModelList {
    data: Vec<AvailableModel>,
}

#[derive(Deserialize)]
struct AvailableModel {
    id: String,
}

fn with_api_key(request: RequestBuilder, api_key: &str) -> RequestBuilder {
    if api_key.is_empty() {
        request
    } else {
        request.bearer_auth(api_key)
    }
}

fn endpoint(base_url: &str, path: &str) -> String {
    let base_url = base_url.trim();
    let target = base_url
        .strip_prefix('[')
        .and_then(|link| link.split_once("]("))
        .and_then(|(_, target)| target.strip_suffix(')'))
        .unwrap_or(base_url);
    let target = target.trim_matches(|c: char| {
        c.is_whitespace() || matches!(c, '[' | ']' | '(' | ')' | '<' | '>' | '`')
    });
    format!("{}/{path}", target.trim_end_matches('/'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sse_stream_joins_fragmented_text_and_interleaved_tool_calls() -> Result<()> {
        let wire = concat!(
            ": keepalive\r\n\r\n",
            "data: {\"choices\":[{\"delta\":{\"content\":\"café \"}}]}\r\n\r\n",
            "data: {\"choices\":[{\"delta\":{\"content\":\"ready\",\"tool_calls\":[",
            "{\"index\":1,\"id\":\"call_b\",\"function\":{\"name\":\"second\",\"arguments\":\"{\"}},",
            r#"{"index":0,"id":"call_","type":"function","function":{"name":"fir","arguments":"{\"x\":"}}"#,
            "]}}]}\n\n",
            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[",
            "{\"index\":0,\"id\":\"a\",\"function\":{\"name\":\"st\",\"arguments\":\"1}\"}},",
            "{\"index\":1,\"function\":{\"arguments\":\"}\"}}",
            "]},\"finish_reason\":\"tool_calls\"}]}\n\n",
            "data: {\"choices\":[],\n",
            "data: \"usage\":{\"prompt_tokens\":11,\"completion_tokens\":4,\"total_tokens\":15}}\n\n",
            "data: [DONE]\n\n"
        );
        let mut parser = CompletionStream::default();
        let mut deltas = Vec::new();
        for byte in wire.bytes() {
            if parser.feed(&[byte], &mut |chunk| deltas.push(chunk.to_owned()))? {
                break;
            }
        }
        assert_eq!(deltas, ["café ", "ready"]);
        let (reply, usage) = parser.finish()?;
        assert_eq!(reply.content.as_deref(), Some("café ready"));
        let tools = reply.tool_calls.unwrap();
        assert_eq!(
            (
                &*tools[0].id,
                &*tools[0].function.name,
                &*tools[0].function.arguments
            ),
            ("call_a", "first", r#"{"x":1}"#)
        );
        assert_eq!(
            (
                &*tools[1].id,
                &*tools[1].function.name,
                &*tools[1].function.arguments
            ),
            ("call_b", "second", "{}")
        );
        assert_eq!(usage.unwrap().total_tokens, 15);
        Ok(())
    }

    #[test]
    fn sse_rejects_truncated_or_incomplete_tool_calls() -> Result<()> {
        let mut parser = CompletionStream::default();
        parser.feed(
            b"data: {\"choices\":[{\"delta\":{\"content\":\"partial\"}}]}\n\n",
            &mut |_| {},
        )?;
        assert!(parser.finish().is_err());

        let mut parser = CompletionStream::default();
        parser.feed(b"data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0}]}}]}\n\ndata: [DONE]\n\n", &mut |_| {})?;
        assert!(parser.finish().is_err());
        Ok(())
    }

    #[test]
    fn endpoint_handles_pasted_markdown_and_trailing_slashes() {
        for base_url in [
            " https://example.test/v1/ ",
            "[ https://example.test/v1/ ]",
            "[Provider](https://example.test/v1/)",
        ] {
            assert_eq!(
                endpoint(base_url, "chat/completions"),
                "https://example.test/v1/chat/completions"
            );
        }
    }
}
