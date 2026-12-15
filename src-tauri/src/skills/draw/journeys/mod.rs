//! The journeys diagram: a port of the published `flowkit.py`.

pub mod geometry;
pub mod route;
pub mod svg;
pub mod validate;

pub use geometry::{
    place, place_with, screen_cw, JourneyEdge, JourneyGeometry, JourneyKind, JourneyLabel, JourneyLane,
    JourneyNode, JourneyPoint, JourneyRow, LANE_TITLE, ORIGIN_Y, SCREEN_GAP_MAX, SCREEN_RH,
};
pub use svg::{draw, Drawn};
pub use validate::{validate, Edge, Kind, Layout, Node};
