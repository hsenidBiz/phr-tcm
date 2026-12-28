//! MCP (Model Context Protocol) dispatcher, run in-process via `--mcp`.
//! `handle_message` is pure: JSON-RPC message string in, response string
//! out (None for notifications). The bridge call is injected so tests run
//! without stdio or sockets. `run_stdio_proxy` owns the transport framing
//! (newline-delimited stdio) and the HTTP client that proxies to the app's
//! localhost bridge via the handshake file.

mod identity;
mod protocol;
mod catalogue;
mod login_tools;
mod environment_tools;
mod skill_tools;
mod policy;
mod guide_tool;
mod tool_calls;
mod coerce;
mod dispatch;
mod relay;
mod list_watch;
mod bridge;
mod stdio;

pub use identity::*;
pub use protocol::*;
pub use catalogue::*;
pub use policy::*;
pub use guide_tool::*;
pub use tool_calls::*;
pub use coerce::*;
pub use dispatch::*;
pub use relay::*;
pub use list_watch::*;
pub use bridge::*;
pub use stdio::*;

pub type BridgeCall<'a> = &'a dyn Fn(&str, &str, &str) -> Result<(u16, String), String>;
