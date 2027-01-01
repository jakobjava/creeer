//! What the game opens with: the tech demo, a server, or a staged place (the start options).

use super::*;

/// How the game starts (`main.rs`).
#[derive(Debug, Default)]
pub(crate) enum Start {
    #[default]
    Demo,
    Connect(std::net::SocketAddr, String),
    Bridge,
    Mech,
    Cog,
    Board(crate::board_site::Lies),
    Forge,
    Sawmill,
    Woodworking,
    /// Clothes on, nothing else, where the first tools can be made (`nothing_site.rs`).
    Nothing,
    /// As that, the first axe made.
    WithAxe,
}

impl Running {
    /// Opens the game begun with nothing (ADR-0170).
    pub(super) fn enter_nothing(&mut self, axe: bool) -> Result<(), String> {
        let (view, camera, site) = crate::nothing_site::view(axe)?;
        self.enter_site(view, camera, "Creëer");
        self.places(site);
        Ok(())
    }

    pub(super) fn start(&mut self, start: Start) -> Result<(), String> {
        let started = match start {
            Start::Demo => Ok(()),
            Start::Connect(server, name) => self.enter_connected(server, &name),
            Start::Bridge => self.enter_bridge(),
            Start::Mech => crate::bridge_site::mech_view()
                .map(|(v, c)| self.enter_site(v, c, "Creëer: mechanical showcase")),
            Start::Cog => self.enter_cog(),
            Start::Board(lies) => crate::board_site::view(lies).map(|(v, site, camera)| {
                self.enter_site(v, camera, "Creëer: one board");
                self.places(site);
            }),
            Start::Woodworking => crate::woodworking_site::view().map(|(v, s)| {
                self.enter_site(v, crate::cog_site::camera(&s), "Creëer: woodworking")
            }),
            Start::Forge => crate::forge_site::view().map(|(v, s)| {
                self.enter_site(v, crate::forge_site::camera(&s), "Creëer: forge clearing");
                self.places(crate::forge_site::places(&s));
            }),
            Start::Nothing => self.enter_nothing(false),
            Start::WithAxe => self.enter_nothing(true),
            Start::Sawmill => crate::sawmill_site::view().map(|(v, s)| {
                self.enter_site(
                    v,
                    crate::sawmill_site::camera(&s),
                    "Creëer: sawmill clearing",
                )
            }),
        };
        self.screen.back = None;
        started
    }
}
