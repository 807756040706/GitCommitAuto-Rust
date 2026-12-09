use crate::domain::{Config, MAX_MESSAGE, validate_api_key, validate_endpoint};
use openidea_plugin::{Error, HttpRequest, host};
use serde_json::{Value, json};

const MAX_WIRE: usize = 2 * 1024 * 1024;

pub enum Transport {
    Api {
        stream: host::ResponseStream,
        parser: ApiOutput,
    },
}

impl Transport {
    pub fn start(
        backend: &str,
        config: &Config,
        system: &str,
        user: &str,
        project: &host::Project,
    ) -> Result<Self, Error> {
        Self::start_with_key(backend, config, system, user, project, None)
    }

    /// A candidate key is used only for this request; it never enters plugin storage.
    pub fn start_with_key(
        backend: &str,
        config: &Config,
        system: &str,
        user: &str,
        _project: &host::Project,
        candidate_key: Option<&str>,
    ) -> Result<Self, Error> {
        if backend != "api" {
            return Err("仅支持自定义 API".into());
        }
        {
            validate_endpoint(&config.endpoint)?;
            if config.model.trim().is_empty() {
                return Err("请在插件设置中填写 API 模型".into());
            }
            let secret = if config.secret.is_empty() {
                format!("api-{backend}")
            } else {
                config.secret.clone()
            };
            if candidate_key.is_none() && !host::secret_is_set(&secret) {
                return Err("请在插件设置的 API 配置中保存对应的 API Key".into());
            }
            if let Some(key) = candidate_key {
                validate_api_key(key)?;
            }
            let authorization = candidate_key.map_or_else(
                || format!("Bearer {{{{secret:{secret}}}}}"),
                |key| format!("Bearer {key}"),
            );
            let mut req = HttpRequest::post(
                &config.endpoint,
                serde_json::to_vec(&api_request_body(config, system, user))
                    .map_err(|_| Error::Invalid("无法编码 API 请求".into()))?,
            )
            .header("Content-Type", "application/json")
            .header("Authorization", &authorization);
            req.timeout_ms = Some(30_000);
            let stream = host::fetch_stream(&req)?;
            if !(200..300).contains(&stream.status()) {
                return Err(http_error(stream.status()));
            }
            let json_response = stream.headers().iter().any(|(k, v)| {
                k.eq_ignore_ascii_case("content-type")
                    && v.to_ascii_lowercase().contains("application/json")
            });
            Ok(Self::Api {
                stream,
                parser: ApiOutput::new(json_response),
            })
        }
    }

    /// Reads one bounded chunk without blocking the host's event queue.
    pub fn poll(&mut self) -> Result<Option<String>, Error> {
        match self {
            Self::Api { stream, parser } => {
                // Drain arrived chunks within a bounded budget; never manufacture text or wait for a token.
                for _ in 0..8 {
                    let chunk = stream.read(16 * 1024, 0)?;
                    parser.push(&chunk.bytes)?;
                    if chunk.done || parser.done {
                        return parser.finish().map(Some);
                    }
                    if chunk.bytes.is_empty() {
                        break;
                    }
                }
                Ok(None)
            }
        }
    }

    /// Wait for the next real transport chunk, returning immediately on arrival.
    /// The timeout is an idle cancellation checkpoint, never a typing delay.
    pub fn receive(&mut self) -> Result<Option<String>, Error> {
        match self {
            Self::Api { stream, parser } => {
                let chunk = stream.read(16 * 1024, 40)?;
                parser.push(&chunk.bytes)?;
                if chunk.done || parser.done {
                    parser.finish().map(Some)
                } else {
                    Ok(None)
                }
            }
        }
    }

    pub fn preview(&self) -> &str {
        match self {
            Self::Api { parser, .. } => &parser.text,
        }
    }

    pub fn cancel(&self) {
        match self {
            Self::Api { stream, .. } => stream.close(),
        }
    }
}

fn api_request_body(config: &Config, system: &str, user: &str) -> Value {
    let mut body = json!({
        "model":config.model,"stream":true,
        "messages":[{"role":"system","content":system},{"role":"user","content":user}]
    });
    let host = url::Url::parse(&config.endpoint)
        .ok()
        .and_then(|u| u.host_str().map(str::to_owned))
        .unwrap_or_default();
    // Use each service's documented switch; unknown compatible APIs may reject foreign parameters.
    if host == "dashscope.aliyuncs.com"
        || host.ends_with(".maas.aliyuncs.com")
        || host.ends_with(".dashscope.aliyuncs.com")
    {
        body["enable_thinking"] = json!(false);
    } else if host == "api.deepseek.com" {
        body["thinking"] = json!({"type":"disabled"});
    }
    body
}

pub fn http_error(status: u16) -> Error {
    let hint = match status {
        401 | 403 => "API Key 无效或没有权限",
        429 => "请求限流或额度不足",
        500..=599 => "模型服务暂时不可用",
        _ => "请检查 Endpoint、模型名称和服务配置",
    };
    format!("API 请求失败（HTTP {status}）：{hint}").into()
}

#[cfg(test)]
mod thinking_tests {
    use super::*;
    #[test]
    fn disables_thinking_using_the_services_own_protocol() {
        let mut config = Config {
            language: "zh".into(),
            model: "qwen-flash".into(),
            endpoint:
                "https://llm-test.cn-beijing.maas.aliyuncs.com/compatible-mode/v1/chat/completions"
                    .into(),
            prompt: String::new(),
            auto_copy: false,
            secret: String::new(),
        };
        let body = api_request_body(&config, "system", "user");
        assert_eq!(body["enable_thinking"], false);
        assert_eq!(body["stream"], true);
        config.endpoint = "https://api.deepseek.com/chat/completions".into();
        assert_eq!(
            api_request_body(&config, "system", "user")["thinking"]["type"],
            "disabled"
        );
        config.endpoint = "https://api.openai.com/v1/chat/completions".into();
        assert!(
            api_request_body(&config, "system", "user")
                .get("enable_thinking")
                .is_none()
        );
    }
}

pub struct ApiOutput {
    parser: openidea_plugin::sse::Parser,
    json_response: bool,
    body: Vec<u8>,
    text: String,
    bytes: usize,
    done: bool,
    stopped: bool,
}
impl ApiOutput {
    pub fn new(json_response: bool) -> Self {
        Self {
            parser: openidea_plugin::sse::Parser::new(),
            json_response,
            body: vec![],
            text: String::new(),
            bytes: 0,
            done: false,
            stopped: false,
        }
    }
    pub fn push(&mut self, bytes: &[u8]) -> Result<(), Error> {
        self.bytes += bytes.len();
        if self.bytes > MAX_WIRE {
            return Err("API 响应超过限制".into());
        }
        if self.json_response {
            self.body.extend_from_slice(bytes);
            return Ok(());
        }
        for event in self.parser.push(bytes) {
            if event.data.trim() == "[DONE]" {
                self.done = true;
                continue;
            }
            let value: Value = serde_json::from_str(&event.data)
                .map_err(|_| Error::Invalid("模型返回了无效流式响应".into()))?;
            if value.get("error").is_some() {
                return Err("模型服务报告生成错误，请检查服务配置".into());
            }
            let Some(choice) = value["choices"].as_array().and_then(|v| v.first()) else {
                continue;
            };
            if let Some(content) = choice["delta"]["content"].as_str() {
                self.text.push_str(content);
            }
            if self.text.len() > MAX_MESSAGE {
                return Err("API 提交信息超过限制".into());
            }
            match choice["finish_reason"].as_str() {
                Some("stop") => self.stopped = true,
                Some(_) => return Err("模型输出被截断、过滤或包含工具调用，未填入提交信息".into()),
                None => {}
            }
        }
        Ok(())
    }
    pub fn finish(&mut self) -> Result<String, Error> {
        if self.json_response {
            let value: Value = serde_json::from_slice(&self.body)
                .map_err(|_| Error::Invalid("模型返回了无效 JSON".into()))?;
            let choice = &value["choices"][0];
            if value.get("error").is_some() || choice["finish_reason"].as_str() != Some("stop") {
                return Err("模型未完整生成提交信息".into());
            }
            self.text = choice["message"]["content"]
                .as_str()
                .unwrap_or_default()
                .to_owned();
        } else if !self.stopped {
            return Err("流式响应提前结束，未填入不完整提交信息".into());
        }
        crate::domain::clean_message(&self.text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stream_handles_utf8_split_and_done() {
        let mut p = ApiOutput::new(false);
        let data = "data: {\"choices\":[{\"delta\":{\"content\":\"feat: 中文\"},\"finish_reason\":null}]}\r\n\r\ndata: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n";
        for b in data.as_bytes() {
            p.push(&[*b]).unwrap();
        }
        assert_eq!(p.finish().unwrap(), "feat: 中文");
    }
    #[test]
    fn dropped_or_truncated_stream_is_rejected() {
        let mut p = ApiOutput::new(false);
        p.push(b"data: {\"choices\":[{\"delta\":{\"content\":\"feat: x\"}}]}\n\n")
            .unwrap();
        assert!(p.finish().is_err());
        assert!(
            p.push(b"data: {\"choices\":[{\"finish_reason\":\"length\"}]}\n\n")
                .is_err()
        );
    }
    #[test]
    fn supports_nonstreaming_fallback() {
        let mut p = ApiOutput::new(true);
        p.push(br#"{"choices":[{"message":{"content":"fix: x"},"finish_reason":"stop"}]}"#)
            .unwrap();
        assert_eq!(p.finish().unwrap(), "fix: x");
    }
}
