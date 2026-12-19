pub mod commands;
pub mod worker;
pub(crate) mod worker_dispatch;
pub(crate) mod worker_family;
pub(crate) mod worker_identity;
pub(crate) mod worker_media;
pub(crate) mod worker_ops;
pub(crate) mod worker_ops_extra;
pub(crate) mod worker_prefs;
pub(crate) mod worker_rooms;
pub(crate) mod worker_security;
pub(crate) mod worker_state;
pub(crate) mod worker_sync;

pub use commands::{
    FallbackSearchBridge, GlobalSearchHit, GlobalSearchKind, IdentityExportMode,
    IdentityImportSource, NetEvent, P2pBridgeHandle, P2pStatusView, P2pUiCommand, P2pUiEvent,
    P2pUiSink, RoomViewItem, UiCommand,
};
pub use worker::{spawn_p2p_worker_thread, P2pWorkerConfig};
pub use worker_media::{
    encode_p2p_image_marker, encode_p2p_reaction_marker, parse_p2p_image_display,
    parse_p2p_reaction_marker, IMG_DISPLAY_PREFIX, IMG_MARKER_PREFIX, MAX_INLINE_IMAGE_BYTES,
    REACT_MARKER_PREFIX,
};
