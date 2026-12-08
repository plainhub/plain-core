use crate::{
    graphql::executor::{RequestClient, VerifiedRemoteSession},
    server::ServerState,
};
use futures_util::{
    StreamExt,
    stream::{self, BoxStream},
};
use plain_graphql::{Context, Enum, Error, ID, Object, Result, SimpleObject, Subscription};
use plain_libs::{serde_json::json, utils::base64::base64_decode_standard};
use plain_rs::{
    features::{
        access_error::AccessErrorCode,
        sessions::{SessionType, token_key},
    },
    infrastructure::protocols::graphql::events::EventSpec,
};
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
};
use subtle::ConstantTimeEq;
use tokio::sync::{Mutex as AsyncMutex, watch};

const MAX_CHUNK_BYTES: usize = 8192;
const MAX_ENCODED_BYTES: usize = MAX_CHUNK_BYTES.div_ceil(3) * 4;
const MAX_DIMENSION: i32 = 1000;
// Enough for xterm's visible screen and 1000-line scrollback, without an unbounded command log.
const MAX_SCROLLBACK_BYTES: usize = 8 * 1024 * 1024;
const NO_PERMISSION: AccessErrorCode = AccessErrorCode::NoPermission;

pub(super) const SPEC: EventSpec = EventSpec {
    field: "terminal",
    event: "",
    aliases: &[],
    invalidation: false,
    selection: "",
    access: &[],
    capability: None,
};

#[derive(Clone, Copy, Enum, Eq, PartialEq)]
pub enum TerminalEventType {
    Opened,
    Output,
    Resized,
    Replayed,
    Exited,
}

#[derive(Clone, SimpleObject)]
pub struct TerminalEvent {
    r#type: TerminalEventType,
    id: Option<ID>,
    data: Option<String>,
    exit_code: Option<i32>,
    cols: Option<i32>,
    rows: Option<i32>,
}

impl TerminalEvent {
    fn new(r#type: TerminalEventType) -> Self {
        Self {
            r#type,
            id: None,
            data: None,
            exit_code: None,
            cols: None,
            rows: None,
        }
    }

    fn size(r#type: TerminalEventType, (cols, rows): (i32, i32)) -> Self {
        Self {
            cols: Some(cols),
            rows: Some(rows),
            ..Self::new(r#type)
        }
    }
}

#[derive(serde::Deserialize)]
#[serde(tag = "type", rename_all = "SCREAMING_SNAKE_CASE")]
enum HostEvent {
    Output {
        data: String,
    },
    Exited {
        #[serde(rename = "exitCode")]
        exit_code: i32,
    },
}

#[derive(Clone)]
struct Owner {
    id: String,
    key: Arc<[u8]>,
}

impl Owner {
    fn from_request(ctx: &Context<'_>, state: &ServerState) -> Result<Self> {
        let owner = Self {
            id: ctx
                .data_opt::<RequestClient>()
                .ok_or(NO_PERMISSION)?
                .client_id()
                .to_owned(),
            key: ctx
                .data_opt::<VerifiedRemoteSession>()
                .ok_or(NO_PERMISSION)?
                .0
                .clone(),
        };
        if !owner.current(state) {
            return Err(NO_PERMISSION.into());
        }
        Ok(owner)
    }

    fn current(&self, state: &ServerState) -> bool {
        !*state.stop.borrow()
            && state.prefs.get_or("remote_access", true)
            && state
                .db
                .session_get(&self.id)
                .ok()
                .flatten()
                .is_some_and(|session| {
                    matches!(session.r#type, SessionType::Login | SessionType::ApiToken)
                        && token_key(&session.token)
                            .is_ok_and(|key| bool::from(self.key.as_ref().ct_eq(&key)))
                })
    }

    fn same_session(&self, other: &Self) -> bool {
        self.id == other.id && bool::from(self.key.as_ref().ct_eq(other.key.as_ref()))
    }
}

#[derive(Default)]
struct TerminalTranscript {
    opened: bool,
    scrollback: VecDeque<TerminalEvent>,
    first_size: Option<(i32, i32)>,
    bytes: usize,
    first: usize,
    end: Option<Result<TerminalEvent>>,
}

impl TerminalTranscript {
    fn push(&mut self, event: TerminalEvent) {
        self.bytes += Self::record_size(&event);
        self.scrollback.push_back(event);
        while self.bytes > MAX_SCROLLBACK_BYTES {
            let old = self.scrollback.pop_front().unwrap();
            self.bytes -= Self::record_size(&old);
            if let Some(size) = old.cols.zip(old.rows) {
                self.first_size = Some(size);
            }
            self.first += 1;
        }
    }

    fn record_size(event: &TerminalEvent) -> usize {
        size_of::<TerminalEvent>() + event.data.as_ref().map_or(0, String::len)
    }
}

struct Shell {
    id: ID,
    owner: Owner,
    generation: u64,
    original_size: (i32, i32),
    size: AsyncMutex<(i32, i32)>,
    updates: watch::Sender<()>,
    transcript: Mutex<TerminalTranscript>,
}

impl Shell {
    fn update(&self, apply: impl FnOnce(&mut TerminalTranscript)) {
        apply(&mut self.transcript.lock().unwrap());
        self.updates.send_replace(());
    }

    fn follow(self: Arc<Self>, state: ServerState) -> BoxStream<'static, Result<TerminalEvent>> {
        let updates = self.updates.subscribe();
        let replay_end = {
            let transcript = self.transcript.lock().unwrap();
            transcript.first + transcript.scrollback.len()
        };
        stream::unfold(
            (self, state, updates, Some(0usize), false, false),
            move |(shell, state, mut updates, mut cursor, mut opened, mut replayed)| async move {
                let mut next = cursor?;
                loop {
                    let event = if !shell.owner.current(&state) {
                        cursor = None;
                        Some(Err(NO_PERMISSION.into()))
                    } else {
                        let transcript = shell.transcript.lock().unwrap();
                        if !opened && transcript.opened {
                            opened = true;
                            Some(Ok(TerminalEvent {
                                id: Some(shell.id.clone()),
                                ..TerminalEvent::size(
                                    TerminalEventType::Opened,
                                    shell.original_size,
                                )
                            }))
                        } else if next < transcript.first {
                            cursor = Some(transcript.first);
                            if let Some(size) = transcript.first_size {
                                Some(Ok(TerminalEvent::size(TerminalEventType::Resized, size)))
                            } else {
                                // Only output was trimmed, so the geometry is unchanged.
                                next = transcript.first;
                                continue;
                            }
                        } else if opened && !replayed && next >= replay_end {
                            replayed = true;
                            Some(Ok(TerminalEvent::new(TerminalEventType::Replayed)))
                        } else if let Some(event) =
                            transcript.scrollback.get(next - transcript.first)
                        {
                            cursor = Some(next + 1);
                            Some(Ok(event.clone()))
                        } else if let Some(end) = &transcript.end {
                            cursor = None;
                            Some(end.clone())
                        } else {
                            None
                        }
                    };
                    if let Some(event) = event {
                        return Some((event, (shell, state, updates, cursor, opened, replayed)));
                    }
                    updates.changed().await.ok()?;
                }
            },
        )
        .boxed()
    }
}

#[derive(Default)]
pub(crate) struct Shells(Mutex<Option<Arc<Shell>>>);

impl Shells {
    fn get_or_reserve(
        &self,
        owner: Owner,
        generation: u64,
        size: (i32, i32),
    ) -> Result<(Arc<Shell>, bool)> {
        let mut active = self.0.lock().unwrap();
        if let Some(shell) = active.as_ref() {
            return if shell.generation == generation && shell.owner.same_session(&owner) {
                Ok((shell.clone(), false))
            } else {
                Err(Error::new("A terminal is already open"))
            };
        }
        let shell = Arc::new(Shell {
            id: ID(plain_libs::utils::uuid::Uuid::new_v4().into_string()),
            owner,
            generation,
            original_size: size,
            size: AsyncMutex::new(size),
            updates: watch::channel(()).0,
            transcript: Mutex::default(),
        });
        *active = Some(shell.clone());
        Ok((shell, true))
    }

    fn owned(&self, id: &ID, owner: &Owner) -> Result<Arc<Shell>> {
        self.0
            .lock()
            .unwrap()
            .as_ref()
            .filter(|shell| shell.id == *id && shell.owner.same_session(owner))
            .cloned()
            .ok_or_else(|| NO_PERMISSION.into())
    }

    fn release(&self) {
        self.0.lock().unwrap().take();
    }
}

fn dimensions(cols: i32, rows: i32) -> Result<()> {
    if (1..=MAX_DIMENSION).contains(&cols) && (1..=MAX_DIMENSION).contains(&rows) {
        Ok(())
    } else {
        Err(Error::new("Invalid terminal dimensions"))
    }
}

fn valid_data(data: &str) -> bool {
    !data.is_empty()
        && data.len() <= MAX_ENCODED_BYTES
        && base64_decode_standard(data.as_bytes()).is_ok_and(|bytes| bytes.len() <= MAX_CHUNK_BYTES)
}

fn terminal_host_error(error: String) -> Error {
    if error == NO_PERMISSION.as_str() {
        NO_PERMISSION.into()
    } else {
        Error::new("Terminal unavailable")
    }
}

async fn stream_shell(state: &ServerState, shell: &Shell) -> Result<i32> {
    let (cols, rows) = shell.original_size;
    if !shell.owner.current(state) {
        return Err(NO_PERMISSION.into());
    }
    let started = state
        .host
        .call_current(
            shell.generation,
            "terminalStart",
            json!({"id": shell.id.as_str(), "cols": cols, "rows": rows}),
        )
        .await
        .map_err(terminal_host_error)?;
    if started.as_bool() != Some(true) {
        return Err(Error::new("Terminal unavailable"));
    }
    if !shell.owner.current(state) {
        return Err(NO_PERMISSION.into());
    }
    shell.update(|transcript| transcript.opened = true);

    loop {
        // Record each host read in the same order as the resize calls.
        let _size = shell.size.lock().await;
        if !shell.owner.current(state) {
            return Err(NO_PERMISSION.into());
        }
        let reply = state
            .host
            .call_current(
                shell.generation,
                "terminalRead",
                json!({"id": shell.id.as_str()}),
            )
            .await
            .map_err(terminal_host_error)?;
        if !shell.owner.current(state) {
            return Err(NO_PERMISSION.into());
        }
        if reply.is_null() {
            continue;
        }
        match plain_libs::serde_json::from_value::<HostEvent>(reply) {
            Ok(HostEvent::Output { data }) if valid_data(&data) => {
                shell.update(|transcript| {
                    transcript.push(TerminalEvent {
                        data: Some(data),
                        ..TerminalEvent::new(TerminalEventType::Output)
                    })
                });
            }
            Ok(HostEvent::Exited { exit_code }) => return Ok(exit_code),
            _ => return Err(Error::new("Invalid terminal response")),
        }
    }
}

async fn drive(state: ServerState, shell: Arc<Shell>) {
    let result = stream_shell(&state, &shell).await;
    if result.is_err() {
        let _ = state
            .host
            .call_current(
                shell.generation,
                "terminalStop",
                json!({"id": shell.id.as_str()}),
            )
            .await;
    }
    state.terminal.release();
    shell.update(|transcript| {
        transcript.end = Some(result.map(|exit_code| TerminalEvent {
            exit_code: Some(exit_code),
            ..TerminalEvent::new(TerminalEventType::Exited)
        }));
    });
}

async fn call_host(
    state: &ServerState,
    shell: &Shell,
    operation: &str,
    params: plain_libs::serde_json::Value,
) -> Result<bool> {
    state
        .host
        .call_current(shell.generation, operation, params)
        .await
        .map_err(terminal_host_error)?
        .as_bool()
        .ok_or_else(|| Error::new("Invalid terminal response"))
}

#[derive(Default)]
pub struct TerminalMutation;

#[Object]
impl TerminalMutation {
    async fn terminal_input(&self, ctx: &Context<'_>, id: ID, data: String) -> Result<bool> {
        if !valid_data(&data) {
            return Err(Error::new("Invalid terminal input"));
        }
        let state = ctx.data::<ServerState>()?;
        let shell = state
            .terminal
            .owned(&id, &Owner::from_request(ctx, state)?)?;
        call_host(
            state,
            &shell,
            "terminalInput",
            json!({"id": id.as_str(), "data": data}),
        )
        .await
    }

    async fn terminal_resize(
        &self,
        ctx: &Context<'_>,
        id: ID,
        cols: i32,
        rows: i32,
    ) -> Result<bool> {
        dimensions(cols, rows)?;
        let state = ctx.data::<ServerState>()?;
        let shell = state
            .terminal
            .owned(&id, &Owner::from_request(ctx, state)?)?;
        let mut current_size = shell.size.lock().await;
        if !shell.owner.current(state) {
            return Err(NO_PERMISSION.into());
        }
        let resized = call_host(
            state,
            &shell,
            "terminalResize",
            json!({"id": id.as_str(), "cols": cols, "rows": rows}),
        )
        .await?;
        if resized && *current_size != (cols, rows) {
            *current_size = (cols, rows);
            shell.update(|transcript| {
                transcript.push(TerminalEvent::size(
                    TerminalEventType::Resized,
                    (cols, rows),
                ));
            });
        }
        Ok(resized)
    }
}

#[derive(Default)]
pub struct TerminalSubscriptions;

#[Subscription]
impl TerminalSubscriptions {
    async fn terminal(
        &self,
        ctx: &Context<'_>,
        cols: i32,
        rows: i32,
    ) -> Result<BoxStream<'static, Result<TerminalEvent>>> {
        let state = ctx.data::<ServerState>()?;
        let owner = Owner::from_request(ctx, state)?;
        dimensions(cols, rows)?;
        let generation = state
            .host
            .generation()
            .ok_or_else(|| Error::new("Terminal unavailable"))?;
        let (shell, created) = state
            .terminal
            .get_or_reserve(owner, generation, (cols, rows))?;
        let events = shell.clone().follow(state.clone());
        if created {
            tokio::spawn(drive(state.clone(), shell));
        }
        if let Some(ready) = ctx.data_opt::<super::session::SubscriptionReady>() {
            ready.0.send_replace(true);
        }
        Ok(events)
    }
}

#[cfg(test)]
#[path = "../../../../tests/plain-server/unit/graphql/subscriptions/terminal.rs"]
mod tests;
