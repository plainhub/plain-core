mod app_state;
mod casting;
mod chat;
mod device;
pub(crate) mod events;
mod files;
pub(crate) mod hardware_sharing;
mod library;
mod mirror;
pub(crate) mod models;
mod notifications;
pub(crate) mod operation;

pub mod session;
pub(crate) mod sms;
pub(crate) mod terminal;

#[derive(plain_graphql::MergedSubscription, Default)]
pub struct Subscription(
    app_state::AppStateSubscriptions,
    casting::CastingSubscriptions,
    device::DeviceSubscriptions,
    mirror::MirrorSubscriptions,
    notifications::NotificationsSubscriptions,
    chat::ChatSubscriptions,
    library::LibrarySubscriptions,
    files::FileSubscriptions,
    hardware_sharing::HardwareSharingSubscriptions,
    sms::SmsSubscriptions,
    terminal::TerminalSubscriptions,
);
