use crate::controlplane::{DeviceAuthorizer, Scope};
use crate::daemon::{DaemonError, DaemonHealth, DaemonStatus, RpcCommand, RpcEventFilter};
use crate::orchestration::Orchestrator;
use crate::orchestration::cli::Executor;
use crate::orchestration::command::{
    COMMAND_CHECKPOINT_ROLLBACK, COMMAND_DELEGATED_TASK_REQUEST, COMMAND_MESSAGE_DISPATCH,
    COMMAND_PROVIDER_SESSION_DETACH, COMMAND_PROVIDER_SWITCH, COMMAND_QUEUE_RESUME,
    COMMAND_QUEUED_MESSAGE_PROMOTE_TO_STEER, COMMAND_QUEUED_RUN_CANCEL, COMMAND_QUEUED_RUN_EDIT,
    COMMAND_QUEUED_RUN_REORDER, COMMAND_QUEUED_RUN_START, COMMAND_RUN_INTERRUPT,
    COMMAND_RUNTIME_REQUEST_RESPOND, COMMAND_SUBAGENT_STOP, COMMAND_THREAD_ACTIVE_REORDER,
    COMMAND_THREAD_ARCHIVE, COMMAND_THREAD_AUTO_SETTLE, COMMAND_THREAD_AUTO_SETTLE_SET,
    COMMAND_THREAD_CREATE, COMMAND_THREAD_DELETE, COMMAND_THREAD_FORK,
    COMMAND_THREAD_INTERACTION_MODE_SET, COMMAND_THREAD_MARK_UNREAD, COMMAND_THREAD_MERGE_BACK,
    COMMAND_THREAD_METADATA_UPDATE, COMMAND_THREAD_MODEL_SELECTION_SET, COMMAND_THREAD_PIN,
    COMMAND_THREAD_PIN_REORDER, COMMAND_THREAD_RUNTIME_MODE_SET, COMMAND_THREAD_SETTLE,
    COMMAND_THREAD_SNOOZE, COMMAND_THREAD_STOP, COMMAND_THREAD_TAG_SET, COMMAND_THREAD_UNARCHIVE,
    COMMAND_THREAD_UNPIN, COMMAND_THREAD_UNSETTLE, COMMAND_THREAD_UNSNOOZE, COMMAND_THREAD_VISIT,
    Command, CommandPayload,
};
use crate::orchestration::store::EventFilter;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::thread::{self, JoinHandle};
use std::time::Duration;

const MAX_HEADER_BYTES: usize = 64 * 1024;
const MAX_BODY_BYTES: usize = 4 * 1024 * 1024;
const SOCKET_IO_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, Deserialize)]
struct JsonRpcRequest {
    #[allow(dead_code)]
    #[serde(default)]
    jsonrpc: String,
    #[serde(default)]
    id: Value,
    #[serde(default)]
    method: String,
    #[serde(default)]
    params: Value,
}

#[derive(Debug, Serialize)]
struct JsonRpcResponse {
    jsonrpc: &'static str,
    id: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<JsonRpcError>,
}

#[derive(Debug, Serialize)]
struct JsonRpcError {
    code: i32,
    message: String,
}

struct ServerContext {
    authorizer: Arc<DeviceAuthorizer>,
    orchestrator: Arc<Orchestrator>,
    #[allow(dead_code)]
    executor: Arc<Executor>,
    status: Arc<RwLock<DaemonStatus>>,
}

pub struct DeviceHttpServer {
    bound_addr: SocketAddr,
    shutdown: Arc<AtomicBool>,
    accept_thread: Mutex<Option<JoinHandle<()>>>,
}

impl DeviceHttpServer {
    pub fn start(
        bind_addr: &str,
        authorizer: Arc<DeviceAuthorizer>,
        orchestrator: Arc<Orchestrator>,
        executor: Arc<Executor>,
        status: Arc<RwLock<DaemonStatus>>,
    ) -> Result<Self, DaemonError> {
        let listener = TcpListener::bind(bind_addr).map_err(DaemonError::Io)?;
        let bound_addr = listener.local_addr().map_err(DaemonError::Io)?;
        let shutdown = Arc::new(AtomicBool::new(false));

        let ctx = Arc::new(ServerContext {
            authorizer,
            orchestrator,
            executor,
            status,
        });
        let shutdown_clone = Arc::clone(&shutdown);

        let handle = thread::Builder::new()
            .name("r4code-daemon-http".to_string())
            .spawn(move || {
                for incoming in listener.incoming() {
                    if shutdown_clone.load(Ordering::SeqCst) {
                        break;
                    }
                    match incoming {
                        Ok(stream) => {
                            let ctx = Arc::clone(&ctx);
                            let _ = thread::Builder::new()
                                .name("r4code-daemon-conn".to_string())
                                .spawn(move || {
                                    handle_connection(stream, &ctx);
                                });
                        }
                        Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
                        Err(_) => {
                            if shutdown_clone.load(Ordering::SeqCst) {
                                break;
                            }
                            thread::sleep(Duration::from_millis(10));
                        }
                    }
                }
            })
            .map_err(DaemonError::Io)?;

        Ok(Self {
            bound_addr,
            shutdown,
            accept_thread: Mutex::new(Some(handle)),
        })
    }

    pub fn bound_addr(&self) -> SocketAddr {
        self.bound_addr
    }

    pub fn stop(&self) {
        if !self.shutdown.swap(true, Ordering::SeqCst) {
            // Wake the blocking accept() call cleanly.
            let wake_addr = if self.bound_addr.ip().is_unspecified() {
                SocketAddr::from(([127, 0, 0, 1], self.bound_addr.port()))
            } else {
                self.bound_addr
            };
            let _ = TcpStream::connect_timeout(&wake_addr, Duration::from_millis(200));
        }
        if let Some(handle) = self
            .accept_thread
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
        {
            let _ = handle.join();
        }
    }
}

impl Drop for DeviceHttpServer {
    fn drop(&mut self) {
        self.stop();
    }
}

struct HttpRequest {
    method: String,
    path: String,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

fn handle_connection(mut stream: TcpStream, ctx: &ServerContext) {
    let _ = stream.set_read_timeout(Some(SOCKET_IO_TIMEOUT));
    let _ = stream.set_write_timeout(Some(SOCKET_IO_TIMEOUT));

    let req = match read_http_request(&mut stream) {
        Ok(Some(req)) => req,
        Ok(None) => return,
        Err((status, msg)) => {
            let body = json!({ "error": "bad_request", "message": msg }).to_string();
            let _ = write_http_response(&mut stream, status, &body);
            return;
        }
    };

    let auth_header = req.headers.get("authorization").map(String::as_str);

    let (status, body) = match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/health") => handle_health(auth_header, ctx),
        ("POST", "/rpc") => handle_rpc(auth_header, &req.body, ctx),
        _ => {
            // Enforce authentication even on unknown endpoints so unauthenticated callers never probe routes.
            if let Err(auth_err) = ctx.authorizer.authorize(auth_header, Scope::Read) {
                (auth_err.status, auth_err.body_string())
            } else {
                (
                    404,
                    json!({ "error": "not_found", "message": format!("unknown route {} {}", req.method, req.path) })
                        .to_string(),
                )
            }
        }
    };

    let _ = write_http_response(&mut stream, status, &body);
}

fn handle_health(auth_header: Option<&str>, ctx: &ServerContext) -> (u16, String) {
    if let Err(auth_err) = ctx.authorizer.authorize(auth_header, Scope::Read) {
        return (auth_err.status, auth_err.body_string());
    }
    let auth_state = ctx.authorizer.state();
    let status_label = match ctx.status.read().unwrap_or_else(|e| e.into_inner()).clone() {
        DaemonStatus::Running { .. } => "running",
        DaemonStatus::Unpaired => "unpaired",
        DaemonStatus::Revoked => "revoked",
        DaemonStatus::Stopped => "stopped",
        DaemonStatus::Error(_) => "error",
    };
    let health = DaemonHealth {
        ok: status_label == "running" && !auth_state.revoked,
        device_id: auth_state.device_id,
        status: status_label.to_string(),
        revocation_epoch: auth_state.revocation_epoch,
        version: env!("CARGO_PKG_VERSION").to_string(),
    };
    let body = serde_json::to_string(&health).unwrap_or_else(|_| "{}".to_string());
    (200, body)
}

fn handle_rpc(auth_header: Option<&str>, raw_body: &[u8], ctx: &ServerContext) -> (u16, String) {
    // Parse the JSON-RPC envelope first so we can determine the exact required Scope.
    // If the caller isn't even authenticated with any valid token, reject with 401 before revealing parse errors.
    let rpc_req: JsonRpcRequest = match serde_json::from_slice(raw_body) {
        Ok(req) => req,
        Err(err) => {
            if let Err(auth_err) = ctx.authorizer.authorize_optional_scope(auth_header, None) {
                return (auth_err.status, auth_err.body_string());
            }
            let resp = JsonRpcResponse {
                jsonrpc: "2.0",
                id: Value::Null,
                result: None,
                error: Some(JsonRpcError {
                    code: -32700,
                    message: format!("invalid JSON-RPC payload: {err}"),
                }),
            };
            return (200, serde_json::to_string(&resp).unwrap_or_default());
        }
    };

    let required_scope = required_scope_for_rpc_method(&rpc_req.method);
    if let Err(auth_err) = ctx.authorizer.authorize(auth_header, required_scope) {
        return (auth_err.status, auth_err.body_string());
    }

    let response = execute_rpc(rpc_req, ctx);
    let body = serde_json::to_string(&response).unwrap_or_default();
    (200, body)
}

fn required_scope_for_rpc_method(method: &str) -> Scope {
    match method {
        "health"
        | "daemon.health"
        | "orchestration.list"
        | "orchestrator.list"
        | "threads.list"
        | "orchestration.snapshot"
        | "orchestrator.snapshot"
        | "thread.snapshot"
        | "orchestration.events"
        | "orchestrator.events"
        | "events.read" => Scope::Read,
        _ => Scope::Write,
    }
}

fn execute_rpc(req: JsonRpcRequest, ctx: &ServerContext) -> JsonRpcResponse {
    let id = req.id;
    let outcome: Result<Value, JsonRpcError> = match req.method.as_str() {
        "health" | "daemon.health" => {
            let auth_state = ctx.authorizer.state();
            let health = DaemonHealth {
                ok: !auth_state.revoked,
                device_id: auth_state.device_id,
                status: "running".to_string(),
                revocation_epoch: auth_state.revocation_epoch,
                version: env!("CARGO_PKG_VERSION").to_string(),
            };
            serde_json::to_value(health).map_err(internal_rpc_err)
        }
        "orchestration.list" | "orchestrator.list" | "threads.list" => ctx
            .orchestrator
            .list()
            .map_err(|e| JsonRpcError {
                code: -32000,
                message: e.to_string(),
            })
            .and_then(|list| serde_json::to_value(list).map_err(internal_rpc_err)),
        "orchestration.snapshot" | "orchestrator.snapshot" | "thread.snapshot" => {
            #[derive(Deserialize)]
            #[serde(rename_all = "camelCase")]
            struct SnapshotParams {
                thread_id: String,
            }
            match serde_json::from_value::<SnapshotParams>(req.params) {
                Ok(params) => ctx
                    .orchestrator
                    .snapshot(&params.thread_id)
                    .map_err(|e| JsonRpcError {
                        code: -32004,
                        message: e.to_string(),
                    })
                    .and_then(|snap| serde_json::to_value(snap).map_err(internal_rpc_err)),
                Err(err) => Err(JsonRpcError {
                    code: -32602,
                    message: format!("invalid snapshot params: {err}"),
                }),
            }
        }
        "orchestration.events" | "orchestrator.events" | "events.read" => {
            let params = if req.params.is_null() {
                RpcEventFilter::default()
            } else {
                match serde_json::from_value::<RpcEventFilter>(req.params) {
                    Ok(p) => p,
                    Err(err) => {
                        return JsonRpcResponse {
                            jsonrpc: "2.0",
                            id,
                            result: None,
                            error: Some(JsonRpcError {
                                code: -32602,
                                message: format!("invalid events params: {err}"),
                            }),
                        };
                    }
                }
            };
            let filter: EventFilter = params.into();
            ctx.orchestrator
                .events(&filter)
                .map_err(|e| JsonRpcError {
                    code: -32000,
                    message: e.to_string(),
                })
                .and_then(|events| serde_json::to_value(events).map_err(internal_rpc_err))
        }
        "orchestration.dispatch" | "orchestrator.dispatch" | "command.dispatch" => {
            match serde_json::from_value::<RpcCommand>(req.params) {
                Ok(rpc_cmd) => match rpc_cmd.into_command() {
                    Ok(cmd) => ctx
                        .orchestrator
                        .dispatch(cmd)
                        .map_err(|e| JsonRpcError {
                            code: -32001,
                            message: e.to_string(),
                        })
                        .and_then(|res| serde_json::to_value(res).map_err(internal_rpc_err)),
                    Err(err) => Err(JsonRpcError {
                        code: -32602,
                        message: err,
                    }),
                },
                Err(err) => Err(JsonRpcError {
                    code: -32602,
                    message: format!("invalid dispatch params: {err}"),
                }),
            }
        }
        other => Err(JsonRpcError {
            code: -32601,
            message: format!("method not found: {other}"),
        }),
    };

    match outcome {
        Ok(result) => JsonRpcResponse {
            jsonrpc: "2.0",
            id,
            result: Some(result),
            error: None,
        },
        Err(error) => JsonRpcResponse {
            jsonrpc: "2.0",
            id,
            result: None,
            error: Some(error),
        },
    }
}

fn internal_rpc_err(err: serde_json::Error) -> JsonRpcError {
    JsonRpcError {
        code: -32603,
        message: format!("serialization error: {err}"),
    }
}

pub(crate) fn decode_command_payload(
    command_type: &str,
    payload: Value,
) -> Result<CommandPayload, String> {
    match command_type {
        COMMAND_THREAD_CREATE => serde_json::from_value(payload)
            .map(CommandPayload::CreateThread)
            .map_err(|e| format!("invalid CreateThread payload: {e}")),
        COMMAND_MESSAGE_DISPATCH => serde_json::from_value(payload)
            .map(CommandPayload::DispatchMessage)
            .map_err(|e| format!("invalid DispatchMessage payload: {e}")),
        COMMAND_RUN_INTERRUPT => serde_json::from_value(payload)
            .map(CommandPayload::InterruptRun)
            .map_err(|e| format!("invalid InterruptRun payload: {e}")),
        COMMAND_RUNTIME_REQUEST_RESPOND => serde_json::from_value(payload)
            .map(CommandPayload::RuntimeRequestResponse)
            .map_err(|e| format!("invalid RuntimeRequestResponse payload: {e}")),
        COMMAND_DELEGATED_TASK_REQUEST => serde_json::from_value(payload)
            .map(CommandPayload::DelegateTask)
            .map_err(|e| format!("invalid DelegateTask payload: {e}")),
        COMMAND_THREAD_FORK => serde_json::from_value(payload)
            .map(CommandPayload::ForkThread)
            .map_err(|e| format!("invalid ForkThread payload: {e}")),
        COMMAND_QUEUED_RUN_CANCEL => serde_json::from_value(payload)
            .map(CommandPayload::CancelQueuedRun)
            .map_err(|e| format!("invalid CancelQueuedRun payload: {e}")),
        COMMAND_PROVIDER_SWITCH => serde_json::from_value(payload)
            .map(CommandPayload::ProviderSwitch)
            .map_err(|e| format!("invalid ProviderSwitch payload: {e}")),
        COMMAND_THREAD_RUNTIME_MODE_SET => serde_json::from_value(payload)
            .map(CommandPayload::RuntimeModeChange)
            .map_err(|e| format!("invalid RuntimeModeChange payload: {e}")),
        COMMAND_THREAD_SNOOZE => serde_json::from_value(payload)
            .map(CommandPayload::SnoozeThread)
            .map_err(|e| format!("invalid SnoozeThread payload: {e}")),
        COMMAND_THREAD_AUTO_SETTLE_SET => serde_json::from_value(payload)
            .map(CommandPayload::AutoSettleSetting)
            .map_err(|e| format!("invalid AutoSettleSetting payload: {e}")),
        COMMAND_THREAD_PIN_REORDER | COMMAND_THREAD_ACTIVE_REORDER => {
            serde_json::from_value(payload)
                .map(CommandPayload::ReorderThread)
                .map_err(|e| format!("invalid ReorderThread payload: {e}"))
        }
        COMMAND_THREAD_TAG_SET => serde_json::from_value(payload)
            .map(CommandPayload::SetThreadTags)
            .map_err(|e| format!("invalid SetThreadTags payload: {e}")),
        COMMAND_THREAD_METADATA_UPDATE => serde_json::from_value(payload)
            .map(CommandPayload::UpdateThreadMetadata)
            .map_err(|e| format!("invalid UpdateThreadMetadata payload: {e}")),
        COMMAND_THREAD_INTERACTION_MODE_SET => serde_json::from_value(payload)
            .map(CommandPayload::InteractionModeChange)
            .map_err(|e| format!("invalid InteractionModeChange payload: {e}")),
        COMMAND_THREAD_MODEL_SELECTION_SET => serde_json::from_value(payload)
            .map(CommandPayload::ModelSelectionChange)
            .map_err(|e| format!("invalid ModelSelectionChange payload: {e}")),
        COMMAND_PROVIDER_SESSION_DETACH => serde_json::from_value(payload)
            .map(CommandPayload::DetachProviderSession)
            .map_err(|e| format!("invalid DetachProviderSession payload: {e}")),
        COMMAND_QUEUED_RUN_EDIT => serde_json::from_value(payload)
            .map(CommandPayload::EditQueuedRun)
            .map_err(|e| format!("invalid EditQueuedRun payload: {e}")),
        COMMAND_QUEUED_RUN_REORDER => serde_json::from_value(payload)
            .map(CommandPayload::ReorderQueuedRuns)
            .map_err(|e| format!("invalid ReorderQueuedRuns payload: {e}")),
        COMMAND_QUEUED_RUN_START => serde_json::from_value(payload)
            .map(CommandPayload::StartQueuedRun)
            .map_err(|e| format!("invalid StartQueuedRun payload: {e}")),
        COMMAND_QUEUED_MESSAGE_PROMOTE_TO_STEER => serde_json::from_value(payload)
            .map(CommandPayload::PromoteQueuedToSteer)
            .map_err(|e| format!("invalid PromoteQueuedToSteer payload: {e}")),
        COMMAND_CHECKPOINT_ROLLBACK => serde_json::from_value(payload)
            .map(CommandPayload::RollbackCheckpoint)
            .map_err(|e| format!("invalid RollbackCheckpoint payload: {e}")),
        COMMAND_THREAD_MERGE_BACK => serde_json::from_value(payload)
            .map(CommandPayload::MergeBackThread)
            .map_err(|e| format!("invalid MergeBackThread payload: {e}")),
        COMMAND_SUBAGENT_STOP => serde_json::from_value(payload)
            .map(CommandPayload::StopSubagent)
            .map_err(|e| format!("invalid StopSubagent payload: {e}")),
        COMMAND_THREAD_STOP => serde_json::from_value(payload)
            .map(CommandPayload::StopThread)
            .map_err(|e| format!("invalid StopThread payload: {e}")),
        COMMAND_THREAD_ARCHIVE
        | COMMAND_THREAD_UNARCHIVE
        | COMMAND_THREAD_DELETE
        | COMMAND_THREAD_SETTLE
        | COMMAND_THREAD_AUTO_SETTLE
        | COMMAND_THREAD_UNSETTLE
        | COMMAND_THREAD_UNSNOOZE
        | COMMAND_THREAD_PIN
        | COMMAND_THREAD_UNPIN
        | COMMAND_THREAD_VISIT
        | COMMAND_THREAD_MARK_UNREAD
        | COMMAND_QUEUE_RESUME => Ok(CommandPayload::None),
        _ => {
            if payload.is_null() {
                Ok(CommandPayload::None)
            } else {
                Ok(CommandPayload::Raw(payload))
            }
        }
    }
}

pub(crate) fn encode_command_payload(command: &Command) -> Result<Value, String> {
    match &command.payload {
        CommandPayload::None => Ok(Value::Null),
        CommandPayload::CreateThread(v) => serde_json::to_value(v).map_err(|e| e.to_string()),
        CommandPayload::DispatchMessage(v) => serde_json::to_value(v).map_err(|e| e.to_string()),
        CommandPayload::InterruptRun(v) => serde_json::to_value(v).map_err(|e| e.to_string()),
        CommandPayload::RuntimeRequestResponse(v) => {
            serde_json::to_value(v).map_err(|e| e.to_string())
        }
        CommandPayload::DelegateTask(v) => serde_json::to_value(v).map_err(|e| e.to_string()),
        CommandPayload::ForkThread(v) => serde_json::to_value(v).map_err(|e| e.to_string()),
        CommandPayload::CancelQueuedRun(v) => serde_json::to_value(v).map_err(|e| e.to_string()),
        CommandPayload::ProviderSwitch(v) => serde_json::to_value(v).map_err(|e| e.to_string()),
        CommandPayload::RuntimeModeChange(v) => serde_json::to_value(v).map_err(|e| e.to_string()),
        CommandPayload::SnoozeThread(v) => serde_json::to_value(v).map_err(|e| e.to_string()),
        CommandPayload::AutoSettleSetting(v) => serde_json::to_value(v).map_err(|e| e.to_string()),
        CommandPayload::ReorderThread(v) => serde_json::to_value(v).map_err(|e| e.to_string()),
        CommandPayload::SetThreadTags(v) => serde_json::to_value(v).map_err(|e| e.to_string()),
        CommandPayload::UpdateThreadMetadata(v) => {
            serde_json::to_value(v).map_err(|e| e.to_string())
        }
        CommandPayload::InteractionModeChange(v) => {
            serde_json::to_value(v).map_err(|e| e.to_string())
        }
        CommandPayload::ModelSelectionChange(v) => {
            serde_json::to_value(v).map_err(|e| e.to_string())
        }
        CommandPayload::DetachProviderSession(v) => {
            serde_json::to_value(v).map_err(|e| e.to_string())
        }
        CommandPayload::EditQueuedRun(v) => serde_json::to_value(v).map_err(|e| e.to_string()),
        CommandPayload::ReorderQueuedRuns(v) => serde_json::to_value(v).map_err(|e| e.to_string()),
        CommandPayload::StartQueuedRun(v) => serde_json::to_value(v).map_err(|e| e.to_string()),
        CommandPayload::PromoteQueuedToSteer(v) => {
            serde_json::to_value(v).map_err(|e| e.to_string())
        }
        CommandPayload::RollbackCheckpoint(v) => serde_json::to_value(v).map_err(|e| e.to_string()),
        CommandPayload::MergeBackThread(v) => serde_json::to_value(v).map_err(|e| e.to_string()),
        CommandPayload::StopSubagent(v) => serde_json::to_value(v).map_err(|e| e.to_string()),
        CommandPayload::StopThread(v) => serde_json::to_value(v).map_err(|e| e.to_string()),
        CommandPayload::Raw(v) => Ok(v.clone()),
        #[allow(unreachable_patterns)]
        _ => Ok(Value::Null),
    }
}

fn read_http_request(stream: &mut TcpStream) -> Result<Option<HttpRequest>, (u16, String)> {
    let mut reader = BufReader::new(stream);
    let mut request_line = String::new();
    let n = reader
        .read_line(&mut request_line)
        .map_err(|e| (400, format!("failed to read request line: {e}")))?;
    if n == 0 {
        return Ok(None);
    }

    let parts: Vec<&str> = request_line.trim_end().split_whitespace().collect();
    if parts.len() < 2 {
        return Err((400, "malformed HTTP request line".to_string()));
    }
    let method = parts[0].to_string();
    let raw_target = parts[1];
    let path = raw_target
        .split('?')
        .next()
        .unwrap_or(raw_target)
        .to_string();

    let mut headers = HashMap::new();
    let mut total_header_bytes = request_line.len();
    loop {
        let mut line = String::new();
        let read = reader
            .read_line(&mut line)
            .map_err(|e| (400, format!("failed to read header: {e}")))?;
        if read == 0 {
            break;
        }
        total_header_bytes += read;
        if total_header_bytes > MAX_HEADER_BYTES {
            return Err((431, "request headers too large".to_string()));
        }
        let trimmed = line.trim_end_matches(&['\r', '\n'][..]);
        if trimmed.is_empty() {
            break;
        }
        if let Some((name, value)) = trimmed.split_once(':') {
            headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_string());
        }
    }

    let body = if headers
        .get("transfer-encoding")
        .is_some_and(|v| v.to_ascii_lowercase().contains("chunked"))
    {
        read_chunked_body(&mut reader)?
    } else if let Some(len_str) = headers.get("content-length") {
        let content_length: usize = len_str
            .parse()
            .map_err(|_| (400, "invalid Content-Length header".to_string()))?;
        if content_length > MAX_BODY_BYTES {
            return Err((413, "request body too large".to_string()));
        }
        let mut buf = vec![0u8; content_length];
        reader
            .read_exact(&mut buf)
            .map_err(|e| (400, format!("incomplete request body: {e}")))?;
        buf
    } else {
        Vec::new()
    };

    Ok(Some(HttpRequest {
        method,
        path,
        headers,
        body,
    }))
}

fn read_chunked_body<R: BufRead>(reader: &mut R) -> Result<Vec<u8>, (u16, String)> {
    let mut out = Vec::new();
    loop {
        let mut size_line = String::new();
        let read = reader
            .read_line(&mut size_line)
            .map_err(|e| (400, format!("chunked read error: {e}")))?;
        if read == 0 {
            return Err((400, "unexpected EOF in chunked body".to_string()));
        }
        let size_hex = size_line.trim().split(';').next().unwrap_or("");
        let chunk_size = usize::from_str_radix(size_hex, 16)
            .map_err(|_| (400, "invalid chunk size".to_string()))?;
        if chunk_size == 0 {
            let mut trailer = String::new();
            let _ = reader.read_line(&mut trailer);
            break;
        }
        if out.len() + chunk_size > MAX_BODY_BYTES {
            return Err((413, "chunked request body too large".to_string()));
        }
        let start = out.len();
        out.resize(start + chunk_size, 0);
        reader
            .read_exact(&mut out[start..])
            .map_err(|e| (400, format!("incomplete chunk: {e}")))?;
        let mut crlf = [0u8; 2];
        reader
            .read_exact(&mut crlf)
            .map_err(|e| (400, format!("missing chunk CRLF: {e}")))?;
    }
    Ok(out)
}

fn write_http_response(stream: &mut TcpStream, status: u16, body: &str) -> std::io::Result<()> {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        413 => "Payload Too Large",
        431 => "Request Header Fields Too Large",
        500 => "Internal Server Error",
        _ => "Error",
    };
    let response = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body
    );
    stream.write_all(response.as_bytes())?;
    stream.flush()
}
