use super::{request::COMPACTION_PREFIX, runner::Turn};
use crate::proxy_service::{serialize_sse_event, UpstreamByteStream};
use async_stream::stream;
use axum::body::Bytes;
use serde_json::{json, Value};

pub(super) fn translate(
    mut turn: Turn,
    model: String,
    requested: String,
    compact: bool,
) -> UpstreamByteStream {
    Box::pin(stream! {
        let mut response = Response::new(model, compact);
        let initial = response.body("in_progress");
        yield Ok(response.event("response.created", json!({"response":initial})));
        let mut matched_model = false;
        loop {
            match turn.next().await {
                Ok(event) if event["event"] == "init" => {
                    if event["init"]["model"] != requested {
                        yield Ok(response.failed("Antigravity did not select the requested model."));
                        return;
                    }
                    matched_model = true;
                }
                Ok(event) if event["event"] == "step_update" && !compact => {
                    let step = &event["step_update"];
                    if step["step_type"] == "agent_response" {
                        if let Some(text) = step["text_delta"].as_str().filter(|text| !text.is_empty()) {
                            for delta in response.delta(text) {
                                yield Ok(delta);
                            }
                        }
                    }
                }
                Ok(event) if event["event"] == "result" => {
                    let result = &event["result"];
                    if !matched_model || result["status"] != "SUCCESS" {
                        let message = result["error"].as_str().or_else(|| result["message"].as_str())
                            .unwrap_or("Antigravity did not complete the turn. Check the agy sign-in and the requested model's availability.");
                        yield Ok(response.failed(message));
                        return;
                    }
                    for event in response.finish(result) {
                        yield Ok(event);
                    }
                    return;
                }
                Ok(_) => {}
                Err(message) => {
                    yield Ok(response.failed(&message));
                    return;
                }
            }
        }
    })
}

struct Response {
    id: String,
    item_id: String,
    model: String,
    created_at: i64,
    sequence: u64,
    compact: bool,
    started: bool,
    text: String,
    output: Vec<Value>,
    usage: Value,
}

impl Response {
    fn new(model: String, compact: bool) -> Self {
        Self {
            id: format!("resp_agy_{}", uuid::Uuid::new_v4().simple()),
            item_id: format!("msg_agy_{}", uuid::Uuid::new_v4().simple()),
            model,
            compact,
            created_at: crate::utils::now_unix_seconds(),
            sequence: 0,
            started: false,
            text: String::new(),
            output: Vec::new(),
            usage: Value::Null,
        }
    }

    fn event(&mut self, kind: &str, mut data: Value) -> Bytes {
        data["type"] = json!(kind);
        data["sequence_number"] = json!(self.sequence);
        self.sequence += 1;
        serialize_sse_event(Some(kind), &data.to_string())
    }

    fn body(&self, status: &str) -> Value {
        json!({
            "id":self.id,"object":"response","created_at":self.created_at,"model":self.model,
            "status":status,"output":self.output,"usage":self.usage,
            "error":null,"incomplete_details":null
        })
    }

    fn delta(&mut self, text: &str) -> Vec<Bytes> {
        let mut events = Vec::new();
        if !self.started {
            self.started = true;
            let item = self.message("in_progress", Vec::new());
            events.push(self.event(
                "response.output_item.added",
                json!({"output_index":0,"item":item}),
            ));
            events.push(self.event(
                "response.content_part.added",
                json!({
                    "output_index":0,"content_index":0,"item_id":self.item_id,"part":text_part("")
                }),
            ));
        }
        self.text.push_str(text);
        events.push(self.event(
            "response.output_text.delta",
            json!({
                "output_index":0,"content_index":0,"item_id":self.item_id,"delta":text,
            }),
        ));
        events
    }

    fn finish(&mut self, result: &Value) -> Vec<Bytes> {
        self.usage = usage(&result["usage"]);
        let final_text = result["response"].as_str().unwrap_or(&self.text).to_owned();
        if final_text.trim().is_empty() {
            return vec![self.failed("Antigravity returned no answer.")];
        }
        let mut events = Vec::new();
        let item = if self.compact {
            let item = json!({
                "id":self.item_id,"type":"compaction","encrypted_content":format!("{COMPACTION_PREFIX}{final_text}"),
            });
            events.push(self.event(
                "response.output_item.added",
                json!({"output_index":0,"item":item}),
            ));
            item
        } else {
            if let Some(suffix) = final_text
                .strip_prefix(&self.text)
                .filter(|text| !text.is_empty())
            {
                events.extend(self.delta(suffix));
            }
            let part = text_part(&final_text);
            events.push(self.event(
                "response.output_text.done",
                json!({
                    "output_index":0,"content_index":0,"item_id":self.item_id,"text":final_text
                }),
            ));
            events.push(self.event(
                "response.content_part.done",
                json!({
                    "output_index":0,"content_index":0,"item_id":self.item_id,"part":part
                }),
            ));
            self.message("completed", vec![part])
        };
        events.push(self.event(
            "response.output_item.done",
            json!({"output_index":0,"item":item}),
        ));
        self.output.push(item);
        let response = self.body("completed");
        events.push(self.event("response.completed", json!({"response":response})));
        events
    }

    fn failed(&mut self, message: &str) -> Bytes {
        let mut response = self.body("failed");
        response["error"] = json!({"code":"antigravity_failed","message":message});
        self.event("response.failed", json!({"response":response}))
    }

    fn message(&self, status: &str, content: Vec<Value>) -> Value {
        json!({
            "id":self.item_id,"type":"message","role":"assistant","status":status,"content":content
        })
    }
}

fn text_part(text: &str) -> Value {
    json!({"type":"output_text","text":text,"annotations":[]})
}

fn usage(usage: &Value) -> Value {
    if !usage.is_object() {
        return Value::Null;
    }
    let input = usage["input_tokens"].as_u64().unwrap_or(0);
    let output = usage["output_tokens"].as_u64().unwrap_or(0);
    let cached = usage["cache_read_input_tokens"].as_u64().unwrap_or(0);
    let reasoning = usage["thinking_tokens"].as_u64().unwrap_or(0);
    json!({
        "input_tokens":input,"input_tokens_details":{"cached_tokens":cached},
        "output_tokens":output,"output_tokens_details":{"reasoning_tokens":reasoning},
        "total_tokens":input + output
    })
}
