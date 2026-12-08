use crate::domain::{Config, MAX_MESSAGE, validate_endpoint};
use openidea_plugin::{Error, HttpRequest, host};
use serde_json::{Value, json};

const MAX_WIRE: usize = 2 * 1024 * 1024;

pub enum Transport {
    Codex {
        child: host::Child,
        parser: CodexOutput,
    },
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
        project: &host::Project,
        candidate_key: Option<&str>,
    ) -> Result<Self, Error> {
        if backend == "codex" {
            let child = host::start_stream(
                &codex_command(&config.model),
                Some(project),
                Some(host::ProcessOptions {
                    max_output_bytes: Some(MAX_WIRE as u32),
                    buffer_bytes: Some(256 * 1024),
                }),
            )?;
            child.write(&format!("{system}\n\n{user}"))?;
            child.close_stdin()?;
            Ok(Self::Codex {
                child,
                parser: CodexOutput::default(),
            })
        } else {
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
            if candidate_key.is_some_and(|key| {
                key.is_empty()
                    || key.len() > 8192
                    || key.chars().any(char::is_control)
                    || key.contains("{{")
            }) {
                return Err("API Key 格式无效".into());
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
            Self::Codex { child, parser } => {
                let chunk = child.poll(64 * 1024)?;
                parser.push(&chunk.stdout)?;
                // stderr can include local paths or credentials. Never render raw child output.
                if let Some(status) = chunk.status {
                    if status != 0 {
                        return Err(format!("Codex 退出（状态 {status}）。请检查 CLI 版本、登录状态及网络；插件不会发起登录或退出账号").into());
                    }
                    return parser.finish().map(Some);
                }
                Ok(None)
            }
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

    pub fn preview(&self) -> &str {
        match self {
            Self::Codex { parser, .. } => &parser.message,
            Self::Api { parser, .. } => &parser.text,
        }
    }

    pub fn cancel(&self) {
        match self {
            Self::Codex { child, .. } => {
                let _ = child.kill();
            }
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

pub fn codex_command(model: &str) -> host::Command {
    // Reuse CODEX_HOME auth while ignoring user config; explicitly disable coding tools.
    // System/managed configuration remains governed by the installed CLI.
    let mut cmd = host::Command::new("codex").args([
        "exec",
        "--json",
        "--ephemeral",
        "--ignore-user-config",
        "--skip-git-repo-check",
        "--sandbox",
        "read-only",
        "--color",
        "never",
        "-c",
        "approval_policy=\"never\"",
        "-c",
        "project_doc_max_bytes=0",
        "-c",
        "web_search=\"disabled\"",
        "-c",
        "features.shell_tool=false",
        "-c",
        "features.unified_exec=false",
        "-c",
        "features.apps=false",
        "-c",
        "features.hooks=false",
        "-c",
        "features.skip_host_skill_discovery=true",
        "-c",
        "features.skill_search=false",
        "-c",
        "model_reasoning_effort=\"low\"",
    ]);
    if !model.trim().is_empty() {
        cmd = cmd.args(["--model", model.trim()]);
    }
    cmd.arg("-")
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

#[derive(Default)]
pub struct CodexOutput {
    buffer: String,
    bytes: usize,
    message: String,
    completed: bool,
}

impl CodexOutput {
    pub fn push(&mut self, text: &str) -> Result<(), Error> {
        self.bytes += text.len();
        if self.bytes > MAX_WIRE {
            return Err("Codex 输出超过限制".into());
        }
        self.buffer.push_str(text);
        while let Some(end) = self.buffer.find('\n') {
            let line = self.buffer[..end].to_owned();
            self.buffer.drain(..=end);
            self.line(&line)?;
        }
        Ok(())
    }
    fn line(&mut self, line: &str) -> Result<(), Error> {
        if line.trim().is_empty() {
            return Ok(());
        }
        let value: Value = serde_json::from_str(line).map_err(|_| {
            Error::Invalid("Codex 未返回合法 JSONL，请使用支持 codex exec --json 的 CLI".into())
        })?;
        match value["type"].as_str() {
            Some("item.completed") if value["item"]["type"] == "agent_message" => {
                self.message = value["item"]["text"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned();
                if self.message.len() > MAX_MESSAGE {
                    return Err("Codex 提交信息超过限制".into());
                }
            }
            Some("turn.completed") => self.completed = true,
            Some("turn.failed" | "error") => {
                return Err(
                    "Codex 生成失败，请检查已有登录、模型权限与网络（未执行重新登录）".into(),
                );
            }
            _ => {}
        }
        Ok(())
    }
    pub fn finish(&mut self) -> Result<String, Error> {
        let rest = std::mem::take(&mut self.buffer);
        self.line(&rest)?;
        if !self.completed {
            return Err("Codex 未完成本次生成，已丢弃不完整输出".into());
        }
        crate::domain::clean_message(&self.message)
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
    fn codex_chunked_jsonl_selects_final_message() {
        let mut p = CodexOutput::default();
        let data = "{\"type\":\"item.completed\",\"item\":{\"type\":\"reasoning\",\"text\":\"private\"}}\n{\"type\":\"item.completed\",\"item\":{\"type\":\"agent_message\",\"text\":\"[invented] feat: update\"}}\n{\"type\":\"turn.completed\"}";
        for part in data.as_bytes().chunks(7) {
            p.push(std::str::from_utf8(part).unwrap()).unwrap();
        }
        assert_eq!(p.finish().unwrap(), "feat: update");
    }
    #[test]
    fn partial_codex_result_is_not_success() {
        let mut p = CodexOutput::default();
        p.push("{\"type\":\"item.completed\",\"item\":{\"type\":\"agent_message\",\"text\":\"feat: x\"}}\n").unwrap();
        assert!(p.finish().is_err());
    }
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
    #[test]
    fn codex_command_cannot_log_out_or_mutate_repository() {
        let cmd = codex_command("gpt-6-astra");
        assert_eq!(cmd.program, "codex");
        assert!(cmd.args.contains(&"read-only".into()));
        assert!(cmd.args.contains(&"--ignore-user-config".into()));
        assert!(!cmd.args.iter().any(|a| a == "login"
            || a == "logout"
            || a == "--dangerously-bypass-approvals-and-sandbox"));
        assert_eq!(cmd.args.last().unwrap(), "-");
    }
}
