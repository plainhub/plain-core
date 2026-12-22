use crate::test_support::schema::build;

use plain_rs::features::prefs::Prefs;
use plain_rs::infrastructure::db::Db;
use std::sync::Arc;

fn sdl() -> String {
    super::PublicSchema::build(
        super::query::Query::default(),
        super::mutation::Mutation::default(),
        crate::graphql::subscriptions::Subscription::default(),
    )
    .register_output_type::<crate::graphql::resolvers::media::item::MediaItem>()
    .finish()
    .sdl()
    .lines()
    .map(str::trim_end)
    .collect::<Vec<_>>()
    .join("\n")
        + "\n"
}

#[path = "public_sdl.rs"]
mod snapshot;

#[tokio::test]
async fn volume_bookmark_operations_require_local_owner() {
    use crate::graphql::executor::RequestOrigin;
    use plain_graphql::Request;

    let directory = plain_libs::temporary::tempdir().unwrap();
    let db = Arc::new(Db::open(&directory.path().join("application.db")).unwrap());
    let schema = super::PublicSchema::build(
        super::query::Query::default(),
        super::mutation::Mutation::default(),
        crate::graphql::subscriptions::Subscription::default(),
    )
    .data(db.clone())
    .data(tokio::sync::broadcast::channel::<plain_rs::infrastructure::events::WsEvent>(4).0)
    .finish();
    let path = plain_libs::serde_json::to_string(&directory.path().join("Documents")).unwrap();
    let save = format!(r#"mutation {{ saveVolumeBookmark(path:{path},bookmark:"AAj/") {{ id }} }}"#);
    let response = schema.execute(Request::new(&save).data(RequestOrigin::Local)).await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let entries = db.volume_bookmarks().unwrap();
    assert_eq!(entries[0].bookmark, [0, 8, 255]);
    let id = &entries[0].id;
    let remove = format!("mutation {{ deleteVolumeBookmark(id:\"{id}\") }}");

    for operation in [save.as_str(), &remove] {
        let result = schema.execute(Request::new(operation).data(RequestOrigin::Remote)).await;
        assert_eq!(result.errors.len(), 1);
        assert_eq!(result.errors[0].message, "NO_PERMISSION");
    }
    assert_eq!(db.volume_bookmarks().unwrap(), entries);

    let result = schema.execute(Request::new(remove).data(RequestOrigin::Local)).await;
    assert!(result.errors.is_empty(), "{:?}", result.errors);
    assert!(db.volume_bookmarks().unwrap().is_empty());
}

#[test]
fn graphql_client_identifiers_use_id() {
    let sdl = sdl();
    for object in ["App", "Session"] {
        let fields = sdl
            .split(&format!("type {object} {{"))
            .nth(1)
            .unwrap()
            .split('}')
            .next()
            .unwrap();
        assert!(
            fields.lines().any(|line| line.trim() == "clientId: ID!"),
            "{object}.clientId"
        );
    }
    assert!(sdl.contains("renameSession(clientId: ID!, name: String!): Boolean!"));
    assert!(sdl.contains("revokeSession(clientId: ID!): Boolean!"));
}

#[test]
fn dlna_cast_only_accepts_castable_media_types() {
    let sdl = sdl();
    let values = sdl
        .split("enum DlnaCastType {")
        .nth(1)
        .unwrap()
        .split('}')
        .next()
        .unwrap();
    assert_eq!(
        values.split_whitespace().collect::<Vec<_>>(),
        ["AUDIO", "VIDEO", "IMAGE"]
    );
    assert!(sdl.contains("dlnaCast(rendererUdn: String!, url: String!, title: String!, mime: String!, type: DlnaCastType!): Boolean!"));
}

#[test]
fn public_schema_matches_committed_sdl() {
    snapshot::verify_or_write(&sdl());
}

/// The contract shapes every resolver must keep, spelled out so a rename or
/// an optional-turned-required argument cannot pass the snapshot review.
#[test]
fn public_schema_exposes_the_contract_it_has_to_serve() {
    let sdl = sdl();
    assert!(sdl.contains("dbTables: [DbTable!]!"));
    assert!(!sdl.contains("type DbTableInfo"));
    assert!(!sdl.contains("dbTableInfo("));
    assert!(!sdl.contains("dbTableColumns("));
    assert!(!sdl.contains("includeTrashed"));
    assert!(!sdl.contains("embeddedAudioLyrics"));
    assert!(sdl.contains("httpServer: HttpServer!"));
    assert!(sdl.contains("restartHttpServer(httpPort: Int, httpsPort: Int): HttpServerState!"));
    assert!(sdl.contains("acquireMdnsDebugSession(token: String!): Boolean!"));
    assert!(sdl.contains("releaseMdnsDebugSession(token: String!): Boolean!"));
    assert!(
        sdl.lines()
            .any(|line| line.trim() == "keyValue(key: String!): JSON")
    );
    assert!(sdl.contains("setKeyValue(key: String!, value: JSON!): Boolean!"));
    for removed in [
        "deleteChatItem(",
        "savedValue(",
        "setSavedValue(",
        "resetPassword:",
        "resetUrlToken:",
        "resetAdbToken:",
        "setNotificationFilterMode(",
        "clearNotificationFilterApps:",
        "pairingCode:",
        "isPairingRequestCurrent(",
        "logoutPeer(",
        "controlPeerStatus(",
        "filePaths(",
        "importNoteImage(",
        "importPomodoroSound(",
        "dlnaReceiver:",
        "controlDlnaReceiver(",
        "scanHistory:",
        "addScanHistory(",
        "removeScanHistory(",
        "input DlnaReceiverInput",
        "enum DlnaReceiverAction",
        "enum PeerStatusAction",
        "tlsCertificateSignature:",
        "updatePeerName(",
        "sharedLinkInfo(",
        "sharedFileUrl(",
        "closeAllWebSocketSessions:",
        "deleteClipboardItemsByIds(",
        "recordClipboard(",
        "createChatItem(",
        "replaceChatFiles(",
        "publishMdns:",
        "browseFiles(",
        "type FilePage",
        "enqueueAudios(",
        "deletePlaylistVideos(",
        "clearChatItems(",
        "videoPlayProgress(",
        "deleteVideoPlayProgress(",
        "startMdnsReceiver:",
        "dlnaReceiverRules:",
        "prewarmPeerTransport(",
        "type PeerPrewarmAdvertisement",
        "imageModelsState:",
        "onlineClientIds:",
        "activePeerTransfers:",
        "playAudio(",
        "audioPlayTrack(",
        "advanceAudioSelection(",
        "type AudioSelection {",
        "audioOverview:",
        "type AudioOverview {",
        "enum AudioSelectionAction {",
        "audioPlayPath(",
        "type AudioPlaybackState {",
        "audioCommand(",
        "enum AudioCommandAction",
        "mediaIds(",
        "pauseSharedDownload(",
        "resumeSharedDownload(",
        "type ActivePeerTransfer",
        "enum TransportType",
        "type ImageModelsState",
        "input ClipboardRecordInput",
        "type ClipboardRecordResult",
        "playAudioByPath(",
        "callIds(",
        "contactIds(",
        "skipPomodoro:",
        "pomodoroTotalCompleted:",
        "respondChannelInvite(",
        "sendChatText(",
        "feedPreview(",
        "type FeedPreview",
        "sendChatItem(",
        "latestChatItems:",
        "addAudioPlaylistMedia(",
        "imageEditorProjectItems(",
        "renameFilePath(",
        "searchImages(",
        "searchImageCount(",
        "semanticImageSearch(",
        "SemanticImageMatch",
        "audioPlayHistoryCount:",
        "startMdnsDiscovery:",
        "stopMdnsDiscovery:",
        "restartMdnsDiscovery:",
        "updateMdnsPublication:",
        "unpublishMdns:",
        "setMdnsCapture(",
        "updateSettings(",
        "updateSystemSettings(",
        "input SettingsInput {",
        "input SystemSettingsInput {",
        "SystemSettingsAction",
        "type SettingsUpdate",
        "forwardChatItems(",
        "sendShare(",
        "sendFolderShare(",
        "shareAuth(",
        "shareToken(",
        "shareMessageContent(",
        "resolveSharePath(",
        "resolveShareFile(",
        "browseShare(",
        "shareZipEntries(",
        "createCopyTask(",
        "createMoveTask(",
        "updateFeedUrl(",
        "planSharedDownload(",
        "type SharedDownloadPlan",
        "type SharedDownloadTarget",
        "selectNextAudio(",
        "audioArtistPlayCounts:",
        "audioQueuedMediaIds:",
        "type AudioArtistPlayCount",
        "releaseImageModelMemory:",
    ] {
        assert!(!sdl.contains(removed), "Retired root/type: {removed}");
    }
    assert!(sdl.contains(
        "images(query: String!, offset: Int!, limit: Int!, sortBy: ImageSortBy!): [Image!]!"
    ));
    assert!(sdl.contains("imageCount(query: String!): Int!"));
    assert!(sdl.contains("dlnaSenderState: DlnaSenderState!"));
    let subscription = sdl
        .split("type Subscription {")
        .nth(1)
        .unwrap()
        .split('}')
        .next()
        .unwrap();
    assert!(subscription.contains("dlnaSenderChanged: DlnaSenderState!"));
    let image = sdl
        .split("type Image implements MediaItem {")
        .nth(1)
        .unwrap()
        .split('}')
        .next()
        .unwrap();
    assert!(!image.contains("durationMs"));
    assert!(sdl.contains("audioLyricsByPath(path: String!): String"));
    assert!(!sdl.contains("smsIds("));
    let playback = sdl
        .split("type AudioPlayback {")
        .nth(1)
        .unwrap()
        .split('}')
        .next()
        .unwrap();
    assert!(playback.contains("mediaId: ID\n"));
    assert!(playback.contains("path: String\n"));
    assert!(!playback.contains("currentPath"));
    assert!(sdl.contains("lastSeen: Instant!"));
    let pairing_input = sdl
        .split("input PairPeerInput {")
        .nth(1)
        .unwrap()
        .split('}')
        .next()
        .unwrap();
    for field in ["mode: PairingMode!", "password: String"] {
        assert!(pairing_input.contains(field));
    }
    for obsolete in [
        "id:",
        "host:",
        "generation:",
        "confirm:",
        "name:",
        "ips:",
        "lastSeen:",
        "deviceType:",
    ] {
        assert!(!pairing_input.contains(obsolete));
    }
    assert!(!sdl.contains("enum MediaAction {"));
    assert!(!sdl.contains("fetchBookmarkMetadata("));
    assert!(sdl.contains("faviconUrl: String"));
    assert!(sdl.contains("TTY_TDD"));
    assert!(!sdl.contains("TTY_DDD"));
    for field in [
        "packages(query: String!, offset: Int!, limit: Int!, sortBy: FileSortBy!): [Package!]!",
        "packageStatuses(ids: [ID!]!): [PackageStatus!]!",
        "packageCount(query: String!): Int!",
        "notifications(query: String!, offset: Int!, limit: Int!): [Notification!]!",
        "notificationCount(query: String!): Int!",
        "uninstallPackages(ids: [ID!]!): Boolean!",
        "installPackage(path: String!): PackageInstallPending!",
        "deleteNotifications(ids: [ID!]!): ActionResult!",
        "replyNotification(id: ID!, actionIndex: Int!, text: String!): Boolean!",
        "clipboardItems(query: String!, offset: Int!, limit: Int!): [ClipboardItem!]!",
        "clipboardItemCount(query: String!): Int!",
        r#"setClipboard(text: String!, label: String! = "", sensitive: Boolean! = false): Boolean!"#,
        "deleteClipboardItems(query: String!): ActionResult!",
        "contacts(query: String!, offset: Int!, limit: Int!): [Contact!]!",
        "contactCount(query: String!): Int!",
        "contactSources: [ContactSource!]!",
        "contactGroups: [ContactGroup!]!",
        "createContact(input: ContactInput!): Contact!",
        "updateContact(id: ID!, input: ContactInput!): Contact!",
        "deleteContacts(query: String!): ActionResult!",
        "createContactGroup(name: String!, accountName: String!, accountType: String!): ContactGroup!",
        "updateContactGroup(id: ID!, name: String!): ContactGroup!",
        "deleteContactGroup(id: ID!): Boolean!",
        "sms(query: String!, offset: Int!, limit: Int!): [Sms!]!",
        "smsCount(query: String!): Int!",
        "smsBoxCounts: SmsCounts!",
        "smsConversations(query: String!, offset: Int!, limit: Int!): [SmsConversation!]!",
        "smsConversationCount(query: String!): Int!",
        "archivedSmsConversations(query: String!, offset: Int!, limit: Int!): [SmsConversation!]!",
        "archiveSmsConversation(id: ID!): Boolean!",
        "unarchiveSmsConversation(id: ID!): Boolean!",
        "trashSms(query: String!): ActionResult!",
        "restoreSms(query: String!): ActionResult!",
        "deleteSms(query: String!): ActionResult!",
        "sendSms(number: String!, body: String!, attachmentPaths: [String!]! = [], subscriptionId: Int, requestId: String!): SmsSendReceipt!",
        "calls(query: String!, offset: Int!, limit: Int!): [Call!]!",
        "callCount(query: String!): Int!",
        "call(number: String!, showDialer: Boolean!): Boolean!",
        "deleteCalls(query: String!): ActionResult!",
        "isScreenMirroring: Boolean!",
        "screenMirrorVideoCodec: ScreenMirrorVideoCodec",
        "screenMirrorControlEnabled: Boolean!",
        "screenMirrorQuality: ScreenMirrorQuality!",
        "startScreenMirror(audio: Boolean!): Boolean!",
        "requestScreenMirrorAudio: Boolean!",
        "stopScreenMirror: Boolean!",
        "updateScreenMirrorQuality(mode: ScreenMirrorMode!): Boolean!",
        "requestScreenMirrorKeyFrame: Boolean!",
        "imageSearchStatus: ImageSearchStatus!",
        "enableImageSearch: Boolean!",
        "disableImageSearch: Boolean!",
        "cancelImageModelDownload: Boolean!",
        "startImageIndex(force: Boolean): Boolean!",
        "cancelImageIndex: Boolean!",
        "openAccessibilitySettings: Boolean!",
        "requestAccess(feature: AccessFeature!): Boolean!",
        "appFiles(query: String!, offset: Int!, limit: Int!): [AppFile!]!",
        "appFileCount(query: String!): Int!",
        "bookmark(id: ID!): Bookmark",
        "bookmarks: [Bookmark!]!",
        "pageMetadata(url: String!): PageMetadata!",
        "bookmarkGroups: [BookmarkGroup!]!",
        "addBookmarks(urls: [String!]!, groupId: ID): [Bookmark!]!",
        "updateBookmark(id: ID!, input: BookmarkInput!): Bookmark!",
        "deleteBookmarks(ids: [ID!]!): ActionResult!",
        "recordBookmarkClick(id: ID!): Boolean!",
        "createBookmarkGroup(name: String!): BookmarkGroup!",
        "updateBookmarkGroup(id: ID!, name: String!, collapsed: Boolean!, sortOrder: Int!): BookmarkGroup!",
        "deleteBookmarkGroup(id: ID!): Boolean!",
        "pomodoroSettings: PomodoroSettings!",
        "pomodoroToday: PomodoroToday!",
        "startPomodoro(durationSec: Int!): PomodoroToday!",
        "pausePomodoro: PomodoroToday!",
        "stopPomodoro: PomodoroToday!",
        "setPomodoroRemainingTime(remainingSec: Int!): PomodoroToday!",
        "imageEditorProjects: [ImageEditorProjectSummary!]!",
        "imageEditorProject(id: ID!): ImageEditorProject",
        "saveImageEditorProject(id: ID!, input: ImageEditorProjectInput!): ImageEditorProject!",
        "deleteImageEditorProject(id: ID!): Boolean!",
        "broadcastImageEditorUpdate(id: ID!, update: String!): Boolean!",
        "noteCount(query: String!): Int!",
        "note(id: ID!): Note",
        "notes(query: String!, offset: Int!, limit: Int!): [Note!]!",
        "createNote(input: NoteInput!): Note!",
        "updateNote(id: ID!, input: NoteInput!): Note!",
        "saveFeedEntriesToNotes(query: String!): [ID!]!",
        "trashNotes(query: String!): ActionResult!",
        "restoreNotes(query: String!): ActionResult!",
        "deleteNotes(query: String!): ActionResult!",
        "exportNotes(query: String!): String!",
        "feedSyncStates: [FeedSyncState!]!",
        "fetchFeedTitle(url: String!): String!",
        "feed(id: ID!): Feed",
        "feeds: [Feed!]!",
        "feedEntryCounts: [FeedEntryCount!]!",
        "feedEntryCount(query: String!): Int!",
        "feedEntry(id: ID!): FeedEntry",
        "feedEntries(query: String!, offset: Int!, limit: Int!): [FeedEntry!]!",
        "updateFeed(id: ID!, name: String, fetchContent: Boolean, url: String): Feed!",
        "markFeedEntriesRead(query: String!, read: Boolean!): ActionResult!",
        "syncFeeds(id: ID): Boolean!",
        "updateFeed(id: ID!, name: String, fetchContent: Boolean, url: String): Feed!",
        "createFeed(url: String!, fetchContent: Boolean!, name: String): Feed!",
        "importFeeds(content: String!): Boolean!",
        "exportFeeds: String!",
        "deleteFeed(id: ID!): Boolean!",
        "syncFeedEntryContent(id: ID!): FeedEntry!",
        "deleteFeedEntries(query: String!): ActionResult!",
        "audioCount(query: String!): Int!",
        "audios(query: String!, offset: Int!, limit: Int!, sortBy: AudioSortBy!): [Audio!]!",
        "audioLyrics(mediaId: ID!): String",
        "audioQueueItems(query: String!, offset: Int!, limit: Int!): [AudioItem!]!",
        "audioQueueItemCount(query: String!): Int!",
        "audioPlayback: AudioPlayback!",
        "audioPlaylists: [AudioPlaylist!]!",
        "audioPlaylistItems(id: ID!, query: String!, offset: Int!, limit: Int!, sortBy: AudioSortBy!): [AudioItem!]!",
        "audioPlaylistItemCount(id: ID!, query: String!): Int!",
        "recordMediaPlay(mediaId: ID!, type: PlaybackType!, positionMs: Long!): Boolean!",
        "saveMediaPlayProgress(mediaId: ID!, type: PlaybackType!, positionMs: Long!): Boolean!",
        "mediaPlayHistory(query: String!, offset: Int!, limit: Int!): [MediaPlayHistory!]!",
        "selectAudio(mediaId: ID!): AudioItem!",
        "audioArtists: [AudioArtist!]!",
        "selectAudioByPath(path: String!): AudioItem!",
        "updateAudioPlayMode(mode: MediaPlayMode!): Boolean!",
        "clearAudioQueue: Boolean!",
        "removeAudioFromQueue(mediaId: ID!): Boolean!",
        "addAudioToQueue(query: String!): Boolean!",
        "reorderAudioQueue(mediaIds: [ID!]!): Boolean!",
        "createAudioPlaylist(name: String!): AudioPlaylist!",
        "updateAudioPlaylist(id: ID!, name: String!): AudioPlaylist!",
        "deleteAudioPlaylist(id: ID!): Boolean!",
        "addAudioPlaylistItems(id: ID!, query: String!): Boolean!",
        "removeAudioPlaylistItems(id: ID!, query: String!): ActionResult!",
        "chatChannels: [ChatChannel!]!",
        "syncChatChannels: Boolean!",
        "chatItems(query: String!, offset: Int!, limit: Int!, sortBy: ChatSortBy!): [ChatItem!]!",
        "chatConversations: [ChatConversation!]!",
        "acceptChatChannelInvite(id: ID!): Boolean!",
        "declineChatChannelInvite(id: ID!): Boolean!",
        "addAudioPlaylistItems(id: ID!, query: String!): Boolean!",
        "renameFile(path: String!, name: String!): String",
        "sendChatItems(id: ID!, targets: [String!]!, content: ChatContentInput!): [ChatItem!]!",
        "deleteChatItems(query: String!): ActionResult!",
        "retryChatItem(id: ID!, recipientIds: [ID!]): ChatItem!",
        "createChatChannel(name: String!): ChatChannel!",
        "updateChatChannel(id: ID!, name: String!): ChatChannel!",
        "deleteChatChannel(id: ID!): Boolean!",
        "leaveChatChannel(id: ID!): Boolean!",
        "addChatChannelMember(id: ID!, peerId: ID!): ChatChannel!",
        "removeChatChannelMember(id: ID!, peerId: ID!): ChatChannel!",
        "acceptChatChannelInvite(id: ID!): Boolean!",
        "declineChatChannelInvite(id: ID!): Boolean!",
        "peers: [Peer!]!",
        "sims: [Sim!]!",
        "pairPeer(peerId: ID!, input: PairPeerInput!): Boolean!",
        "cancelPairing(peerId: ID!): Boolean!",
        "respondToPairing(peerId: ID!, accepted: Boolean!): Boolean!",
        "deletePeer(peerId: ID!): Boolean!",
        "unpairPeer(peerId: ID!): Boolean!",
    ] {
        assert!(sdl.contains(field), "missing {field}");
    }
    assert!(!sdl.contains("deliverChatItem("));
    assert!(
        sdl.contains("replyActions: [String!]!"),
        "replyActions renamed"
    );
    let tag_body = sdl
        .split("type Tag {")
        .nth(1)
        .and_then(|rest| rest.split_once('}'))
        .map(|(body, _)| body)
        .unwrap_or_default();
    let mut tag_fields = Vec::new();
    let mut in_description = false;
    for line in tag_body.lines() {
        let line = line.trim();
        if in_description {
            if line.ends_with("\"\"\"") {
                in_description = false;
            }
            continue;
        }
        if line == "\"\"\"" {
            in_description = true;
            continue;
        }
        if !line.is_empty() {
            tag_fields.push(line);
        }
    }
    assert_eq!(
        tag_fields,
        ["id: ID!", "name: String!", "type: DataType!", "count: Int!"],
        "shared Tag shape drifted:\n{}",
        sdl.split("type Tag {")
            .nth(1)
            .map(|rest| format!("type Tag {{{rest}"))
            .unwrap_or_default()
    );
    for field in [
        "serialNumber: String!",
        "validFrom: Instant!",
        "validTo: Instant!",
    ] {
        assert!(sdl.contains(field), "certificate field renamed: {field}");
    }
}

/// Rendering the SDL cannot tell a working resolver from one whose
/// `ctx.data::<T>()` was never registered — both print the same field, and
/// both satisfy the snapshot and contract assertions above. The pomodoro and
/// feed-sync roots shipped that way: present in every snapshot, broken for
/// every client (`Data Arc<...> does not exist`), because their services were
/// registered as `Arc<Arc<_>>`.
#[tokio::test]
async fn public_schema_pomodoro_roots_execute() {
    let db = Arc::new(Db::open(std::path::Path::new(":memory:")).unwrap());
    let dir = plain_libs::temporary::tempdir().unwrap();
    let prefs = Arc::new(Prefs::load(&dir.path().join("prefs.json")).unwrap());
    let (events, _) = tokio::sync::broadcast::channel(16);
    let schema = build(
        Arc::new(plain_rs::infrastructure::host::bridge::Host::default()),
        events,
        prefs,
        db,
        dir.path().to_path_buf(),
    );

    for query in [
        "{ pomodoroToday { date completedCount } }",
        "{ pomodoroSettings { workDurationMin } }",
        "{ feedSyncStates { feedId status } }",
        "{ feeds { id name } }",
    ] {
        let response = schema.execute(query).await;
        assert!(
            response.errors.is_empty(),
            "{query} -> {:?}",
            response.errors
        );
    }
}

/// Scalars and enums a probe can ask for without pulling in a whole object
/// graph; anything else is skipped as a selection leaf.
const PROBE_LEAVES: [&str; 16] = [
    "Int",
    "String",
    "Boolean",
    "Float",
    "ID",
    "Long",
    "Instant",
    "JSON",
    "DateTime",
    "FileSortBy",
    "ImageSortBy",
    "VideoSortBy",
    "DocSortBy",
    "AudioSortBy",
    "MediaDataType",
    "DataType",
];

/// Parses the committed SDL into `(type name, field, field type)` triples.
/// Deliberately a dumb line reader: the SDL is already frozen against the
/// built schema by the test above, so this only has to be consistent with it.
///
/// Two things this has to get right, both of which silently turn the walk
/// into a no-op rather than into an error:
///   * every braced block counts, not just `type` — otherwise an `enum`'s
///     values land on whichever type happened to precede it;
///   * a field's type is whatever follows the *argument list's* closing
///     paren. Splitting on the first colon reads `offset: Int!` as the type
///     and leaves every root that takes arguments unprobeable;
///   * a `"""` description can span lines and its continuation lines look
///     exactly like fields, colon and all.
fn sdl_fields(sdl: &str) -> Vec<(String, String, String)> {
    let mut out = Vec::new();
    let mut owner = String::new();
    let mut depth = 0usize;
    let mut in_description = false;
    for raw in sdl.lines() {
        let line = raw.trim();
        if in_description {
            if line.ends_with("\"\"\"") {
                in_description = false;
            }
            continue;
        }
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let keyword = line.split_whitespace().next().filter(|k| {
            matches!(
                *k,
                "type" | "interface" | "input" | "enum" | "scalar" | "union"
            )
        });
        if let Some(keyword) = keyword {
            if line.ends_with('{') {
                depth += 1;
                owner = if matches!(keyword, "type" | "interface") {
                    line.split_whitespace()
                        .nth(1)
                        .unwrap_or_default()
                        .to_string()
                } else {
                    String::new()
                };
                continue;
            }
        }
        if line.starts_with('}') {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                owner.clear();
            }
            continue;
        }
        if line.starts_with("\"\"\"") {
            // A one-line description opens and closes on the same line; only an
            // unterminated one puts the parser into description mode.
            // A bare `"""` on its own line opens a block that ends on some
            // later line, so length matters as much as the suffix.
            in_description = !(line.ends_with("\"\"\"") && line.len() > 3);
            continue;
        }
        if owner.is_empty() {
            continue;
        }
        let (field, ty) = match line.find('(') {
            Some(open) => {
                let close = line[open..]
                    .find(')')
                    .map(|i| i + open)
                    .unwrap_or_else(|| line.len() - 1);
                (
                    line[..open].trim().to_string(),
                    line[close + 1..].trim_start_matches(':').trim().to_string(),
                )
            }
            None => match line.split_once(':') {
                Some((n, t)) => (n.trim().to_string(), t.trim().to_string()),
                None => continue,
            },
        };
        if !field.is_empty() && !field.contains(' ') {
            out.push((owner.clone(), field, ty));
        }
    }
    out
}

/// Enum names in the SDL. An enum is a leaf for query purposes — it needs no
/// selection set — so it belongs with the scalars, not with the objects.
fn sdl_enums(sdl: &str) -> Vec<String> {
    sdl.lines()
        .map(str::trim)
        .filter(|l| l.starts_with("enum ") && l.ends_with('{'))
        .filter_map(|l| l.split_whitespace().nth(1).map(str::to_string))
        .collect()
}

/// Strip list and non-null wrappers down to the named type. Order matters:
/// `[AppFile!]!` does not yield to trim_start/trim_end pairs, because the
/// trailing `!` sits outside the closing bracket.
fn base_type(ty: &str) -> String {
    ty.trim()
        .chars()
        .filter(|c| !matches!(c, '[' | ']' | '!'))
        .collect()
}

#[tokio::test]
async fn no_root_field_fails_for_unregistered_schema_data() {
    let db = Arc::new(Db::open(std::path::Path::new(":memory:")).unwrap());
    let dir = plain_libs::temporary::tempdir().unwrap();
    let prefs = Arc::new(Prefs::load(&dir.path().join("prefs.json")).unwrap());
    let (events, _) = tokio::sync::broadcast::channel(16);
    let probe_prefs = prefs.clone();
    let host = Arc::new(plain_rs::infrastructure::host::bridge::Host::default());
    let (generation, mut requests) = host.connect();
    let responses = host.clone();
    let provider = tokio::spawn(async move {
        while let Some(request) = requests.recv().await {
            responses.reply(generation, plain_libs::serde_json::json!({"id":request["id"],"error":"platform unavailable in schema registration probe"})).unwrap();
        }
    });
    let schema = build(host.clone(), events, prefs, db, dir.path().to_path_buf());

    let sdl = schema.sdl();
    let fields = sdl_fields(&sdl);
    let enums = sdl_enums(&sdl);
    let is_leaf = |ty: &str| PROBE_LEAVES.contains(&ty) || enums.iter().any(|e| e == ty);
    let leaves = |ty: &str| -> Vec<String> {
        let ty = base_type(ty);
        fields
            .iter()
            .filter(|(owner, _, _)| owner.as_str() == ty)
            .filter(|(_, _, field_ty)| is_leaf(&base_type(field_ty)))
            .map(|(_, name, _)| name.clone())
            .take(3)
            .collect()
    };

    let roots: Vec<(String, String)> = fields
        .iter()
        .filter(|(owner, _, _)| owner == "Query")
        .map(|(_, name, ty)| (name.clone(), ty.clone()))
        .collect();

    let mut unregistered = Vec::new();
    let mut unwalkable = Vec::new();
    // Request-scoped resolvers use a genuine server state.
    let mut config = plain_rs::infrastructure::platform::startup::config();
    config.cache_dir = Some(dir.path().join("cache").to_string_lossy().into_owned());
    let server = crate::server::ContentServer::start_core_with_config(
        dir.path(),
        &plain_libs::utils::base64::base64_encode(&[7; 32]),
        probe_prefs,
        config,
    )
    .expect("probe server");
    let state_host = server.runtime_state().host.clone();
    let (state_generation, mut state_requests) = state_host.connect();
    let state_responses = state_host.clone();
    let state_provider = tokio::spawn(async move {
        while let Some(request) = state_requests.recv().await {
            state_responses.reply(state_generation, plain_libs::serde_json::json!({"id":request["id"],"error":"platform unavailable in schema registration probe"})).unwrap();
        }
    });
    for (name, ty) in &roots {
        let base = base_type(ty);
        let mut selection = leaves(ty);
        if selection.is_empty() && !is_leaf(&base) {
            selection.push("__typename".into());
        }
        // An object type queried without a selection set fails validation before
        // any resolver runs — the probe would look "covered" while testing
        // nothing. Skipping those silently is exactly how feedSyncStates went
        // unchecked here, so an unwalkable root is a failure, not a gap.
        if selection.is_empty() && !is_leaf(&base) {
            unwalkable.push(format!("{name}: {base} has no probeable leaf field"));
            continue;
        }
        let query = if selection.is_empty() {
            format!("{{ {name} }}")
        } else {
            format!("{{ {name} {{ {} }} }}", selection.join(" "))
        };
        let response = crate::graphql::executor::execute_graphql(
            &schema,
            plain_graphql::Request::new(query.as_str()),
            crate::graphql::executor::RequestContext::local(server.runtime_state()),
        )
        .await;
        for error in response.errors {
            if error.message.contains("does not exist") {
                unregistered.push(format!("{name}: {}", error.message));
            }
        }
    }

    host.disconnect(generation);
    state_host.disconnect(state_generation);
    provider.await.unwrap();
    state_provider.await.unwrap();
    server.stop_core().await;
    assert!(
        unwalkable.is_empty(),
        "roots this probe could not reach at all: {unwalkable:#?}"
    );
    assert!(roots.len() > 50, "only walked {} roots", roots.len());
    assert!(
        unregistered.is_empty(),
        "roots that resolve nothing because their schema data was never \
         registered: {unregistered:#?}"
    );
}

#[test]
fn download_controls_are_mutations_and_never_queries() {
    let schema = sdl();
    let query = schema
        .split("type Query {")
        .nth(1)
        .unwrap()
        .split('}')
        .next()
        .unwrap();
    let mutation = schema
        .split("type Mutation {")
        .nth(1)
        .unwrap()
        .split('}')
        .next()
        .unwrap();
    for field in [
        "createDownload",
        "cancelDownload",
        "removeDownload",
        "pauseDownload",
        "resumeDownload",
        "retryDownload",
    ] {
        assert!(
            !query.contains(&format!("{field}(")),
            "{field} must not run as a query"
        );
        assert!(mutation.contains(&format!("{field}(")), "missing {field}");
    }
}

#[test]
fn media_types_preserve_the_shared_interface() {
    let sdl = sdl();
    for name in ["Audio", "Image", "Video", "Doc"] {
        assert!(sdl.contains(&format!("type {name} implements MediaItem {{")));
    }
    let interface = sdl
        .split("interface MediaItem {")
        .nth(1)
        .unwrap()
        .split('}')
        .next()
        .unwrap();
    for field in [
        "id: ID!",
        "title: String!",
        "path: String!",
        "size: Long!",
        "bucketId: ID!",
        "createdAt: Instant!",
        "updatedAt: Instant!",
    ] {
        assert!(interface.contains(field), "missing {field}");
    }
}

#[tokio::test]
async fn deployed_schema_exposes_platform_fields_and_subscriptions_on_every_host() {
    let db = Arc::new(Db::open(std::path::Path::new(":memory:")).unwrap());
    let dir = plain_libs::temporary::tempdir().unwrap();
    let prefs = Arc::new(Prefs::load(&dir.path().join("prefs.json")).unwrap());
    let (events, _) = tokio::sync::broadcast::channel(16);
    let schema = build(
        Arc::new(plain_rs::infrastructure::host::bridge::Host::default()),
        events,
        prefs,
        db,
        dir.path().to_path_buf(),
    );
    let response = schema.execute("{ __schema { queryType { fields { name } } mutationType { fields { name } } subscriptionType { fields { name } } types { name } } }").await;
    assert!(response.errors.is_empty(), "{:?}", response.errors);
    let data = response.data.into_json().unwrap();
    let root = &data["__schema"];
    for (kind, required) in [
        (
            "queryType",
            &[
                "contacts",
                "contactCount",
                "calls",
                "callCount",
                "sms",
                "smsCount",
                "packages",
            ][..],
        ),
        (
            "mutationType",
            &[
                "sendSms",
                "deleteContacts",
                "deleteCalls",
                "uninstallPackages",
            ][..],
        ),
        ("subscriptionType", &["smsChanged", "smsSendResult"][..]),
    ] {
        let fields: Vec<_> = root[kind]["fields"]
            .as_array()
            .unwrap()
            .iter()
            .map(|value| value["name"].as_str().unwrap())
            .collect();
        for field in required {
            assert!(fields.contains(field), "{kind}.{field} missing");
        }
    }
    let names: Vec<_> = root["types"]
        .as_array()
        .unwrap()
        .iter()
        .map(|value| value["name"].as_str().unwrap())
        .collect();
    for name in ["Contact", "Call", "Sms", "SmsSendResult", "SmsSendReceipt"] {
        assert!(names.contains(&name), "type {name} missing");
    }
    for field in ["smsChanged", "smsSendResult"] {
        assert_eq!(
            crate::graphql::subscriptions::operation::spec(&plain_graphql::Request::new(format!(
                "subscription {{ {field} }}"
            )))
            .unwrap()
            .field,
            field
        );
    }
}

#[test]
fn closed_fields_keep_named_enums_and_required_wrappers() {
    let schema = sdl();
    for (kind, name, field, expected) in [
        ("type", "NearbyDevice", "deviceType", "DeviceType!"),
        ("type", "NearbyDevice", "status", "PeerStatus!"),
        (
            "type",
            "NearbyDevice",
            "discoveryMethods",
            "[DiscoveryMethod!]!",
        ),
        ("type", "Session", "type", "SessionType!"),
        ("type", "Session", "appName", "String!"),
        ("type", "Session", "appVersion", "String!"),
        ("type", "PairingRequestNotice", "deviceType", "DeviceType!"),
        (
            "type",
            "ImageModelsUpdate",
            "status",
            "ImageSearchStatusType!",
        ),
        ("type", "MdnsPacket", "direction", "MdnsPacketDirection!"),
        ("type", "FeedSyncState", "status", "FeedWorkerStatus!"),
    ] {
        let header = format!("{kind} {name} {{");
        let body = schema
            .split(header.as_str())
            .nth(1)
            .unwrap_or_else(|| panic!("missing {name}"));
        let prefix = format!("{field}: ");
        let actual = body
            .split('}')
            .next()
            .unwrap()
            .lines()
            .map(str::trim)
            .find_map(|line| line.strip_prefix(prefix.as_str()))
            .unwrap_or_else(|| panic!("missing {name}.{field}"));
        assert_eq!(actual, expected, "{name}.{field}");
    }
    for (name, expected) in [
        ("DeviceType", "COMPUTER PHONE TABLET TV NAS OTHER"),
        ("PeerStatus", "PAIRED UNPAIRED CHANNEL"),
        ("DiscoveryMethod", "LAN BLE QR"),
        ("SessionType", "LOGIN API_TOKEN"),
        (
            "ImageSearchStatusType",
            "UNAVAILABLE DOWNLOADING LOADING READY ERROR",
        ),
        ("MdnsPacketDirection", "IN OUT"),
        (
            "FeedWorkerStatus",
            "QUEUED RUNNING CANCELED COMPLETED ERROR",
        ),
    ] {
        let header = format!("enum {name} {{");
        let body = schema
            .split(header.as_str())
            .nth(1)
            .unwrap_or_else(|| panic!("missing enum {name}"));
        let actual: std::collections::BTreeSet<_> =
            body.split('}').next().unwrap().split_whitespace().collect();
        let expected: std::collections::BTreeSet<_> = expected.split_whitespace().collect();
        assert_eq!(actual, expected, "{name}");
    }
}

#[test]
fn access_feature_contract_has_exact_values_and_wrappers() {
    let sdl = sdl();
    let body = sdl
        .split("enum AccessFeature {")
        .nth(1)
        .unwrap()
        .split('}')
        .next()
        .unwrap();
    let values: Vec<_> = body.split_whitespace().collect();
    assert_eq!(
        values,
        [
            "IMAGES",
            "VIDEOS",
            "AUDIO",
            "DOCS",
            "FILES",
            "CONTACTS",
            "SMS",
            "CALLS",
            "CALL_PHONE",
            "PHONE_NUMBER",
            "APPS",
            "NOTIFICATIONS",
            "CLIPBOARD",
            "ADB",
            "HARDWARE_SPEAKER",
            "HARDWARE_MICROPHONE",
            "HARDWARE_CAMERA",
        ]
    );
    assert!(sdl.contains("access: [AccessFeature!]!"));
    assert!(sdl.contains("requestAccess(feature: AccessFeature!): Boolean!"));
}

#[path = "event_contract.rs"]
mod event_contract;

#[test]
fn legacy_data_upgrade_is_not_in_the_graphql_schema() {
    let schema = sdl();
    for name in [
        "updateLegacyDataUpgrade",
        "legacyDataUpgradeChanged",
        "LegacyDataUpgradeAction",
        "LegacyDataUpgradeStatus",
    ] {
        assert!(!schema.contains(name), "{name} is Android-only");
    }
}

#[test]
fn pairing_commands_have_no_public_ui_state_or_client_record_snapshots() {
    let sdl = sdl();
    for name in [
        "PairingState",
        "PairingPhase",
        "PairingRequestInput",
        "PeerRecordInput",
        "pairingStates",
        "pairingChanged",
    ] {
        assert!(!sdl.contains(name), "obsolete pairing contract: {name}");
    }
    let input = sdl
        .split("input PairPeerInput {")
        .nth(1)
        .unwrap()
        .split('}')
        .next()
        .unwrap();
    assert!(!input.contains("peerId"));
    assert!(input.contains("mode: PairingMode!"));
    assert!(input.contains("password: String"));
    assert_eq!(input.lines().filter(|line| line.contains(':')).count(), 2);
    assert!(sdl.contains("peerFileUrl(peerId: ID!, fileId: String!): String!"));
}

#[test]
fn sms_sending_has_one_mutation_and_one_result_subscription() {
    let schema = sdl();
    assert!(schema.contains("sendSms(number: String!, body: String!, attachmentPaths: [String!]! = [], subscriptionId: Int, requestId: String!): SmsSendReceipt!"));
    let receipt = schema
        .split("type SmsSendReceipt {")
        .nth(1)
        .unwrap()
        .split('}')
        .next()
        .unwrap();
    assert_eq!(
        receipt
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .collect::<Vec<_>>(),
        ["requestId: String!", "requiresConfirmation: Boolean!"]
    );
    let result = schema
        .split("type SmsSendResult {")
        .nth(1)
        .unwrap()
        .split('}')
        .next()
        .unwrap();
    assert!(
        result
            .lines()
            .any(|line| line.trim() == "requestId: String!")
    );
    for retired in [
        "sendMms(",
        "mmsSendResult:",
        "mmsSent:",
        "type MmsSendResult {",
    ] {
        assert!(
            !schema.contains(retired),
            "retired contract remains: {retired}"
        );
    }
}

#[path = "file_index.rs"]
mod file_index;

#[test]
fn each_catalog_exposes_only_its_named_sort_contract() {
    let schema = sdl();
    let common = ["UPDATED_AT_ASC", "UPDATED_AT_DESC", "SIZE_ASC", "SIZE_DESC"];
    for (name, labels, capture) in [
        ("FileSortBy", ["NAME_ASC", "NAME_DESC"], false),
        ("DocSortBy", ["NAME_ASC", "NAME_DESC"], false),
        ("AudioSortBy", ["TITLE_ASC", "TITLE_DESC"], false),
        ("ImageSortBy", ["NAME_ASC", "NAME_DESC"], true),
        ("VideoSortBy", ["NAME_ASC", "NAME_DESC"], true),
    ] {
        let body = schema
            .split(&format!("enum {name} {{"))
            .nth(1)
            .unwrap()
            .split('}')
            .next()
            .unwrap();
        let actual = body.split_whitespace().collect::<Vec<_>>();
        let mut expected = common.to_vec();
        expected.extend(labels);
        if capture {
            expected.push("TAKEN_AT_DESC");
        }
        assert_eq!(actual, expected, "{name}");
    }
    for (field, name) in [
        ("images", "Image"),
        ("videos", "Video"),
        ("audios", "Audio"),
        ("docs", "Doc"),
    ] {
        assert!(schema.contains(&format!(
            "{field}(query: String!, offset: Int!, limit: Int!, sortBy: {name}SortBy!)"
        )));
    }
    assert!(
        schema
            .contains("replaceAudioQueue(query: String!, sortBy: AudioSortBy!, shuffle: Boolean!)")
    );
}

#[tokio::test]
async fn irrelevant_sort_values_fail_before_resolver_context_is_accessed() {
    let schema = super::PublicSchema::build(
        super::query::Query::default(),
        super::mutation::Mutation::default(),
        crate::graphql::subscriptions::Subscription::default(),
    )
    .finish();
    for (field, value, name) in [
        ("audios", "TAKEN_AT_DESC", "AudioSortBy"),
        ("audios", "NAME_ASC", "AudioSortBy"),
        ("docs", "TAKEN_AT_DESC", "DocSortBy"),
        ("images", "TITLE_ASC", "ImageSortBy"),
        ("videos", "UPDATED_AT", "VideoSortBy"),
    ] {
        let response = schema
            .execute(format!(
                r#"{{ {field}(query:"",offset:0,limit:1,sortBy:{value}) {{ __typename }} }}"#
            ))
            .await;
        assert!(!response.errors.is_empty());
        let errors = response
            .errors
            .iter()
            .map(|error| error.message.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        assert!(errors.contains(name) && errors.contains(value), "{errors}");
        assert!(!errors.contains("Data "), "resolver executed: {errors}");
    }
    let response = schema
        .execute(
            r#"{ files(root:"/example",query:"",offset:0,limit:1,sortBy:TAKEN_AT_DESC) { name } }"#,
        )
        .await;
    assert!(response.errors.iter().any(
        |error| error.message.contains("FileSortBy") && error.message.contains("TAKEN_AT_DESC")
    ));
}

#[tokio::test]
async fn public_schema_rejects_excessive_depth_complexity_aliases_and_directives() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let core = crate::server::ContentServer::open(directory.path()).unwrap();
    let schema = core.runtime_state().public.clone();
    let ok = schema.execute("{ __typename }").await;
    assert!(ok.errors.is_empty(), "{:?}", ok.errors);

    let aliases = (0..400)
        .map(|i| format!("a{i}: __typename"))
        .collect::<Vec<_>>()
        .join(" ");
    let directives = format!("{{ __typename {} }}", "@include(if: true) ".repeat(100));
    let complexity = format!("{{ {} }}", "appCacheSize ".repeat(5000));
    let deep = format!(
        "{{ __schema {{ types {{ fields {{ type {{ {}name{} }} }} }} }} }}",
        "ofType { ".repeat(20),
        " }".repeat(20)
    );
    for (label, query) in [
        ("aliases", format!("{{ {aliases} }}")),
        ("directives", directives),
        ("complexity", complexity),
        ("depth", deep),
    ] {
        let response = schema.execute(query).await;
        assert!(
            response
                .errors
                .iter()
                .any(|e| (e.message.contains("cannot be greater") || e.message.contains("too complex") || e.message.contains("too deep") || e.message.contains("nested too deep"))),
            "{label} query should be rejected by a limit: {:?}",
            response.errors
        );
    }
    core.stop_core().await;
}
