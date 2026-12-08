use crate::{
    graphql::executor::{RequestClient, VerifiedRemoteSession},
    server::ServerState,
};
use futures_util::{
    StreamExt,
    stream::{self, BoxStream},
};
use plain_graphql::{Context, Enum, Error, ID, Object, Result, SimpleObject, Subscription};
use plain_libs::serde_json::json;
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
use tokio::sync::watch;

const RETAINED_COMMANDS: usize = 4;
const OUTPUT_EVENTS: usize = 64;
const MAX_TEXT_BYTES: usize = 8192;
const NO_PERMISSION: AccessErrorCode = AccessErrorCode::NoPermission;

pub(super) const SPEC: EventSpec = EventSpec {
    field: "cmdEvents",
    event: "",
    aliases: &[],
    invalidation: false,
    selection: "",
    access: &[],
    capability: None,
};

#[derive(Clone, Copy, Enum, Eq, PartialEq, serde::Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CmdEventType {
    Stdout,
    Stderr,
    Exited,
    Stopped,
    TimedOut,
    OutputTruncated,
}

#[derive(Clone, SimpleObject, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CmdEvent {
    r#type: CmdEventType,
    text: Option<String>,
    exit_code: Option<i32>,
}
impl CmdEvent {
    fn checked(self) -> Option<Self> {
        let valid = match self.r#type {
            CmdEventType::Stdout | CmdEventType::Stderr => {
                self.exit_code.is_none()
                    && self
                        .text
                        .as_ref()
                        .is_some_and(|s| s.len() <= MAX_TEXT_BYTES)
            }
            CmdEventType::Exited => self.text.is_none() && self.exit_code.is_some(),
            _ => self.text.is_none() && self.exit_code.is_none(),
        };
        valid.then_some(self)
    }

    fn terminal(&self) -> bool {
        matches!(
            self.r#type,
            CmdEventType::Exited | CmdEventType::Stopped | CmdEventType::TimedOut
        )
    }

    fn truncated() -> Self {
        Self {
            r#type: CmdEventType::OutputTruncated,
            text: None,
            exit_code: None,
        }
    }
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
struct Output {
    offset: usize,
    events: VecDeque<CmdEvent>,
    done: bool,
    failed: bool,
}
impl Output {
    fn push(&mut self, event: CmdEvent) {
        if self.events.len() == OUTPUT_EVENTS {
            self.events.pop_front();
            self.offset += 1;
        }
        self.done = event.terminal();
        self.events.push_back(event);
    }

    fn read(&self, position: &mut usize) -> Option<Result<CmdEvent>> {
        if *position < self.offset {
            *position = self.offset;
            return Some(Ok(CmdEvent::truncated()));
        }
        if let Some(event) = self.events.get(*position - self.offset) {
            *position += 1;
            return Some(Ok(event.clone()));
        }
        self.failed
            .then(|| Err(Error::new("Command connection closed")))
    }
}

struct Command {
    id: ID,
    owner: Owner,
    output: Mutex<Output>,
    changed: watch::Sender<()>,
}
impl Command {
    fn publish(&self, event: CmdEvent) -> bool {
        let done = event.terminal();
        self.output.lock().unwrap().push(event);
        self.changed.send_replace(());
        done
    }

    fn fail(&self) {
        let mut output = self.output.lock().unwrap();
        output.failed = true;
        output.done = true;
        self.changed.send_replace(());
    }

    fn done(&self) -> bool {
        self.output.lock().unwrap().done
    }
}

#[derive(Default)]
pub(crate) struct Commands(Mutex<VecDeque<Arc<Command>>>);
impl Commands {
    fn reserve(&self, owner: Owner) -> Result<Arc<Command>> {
        let mut commands = self.0.lock().unwrap();
        if commands.back().is_some_and(|command| !command.done()) {
            return Err(Error::new("A command is already running"));
        }
        if commands.len() == RETAINED_COMMANDS {
            commands.pop_front();
        }
        let command = Arc::new(Command {
            id: ID(plain_libs::utils::uuid::Uuid::new_v4().into_string()),
            owner,
            output: Mutex::default(),
            changed: watch::channel(()).0,
        });
        commands.push_back(command.clone());
        Ok(command)
    }

    fn owned(&self, id: &ID, owner: &Owner) -> Result<Arc<Command>> {
        self.0
            .lock()
            .unwrap()
            .iter()
            .find(|command| command.id == *id && command.owner.same_session(owner))
            .cloned()
            .ok_or_else(|| NO_PERMISSION.into())
    }
}

async fn stop(state: &ServerState, command: &Command) -> bool {
    if command.done() {
        return false;
    }
    state
        .host
        .call("terminalStop", json!({"id": command.id.as_str()}))
        .await
        .ok()
        .and_then(|value| value.as_bool())
        .unwrap_or(false)
}

async fn collect(state: ServerState, command: Arc<Command>) {
    loop {
        if !command.owner.current(&state) {
            break;
        }
        let received = state
            .host
            .call("terminalRead", json!({"id": command.id.as_str()}))
            .await;
        match received {
            Ok(value) if value.is_null() => {}
            Ok(value) => match plain_libs::serde_json::from_value::<CmdEvent>(value)
                .ok()
                .and_then(CmdEvent::checked)
            {
                Some(event) => {
                    if command.publish(event) {
                        return;
                    }
                }
                None => break,
            },
            Err(_) => break,
        }
    }
    stop(&state, &command).await;
    command.fail();
}

struct Listener {
    state: ServerState,
    command: Arc<Command>,
    changed: watch::Receiver<()>,
    position: usize,
    ended: bool,
}
impl Drop for Listener {
    fn drop(&mut self) {
        if !self.command.done() {
            let state = self.state.clone();
            let command = self.command.clone();
            tokio::spawn(async move {
                stop(&state, &command).await;
            });
        }
    }
}

#[derive(Default)]
pub struct CmdMutation;

#[Object]
impl CmdMutation {
    async fn run_cmd(&self, ctx: &Context<'_>, command: String) -> Result<ID> {
        let state = ctx.data::<ServerState>()?;
        let owner = Owner::from_request(ctx, state)?;
        if command.trim().is_empty() || command.len() > 4096 || command.contains('\0') {
            return Err(Error::new("Invalid command"));
        }
        let entry = state.terminal.reserve(owner)?;
        let id = entry.id.clone();
        // Own startup independently of the HTTP request so a dropped reply does
        // not strand the single running slot or leave an untracked process.
        let state = state.clone();
        tokio::spawn(async move {
            let started = state
                .host
                .call(
                    "terminalStart",
                    json!({"id": entry.id.as_str(), "command": command}),
                )
                .await;
            if started.ok().and_then(|value| value.as_bool()) != Some(true) {
                stop(&state, &entry).await;
                entry.fail();
                return Err(Error::new("Terminal unavailable"));
            }
            tokio::spawn(collect(state, entry));
            Ok(())
        })
        .await
        .map_err(|_| Error::new("Terminal unavailable"))??;
        Ok(id)
    }

    async fn stop_cmd(&self, ctx: &Context<'_>, id: ID) -> Result<bool> {
        let state = ctx.data::<ServerState>()?;
        let owner = Owner::from_request(ctx, state)?;
        let command = state.terminal.owned(&id, &owner)?;
        Ok(stop(state, &command).await)
    }
}

#[derive(Default)]
pub struct CmdSubscriptions;

#[Subscription]
impl CmdSubscriptions {
    async fn cmd_events(
        &self,
        ctx: &Context<'_>,
        id: ID,
    ) -> Result<BoxStream<'static, Result<CmdEvent>>> {
        let state = ctx.data::<ServerState>()?;
        let owner = Owner::from_request(ctx, state)?;
        let command = state.terminal.owned(&id, &owner)?;
        let changed = command.changed.subscribe();
        if let Some(ready) = ctx.data_opt::<super::session::SubscriptionReady>() {
            ready.0.send_replace(true);
        }
        Ok(stream::unfold(
            Listener {
                state: state.clone(),
                command,
                changed,
                position: 0,
                ended: false,
            },
            |mut listener| async move {
                while !listener.ended {
                    if !listener.command.owner.current(&listener.state) {
                        listener.ended = true;
                        return Some((Err(NO_PERMISSION.into()), listener));
                    }
                    let next = listener
                        .command
                        .output
                        .lock()
                        .unwrap()
                        .read(&mut listener.position);
                    if let Some(event) = next {
                        listener.ended = event.as_ref().map_or(true, CmdEvent::terminal);
                        return Some((event, listener));
                    }
                    listener.changed.changed().await.ok()?;
                }
                None
            },
        )
        .boxed())
    }
}

#[cfg(test)]
#[path = "../../../../tests/plain-server/unit/graphql/subscriptions/terminal.rs"]
mod tests;
