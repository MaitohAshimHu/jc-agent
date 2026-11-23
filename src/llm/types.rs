use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Message {
    pub role: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_calls: Option<Vec<ToolCall>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_call_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolCall {
    pub id: String,
    pub r#type: String,
    pub function: FunctionCall,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FunctionCall {
    pub name: String,
    pub arguments: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolDefinition {
    pub r#type: String,
    pub function: FunctionDef,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FunctionDef {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub parameters: Value,
}

#[derive(Debug, Serialize)]
pub struct ChatCompletionRequest<'a> {
    pub model: &'a str,
    pub messages: &'a [Message],
    #[serde(skip_serializing_if = "<[ToolDefinition]>::is_empty")]
    pub tools: &'a [ToolDefinition],
}

#[derive(Debug, Deserialize)]
pub struct ChatCompletionResponse {
    pub choices: Vec<ChatCompletionChoice>,
    pub usage: Option<Usage>,
}

#[derive(Debug, Deserialize)]
pub struct ChatCompletionChoice {
    pub message: Message,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct Usage {
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    pub total_tokens: u64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn chat_request_omits_empty_tools() -> serde_json::Result<()> {
        let messages = [Message {
            role: "user".into(),
            content: Some("What time is it?".into()),
            tool_calls: None,
            tool_call_id: None,
        }];
        let request = ChatCompletionRequest {
            model: "test-model",
            messages: &messages,
            tools: &[],
        };

        assert_eq!(
            serde_json::to_value(request)?,
            json!({
                "model": "test-model",
                "messages": [{"role": "user", "content": "What time is it?"}]
            })
        );
        Ok(())
    }

    #[test]
    fn chat_request_preserves_function_calls_and_tool_results() -> serde_json::Result<()> {
        let response: ChatCompletionResponse = serde_json::from_value(json!({
            "choices": [{"message": {
                "role": "assistant",
                "content": null,
                "tool_calls": [{
                    "id": "call_1",
                    "type": "function",
                    "function": {"name": "get_time", "arguments": "{}"}
                }]
            }}]
        }))?;
        let messages = [
            response.choices.into_iter().next().unwrap().message,
            Message {
                role: "tool".into(),
                content: Some("12:00 UTC".into()),
                tool_calls: None,
                tool_call_id: Some("call_1".into()),
            },
        ];
        let tools = [ToolDefinition {
            r#type: "function".into(),
            function: FunctionDef {
                name: "get_time".into(),
                description: Some("Get the current time".into()),
                parameters: json!({"type": "object", "properties": {}}),
            },
        }];

        assert_eq!(
            serde_json::to_value(ChatCompletionRequest {
                model: "test-model",
                messages: &messages,
                tools: &tools,
            })?,
            json!({
                "model": "test-model",
                "messages": [
                    {"role": "assistant", "tool_calls": [{
                        "id": "call_1",
                        "type": "function",
                        "function": {"name": "get_time", "arguments": "{}"}
                    }]},
                    {"role": "tool", "content": "12:00 UTC", "tool_call_id": "call_1"}
                ],
                "tools": [{
                    "type": "function",
                    "function": {
                        "name": "get_time",
                        "description": "Get the current time",
                        "parameters": {"type": "object", "properties": {}}
                    }
                }]
            })
        );
        Ok(())
    }
}
