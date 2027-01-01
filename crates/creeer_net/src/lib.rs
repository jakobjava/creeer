//! Network protocol, replication and interest management (F5, ADR-0008).
//!
//! The server owns the world; clients are told what is near them ([`interest`]) as snapshots
//! of quantised states ([`quant`], [`snapshot`]) and draw it a little in the past between
//! them ([`interp`]); the player's own avatar is predicted and reconciled ([`predict`]).
//! Everything else that must arrive goes reliably ([`message`]). The messages travel over
//! renet's channels ([`channel`]): in process for a singleplayer game, over UDP
//! ([`udp`]) for a dedicated server, or through a simulated link with latency and loss
//! ([`link`]) in tests.

pub mod channel;
pub mod entity;
mod entity_codec;
pub mod interest;
pub mod interp;
pub mod link;
pub mod message;
pub mod predict;
pub mod quant;
pub mod snapshot;
pub mod udp;

pub use renet;

/// The protocol's version: a client and server speak only if theirs are equal.
/// (44 on g3: struck-member blows and typed refusals. 45, W3-4 on merge:
/// `Command::Wield` becomes `HandTool`, `Kind::Character` drops its catalogue
/// `wields` index, and a drawn `Part` carries its mass. 46, fix-aim 2026-12-11:
/// `Command::StrikeTree` carries the aimed point and look direction, locked with
/// the swing like `Strike`'s target.
/// 50, bench view 2026-12-12 (g3-bench-view): `Command::Stance` and
/// `ServerMessage::Stance` (the server-judged work stance and its measured top).
/// Numbers 47-49 are claimed by parallel branches; the lead renumbers at merge.
/// 51, G3.2 steps 0-1 (g3-heat, renumbered from the branch's 47 at merge): a
/// drawn solid's spec trails its heat state (temperature/moisture/char), save v26.
/// 52, G3.2 metal S1 (g3-metal-pool): a bulk in the item codec trails its
/// solid fraction (the liquid pool), save v27.
/// 53, g3-gate-mount (entered as protocol 52 / save v27 on the branch,
/// renumbered at merge above the pool's 52 and save v28): `MechSpec::CrankPin`/
/// `Slider`, `MechCommand::MountSlider` and replicated crank-slider pitman
/// pairs, save v29.)
/// 54, W3-7 (entered as 47-49 on the branch, renumbered at merge above g3's
/// 53; save v31): `Kind::Tree` and its `TreePart` payload are deleted; a
/// felled tree's stem and branches replicate as ordinary `Kind::Solid`
/// entities, a branch solid carries its tree's seed so the client hangs its
/// foliage in its own material, and a felled crown is one compound body, so a
/// `Kind::Solid` may carry its other bonded pieces (shapes and local poses).)
/// 55, GS-3 (ADR-0071 D2b; save v32 on its branch): `Command::TurnBlade`
/// (tag 31) is deleted — a blow's edge direction is the held tool's own edge
/// axis in its pose at the blow, never by a mode.)
/// 55, marks on solids (save v32): a `SolidSpec` trails its face marks, and
/// a marking point's item codec gains its mark style (tag 5).)
/// 56, measured gear mount (save unchanged at v32): `MechCommand` gains
/// `MountMeasuredGear` (tag 9) and `MechPartView` trails the solid entity a
/// measured gear is made of, so the client draws its cells, not a contour.)
/// 57, GS-7 bond fields (save v33; renumbered at merge above g3's 56): a `Bond` trails its anchor points,
/// carried mass and drag area, so a drawn solid's external bonds carry
/// them; standalone spec bytes always carry every field.)
/// 58, G3.2 S6 alloy castings (save v34; entered as 56 on the branch,
/// renumbered at merge above g3's 57): a `SolidSpec` trails its alloy
/// composition and recorded cooling rate.)
/// 59, GS-3 (ADR-0071 D2b; save v35; entered as 55 on the branch,
/// renumbered at merge above g3's 58): `Command::TurnBlade` (tag 31) is
/// deleted — a blow's edge direction is the held tool's own edge axis in
/// its pose at the blow, never by a mode.)
/// 60, GS-14 (ADR-0071 D2g; save unchanged): `Command::Strip` (tag 20),
/// `Bind` (21) and `BindLying` (23) are deleted — peeling is a graze
/// `Strike` on the held piece, binding is the timed joining queue entered by a
/// `Fasten` contact. Their tags are refused as unknown.
/// 61, pattern transfer (save unchanged at v32 on its branch; entered as 56,
/// renumbered at merge above g3's 60): `Command::PrintPattern` (tag 34)
/// carries a draft pattern to the server to print as a paper sheet.)
/// 62, GS-13 (entered as 61 on the branch above g3's 60; save v37,
/// renumbered at merge above g3's 61):
/// `MechSpec::Saw` trails its tooth pitch (m) and head material id, and
/// `MechSpec::Cam` its hammer head's material id -- a powered head's law
/// comes from its spec's pack row, never a server constant.)
/// 63, hand-work drag strokes (entered as 61 on the branch above g3's 60,
/// tag 34 there; renumbered at merge above g3's 62 to the next free
/// protocol/tag after `PrintPattern`'s 34, save unchanged at g3's v37):
/// `Command::DragAim` (tag 35) + `ItemLook::drag_engages`.
/// 64 (save v39): `SolidSpec` trails `grain_origin` (DVec3) and `paint_seed` (u32)
/// so procedural wood grain and severance paint stay stable across recenters and splits.
/// 65 (save v39 unchanged): `Command::Sleep { seconds }` (tag 36) requests sleep fast-forward.
/// 66 (save v39 unchanged): `ServerMessage::Sparks` (tag 24) carries percussion spark bursts
/// (world position, surface normal, burst thermal energy J) from server strikes to clients.
/// 67 (save v39 unchanged): `Command::Pour { target }` (tag 37) tips a held hollow vessel into
/// a reached hollow vessel for one server-authoritative Torricelli drain pulse.
/// 68 (save v39 unchanged): `Carried::steadies`, what the free hand holds down while the other
/// strikes it (its hands' byte 3 or 4, the body's or the lying thing's id after the grip;
/// ADR-0128).
/// 69 (save v39 unchanged): `Command::Stroke` (tag 38), a blade drawn along a line on something,
/// and `ItemLook::edge`, where that blade is on the tool (ADR-0129).
/// 70 (save v40): `SolidSpec` trails the shavings taken off its faces; `Stroke::swept` and
/// `DrawnEdge::pushed`, an edge pushed over the work (ADR-0130).
/// 71 (save v40 unchanged): `ServerMessage::Marks` (tag 25), what is new of the lines on a solid.
/// 73 (save v40 unchanged): `Laid::grip`, where a hand holds a tool that lies on the ground
/// (ADR-0144).
/// 74 (save v40 unchanged: older ones read as they were): marks of styles 3 and 4, charcoal and
/// its smudge; `Command::Stroke` with nothing in hand rubs a drawn sheet down, and what
/// `Command::PrintPattern` makes comes into the hands (ADR-0148).
/// 75 (save v40 unchanged): `ItemLook::jaws`, a vice's (ADR-0149).
/// 76 (save v40 unchanged): a cut leaves other cells, thin wood stays on (ADR-0150).
/// 77 (save v40 unchanged): `DrawnEdge::wide`, a file's (ADR-0151).
/// 78 (save v40 unchanged): `Command::Knock` (tag 39), what is in hand knocked aside (ADR-0154).
/// 79 (save v40 unchanged): `Stroke::narrow` and `DrawnEdge::thick`, a file on its edge (ADR-0155).
/// 80 (save v40 unchanged): `DrawnEdge::bit`, a brace's, and `Part::twist` (ADR-0157).
/// 81 (save v40 unchanged): `Hold::lays`, what is being put down (ADR-0149).
/// 82 (save v40 unchanged): `Stroke::narrow` of a pushed edge, one shaving across a piece (ADR-0160).
/// 83 (save v42 unchanged): `DrawnEdge::teeth`, for the sound of a stroke (ADR-0037).
/// 84 (save v42 unchanged): `ServerMessage::Matter` (tag 26), what is taken in hand or let go of told
/// without its shape again (ADR-0167).
/// 85 (save v42 unchanged): `ServerMessage::Pouring` (tag 27); `ItemLook::hollow`; `Command::Pour` (tag 37) is gone, a
/// tipped vessel runs out by itself (ADR-0168).
/// 86 (save v42 unchanged): `ItemLook::called`, `grain` and `heat`; `Matter::glow` (ADR-0169).
/// 87 (save v42 unchanged): `Steadied::Held`, what the other hand holds up; `SolidEntity::local_pos`;
/// `TreeCut::cuts` for its `notches` (ADR-0170).
pub const PROTOCOL_VERSION: u32 = 87;
