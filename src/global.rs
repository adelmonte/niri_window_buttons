use std::collections::HashMap;
use std::sync::{Arc, Mutex, atomic::{AtomicBool, Ordering}};
use async_channel::Sender;
use futures::StreamExt;
use niri_ipc::Workspace;
use waybar_cffi::gtk::glib;
use crate::{
    audio,
    compositor::{self, CompositorClient, WindowSnapshot},
    icons::IconResolver,
    notifications::{self, NotificationData},
    settings::Settings,
};

#[derive(Debug, Clone)]
pub struct SharedState(Arc<StateInner>);

#[derive(Debug)]
struct StateInner {
    settings: Settings,
    icon_resolver: IconResolver,
    compositor: CompositorClient,
    workspaces: Mutex<HashMap<u64, (u8, Option<String>)>>,
    drag_active: AtomicBool,
    event_tx: Mutex<Option<Sender<EventMessage>>>,
}

impl SharedState {
    pub fn create(settings: Settings) -> Self {
        Self(Arc::new(StateInner {
            compositor: CompositorClient::create(settings.clone()),
            icon_resolver: IconResolver::new(),
            settings,
            workspaces: Mutex::new(HashMap::new()),
            drag_active: AtomicBool::new(false),
            event_tx: Mutex::new(None),
        }))
    }

    pub fn settings(&self) -> &Settings {
        &self.0.settings
    }

    fn update_workspaces(&self, workspaces: Vec<Workspace>) {
        if let Ok(mut map) = self.0.workspaces.lock() {
            map.clear();
            for ws in workspaces {
                map.insert(ws.id, (ws.idx, ws.name));
            }
        }
    }

    pub fn resolve_workspace(&self, id: Option<u64>) -> Option<(u8, Option<String>)> {
        let id = id?;
        self.0.workspaces.lock().ok()?.get(&id).cloned()
    }

    pub fn drag_active(&self) -> bool {
        self.0.drag_active.load(Ordering::Relaxed)
    }

    pub fn begin_drag(&self) {
        self.0.drag_active.store(true, Ordering::Relaxed);
    }

    pub fn end_drag(&self, committed: bool) {
        self.0.drag_active.store(false, Ordering::Relaxed);
        if let Some(tx) = self.0.event_tx.lock().ok().and_then(|g| g.clone()) {
            if let Err(e) = tx.try_send(EventMessage::DragEnded { committed }) {
                tracing::error!(%e, "failed to forward drag end");
            }
        }
    }

    pub fn icon_resolver(&self) -> &IconResolver {
        &self.0.icon_resolver
    }

    pub fn compositor(&self) -> &CompositorClient {
        &self.0.compositor
    }

    pub fn create_event_stream(&self) -> async_channel::Receiver<EventMessage> {
        let (tx, rx) = async_channel::unbounded();
        if let Ok(mut event_tx) = self.0.event_tx.lock() {
            *event_tx = Some(tx.clone());
        }

        if self.settings().notifications_enabled() {
            glib::spawn_future_local(forward_notifications(tx.clone()));
        }

        if self.settings().audio_indicator().enabled {
            glib::spawn_future_local(forward_audio_updates(tx.clone()));
        }

        let window_tx = tx.clone();
        let (win_tx, win_rx) = async_channel::unbounded::<WindowSnapshot>();
        glib::spawn_future_local(async move {
            while let Ok(snapshot) = win_rx.recv().await {
                if window_tx.try_send(EventMessage::WindowUpdate(snapshot)).is_err() {
                    tracing::debug!("event receiver closed, stopping window forwarder");
                    break;
                }
            }
        });
        compositor::start_window_stream(win_tx, self.compositor().only_current_workspace());

        let workspace_tx = tx;
        let workspace_state = self.clone();
        let (ws_tx, ws_rx) = async_channel::unbounded::<Vec<Workspace>>();
        glib::spawn_future_local(async move {
            while let Ok(workspaces) = ws_rx.recv().await {
                workspace_state.update_workspaces(workspaces);
                if workspace_tx.try_send(EventMessage::Workspaces).is_err() {
                    tracing::debug!("event receiver closed, stopping workspace forwarder");
                    break;
                }
            }
        });
        compositor::start_workspace_stream(ws_tx);

        rx
    }
}

pub enum EventMessage {
    Notification(Box<NotificationData>),
    WindowUpdate(WindowSnapshot),
    Workspaces,
    AudioUpdate(audio::AudioState),
    DragEnded { committed: bool },
}

async fn forward_audio_updates(tx: Sender<EventMessage>) {
    let mut stream = Box::pin(audio::create_stream());
    while let Some(state) = stream.next().await {
        if tx.send(EventMessage::AudioUpdate(state)).await.is_err() {
            tracing::debug!("event receiver closed, stopping audio forwarder");
            break;
        }
    }
}

async fn forward_notifications(tx: Sender<EventMessage>) {
    let mut notification_stream = Box::pin(notifications::create_stream());
    while let Some(notification) = notification_stream.next().await {
        if tx.send(EventMessage::Notification(Box::new(notification))).await.is_err() {
            tracing::debug!("event receiver closed, stopping notification forwarder");
            break;
        }
    }
}
