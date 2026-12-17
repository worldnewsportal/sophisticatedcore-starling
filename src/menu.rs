//! The storage menu (StorageContainerMenuBase and its screen), as the mod's own menu type opened with
//! `open_mod_menu`: the storage's slots by page, the upgrade column, and the views of the upgrades (filters,
//! allow/block, match by item or mod, the kind's own switches, the crafting grid) in the same window. The
//! screen itself is `screen.rs`'s registered menu screen, which draws the original Java backgrounds and
//! controls; the state it shows travels in the menu's data slots (`sync`).
//!
//! The engine handles the player's own slots (pickup, place, hotbar swaps, drags) with the real cursor; the
//! mod's slots are Cancel-handled with the same cursor semantics, the cursor written through
//! `ItemPlace::PlayerCursor` in a transaction. Shift-clicks run `Contents::add` and the upgrade rules; the
//! drawn controls (`screen.rs`) come over as menu buttons (`press`).
use mod_api::{
    Compound, Host, HostTransaction, Identifier, ItemStack, MenuClickedEvent, MenuRef,
    MenuReplace, PlayerRef, RecipeInput, ServerHost, Tag, Text,
};

use crate::contents::{self, Contents};
use crate::jukebox::{self, Deck, Repeat, Source};
use crate::places::{self, Loc};
use crate::storage_items::{self, Family, StorageItem};
use crate::upgrades::{self, Kind};

#[derive(Clone, Debug, PartialEq)]
pub enum View {
    Main {
        page: usize,
    },
    /// One filter of an upgrade (see `filter_view`): `key` names which, empty for the upgrade's own.
    Filter {
        slot: usize,
        key: &'static str,
        page: usize,
    },
    /// The tags of a filter, with the item whose tags are offered.
    Tags {
        slot: usize,
        key: &'static str,
        pick: Option<ItemStack>,
        page: usize,
    },
    Crafting {
        slot: usize,
        selected: Option<usize>,
    },
    Jukebox {
        slot: usize,
    },
    /// A cooking upgrade's furnace (and, for the automatic ones, its two filters).
    Cooking {
        slot: usize,
    },
    /// A hopper upgrade's sides and filters.
    Hopper {
        slot: usize,
    },
    /// A stonecutter upgrade's input and recipes.
    Stonecutter {
        slot: usize,
        page: usize,
    },
    /// A smithing upgrade's three slots.
    Smithing {
        slot: usize,
        selected: Option<usize>,
    },
    /// A tank, battery, pump or XP pump upgrade's screen.
    Fluid {
        slot: usize,
    },
}

#[derive(Clone, Debug)]
pub struct Session {
    pub window: i32,
    pub loc: Loc,
    pub id: [i32; 4],
    pub kind: &'static StorageItem,
    /// The storage's slot count (twice the tier's for a double chest).
    pub slots: usize,
    pub view: View,
    pub rows: u8,
    /// Columns on a line of the grid: 9, or 12 for a double chest's own layout.
    pub columns: u8,
    /// A double chest's other half, which shows the lid open too.
    pub also: Option<[i32; 3]>,
}

impl Session {
    /// Rows of storage slots shown at once (at most five; the legacy chest menu's control row is
    /// the last of `rows`).
    pub fn page_rows(&self) -> usize {
        self.rows as usize - 1
    }
    pub fn page_size(&self) -> usize {
        self.page_rows() * self.columns as usize
    }
    pub fn pages(&self) -> usize {
        self.slots.div_ceil(self.page_size()).max(1)
    }
    pub fn control(&self) -> usize {
        self.page_size()
    }
    /// The menu's own slots: the grid region, the legacy control row, and the seven upgrade
    /// column slots (`screen.rs` draws the column; the control row stays as a fallback).
    pub fn own_slots(&self) -> usize {
        self.page_size() + 16
    }
    /// The first of the upgrade column's menu slots.
    pub fn upgrade_base(&self) -> usize {
        self.control() + 9
    }
    /// The declared menu type of this session's screen.
    pub fn menu_id(&self) -> String {
        if self.columns == 12 {
            "sophisticatedcore:storage_12_2".into()
        } else {
            format!("sophisticatedcore:storage_9_{}", self.page_rows())
        }
    }
    /// Which of the menu's slots is upgrade slot `i`, if the click was on one: the legacy control
    /// row's cells, or the drawn upgrade column.
    pub fn upgrade_at(&self, i: usize) -> Option<usize> {
        let base = self.control();
        if (base + 1..base + 8).contains(&i) {
            return Some(i - base - 1);
        }
        let up = self.upgrade_base();
        if (up..up + 7).contains(&i) {
            return Some(i - up);
        }
        None
    }
}

/// A 9-column storage's rows as the legacy chest menu laid them out (the tests, and any client
/// without the mod's screens that still sees the fallback).
fn rows_for(slots: usize) -> u8 {
    (slots.div_ceil(9).clamp(1, 5) + 1) as u8
}

/// The views the screen tells apart, as `screen.rs` reads them from the menu's data slots.
pub const VIEW_MAIN: u8 = 0;
pub const VIEW_FILTER: u8 = 1;
pub const VIEW_TAGS: u8 = 2;
pub const VIEW_CRAFTING: u8 = 3;
pub const VIEW_JUKEBOX: u8 = 4;
pub const VIEW_COOKING: u8 = 5;
pub const VIEW_HOPPER: u8 = 6;
pub const VIEW_STONECUTTER: u8 = 7;
pub const VIEW_SMITHING: u8 = 8;
pub const VIEW_FLUID: u8 = 9;

/// The drawn controls' menu button ids (`screen.rs::button_id`).
pub const BTN_SORT: i32 = 1;
pub const BTN_SORT_EXACT: i32 = 2;
pub const BTN_PAGE_NEXT: i32 = 3;
pub const BTN_PAGE_PREV: i32 = 4;
pub const BTN_SWITCH: i32 = 10;
pub const BTN_BACK: i32 = 20;
pub const BTN_TOGGLE_BASE: i32 = 30;

/// The view a `View` shows, for the screen's data slots.
pub fn view_id(view: &View) -> u8 {
    match view {
        View::Main { .. } => VIEW_MAIN,
        View::Filter { .. } => VIEW_FILTER,
        View::Tags { .. } => VIEW_TAGS,
        View::Crafting { .. } => VIEW_CRAFTING,
        View::Jukebox { .. } => VIEW_JUKEBOX,
        View::Cooking { .. } => VIEW_COOKING,
        View::Hopper { .. } => VIEW_HOPPER,
        View::Stonecutter { .. } => VIEW_STONECUTTER,
        View::Smithing { .. } => VIEW_SMITHING,
        View::Fluid { .. } => VIEW_FLUID,
    }
}

/// The open payload the screen factory reads (`screen.rs::decode`): rows then columns.
pub fn encode_open(s: &Session) -> Vec<u8> {
    vec![s.page_rows().clamp(1, 5) as u8, s.columns]
}

/// What a click on the stand-in of an unknown item says.
const UNKNOWN_MSG: &str = "This item's mod isn't installed: it stays here, saved as it was";

/// The crafting view's grid cells and result slot.
const GRID: [usize; 9] = [0, 1, 2, 9, 10, 11, 18, 19, 20];
const RESULT: usize = 14;

pub(crate) fn item(host: &dyn Host, id: &str) -> Option<ItemStack> {
    let key = host.item_key(&Identifier::parse(id).ok()?)?;
    ItemStack::new(key, 1)
}

/// A display item: `id` named `name`, with `lore` lines.
pub fn button(host: &dyn Host, id: &str, name: &str, lore: &[&str]) -> Option<ItemStack> {
    let mut st = item(host, id)?;
    let mut patch = Compound::new();
    patch.insert(
        "minecraft:custom_name".into(),
        Tag::compound([("text", Tag::String(name.into())), ("italic", Tag::Byte(0))]),
    );
    if !lore.is_empty() {
        patch.insert(
            "minecraft:lore".into(),
            Tag::List(
                lore.iter()
                    .map(|l| {
                        Tag::compound([
                            ("text", Tag::String((*l).into())),
                            ("color", Tag::String("gray".into())),
                            ("italic", Tag::Byte(0)),
                        ])
                    })
                    .collect(),
            ),
        );
    }
    let _ = st.apply_components(&patch);
    Some(st)
}

pub(crate) fn filler(host: &dyn Host) -> Option<ItemStack> {
    button(host, "minecraft:black_stained_glass_pane", " ", &[])
}

/// A stored stack as the menu shows it: at most a stack of it, with the stored count in its lore when more.
fn shown(host: &dyn Host, st: &ItemStack, notes: &[&str]) -> Option<ItemStack> {
    let max = host.max_stack_size(st.item()).unwrap_or(64).max(1);
    if st.count() <= max && notes.is_empty() {
        return Some(st.clone());
    }
    let mut s = contents::with_count(st, st.count().min(max))?;
    let mut lines = Vec::new();
    if st.count() > max {
        lines.push(("gold", format!("Stored: {}", st.count())));
    }
    lines.extend(notes.iter().map(|n| ("aqua", (*n).to_string())));
    let mut patch = Compound::new();
    patch.insert(
        "minecraft:lore".into(),
        Tag::List(
            lines
                .iter()
                .map(|(color, text)| {
                    Tag::compound([
                        ("text", Tag::String(text.as_str().into())),
                        ("color", Tag::String((*color).into())),
                        ("italic", Tag::Byte(0)),
                    ])
                })
                .collect(),
        ),
    );
    let _ = s.apply_components(&patch);
    Some(s)
}

fn kind_has_view(u: &upgrades::Upgrade) -> bool {
    u.filters > 0
        || matches!(
            u.kind,
            Kind::Crafting
                | Kind::Stonecutter
                | Kind::Smithing
                | Kind::Jukebox
                | Kind::Cooking(_)
                | Kind::Hopper
                | Kind::Tank
                | Kind::Battery
                | Kind::Pump
                | Kind::XpPump
                | Kind::Inception
        )
}

/// The control-row cells of the sort button and the page button, by the `sort_buttons_position`
/// setting (an index into `options::SORT_POSITIONS`): the title line puts sort first and the page
/// button last, the two below-upgrades positions swap them, and hidden has no sort button.
fn control_cells(base: usize, position: usize) -> (Option<usize>, usize) {
    match position {
        1 | 2 => (Some(base + 8), base),
        3 => (None, base + 8),
        _ => (Some(base), base + 8),
    }
}

/// What the menu shows for the session's view.
pub fn render(host: &mut dyn ServerHost, s: &Session, c: &Contents) -> Vec<Option<ItemStack>> {
    let mut out: Vec<Option<ItemStack>> = vec![None; s.own_slots()];
    let fill = filler(&*host);
    let base = s.control();
    match &s.view {
        View::Main { page } => {
            let visible = c.visible(&*host, s.kind);
            for i in 0..s.page_size() {
                let idx = page * s.page_size() + i;
                out[i] = if idx < s.slots {
                    match (&visible[idx], c.memory.get(idx).and_then(Option::as_ref)) {
                        (Some(st), memo) => {
                            let mut notes = Vec::new();
                            if memo.is_some() {
                                notes.push("Memory slot");
                            }
                            if c.no_sort.contains(&(idx as i32)) {
                                notes.push("Not sorted");
                            }
                            shown(&*host, st, &notes)
                        }
                        (None, Some(m)) => button(
                            &*host,
                            &contents::item_id(&*host, m),
                            "Memory slot",
                            &[
                                "Only this item goes in this slot",
                                "Shift-right-click to forget it",
                            ],
                        ),
                        (None, None) if c.no_sort.contains(&(idx as i32)) => button(
                            &*host,
                            "minecraft:lime_stained_glass_pane",
                            "Not sorted",
                            &["Press Q over the slot to sort it again"],
                        ),
                        (None, None) => None,
                    }
                } else {
                    fill.clone()
                };
            }
            let (sort_at, page_at) = control_cells(base, crate::options::tune().sort_position);
            out[base] = fill.clone();
            out[base + 8] = fill.clone();
            if let Some(at) = sort_at {
                out[at] = button(
                    &*host,
                    "minecraft:hopper",
                    "Sort",
                    &[
                        "Merges and sorts the contents by item",
                        "Right-click: memory slots match components too (or not)",
                        "Q over a slot: sort leaves it alone (or not)",
                    ],
                );
            }
            for j in 0..7 {
                out[base + 1 + j] = if j < c.upgrades.len() {
                    match &c.upgrades[j] {
                        Some(u) => Some(u.clone()),
                        None => button(
                            &*host,
                            "minecraft:light_gray_stained_glass_pane",
                            "Upgrade slot",
                            &["Shift-click an upgrade in your inventory to put it here"],
                        ),
                    }
                } else {
                    fill.clone()
                };
            }
            if s.pages() > 1 {
                let name = format!("Page {} of {}", page + 1, s.pages());
                out[page_at] = button(
                    &*host,
                    "minecraft:paper",
                    &name,
                    &["Click: next page", "Right-click: previous page"],
                );
            }
        }
        View::Filter { .. } => crate::filter_view::render(host, s, c, &s.view, &mut out),
        View::Tags { .. } => crate::filter_view::render_tags(host, s, c, &s.view, &mut out),
        View::Cooking { slot } => render_cooking(host, s, c, *slot, &mut out),
        View::Fluid { slot } => crate::fluid_view::render(host, s, c, *slot, &mut out),
        View::Stonecutter { slot, page } => {
            crate::station::render_stonecutter(host, s, c, *slot, *page, &mut out)
        }
        View::Smithing { slot, selected } => {
            crate::station::render_smithing(host, s, c, (*slot, *selected), &mut out)
        }
        View::Hopper { slot } => crate::hopper_view::render(host, s, c, *slot, &mut out),
        View::Jukebox { slot } => {
            let Some(up) = c.upgrades.get(*slot).cloned().flatten() else {
                return out;
            };
            let Some(u) = upgrades::of(&*host, &up) else {
                return out;
            };
            let deck = Deck::read(&*host, &up, upgrades::disc_slots(&u));
            for i in 0..base {
                out[i] = fill.clone();
            }
            for (i, d) in deck.discs.iter().enumerate() {
                out[i] = match d {
                    Some(d) => Some(d.clone()),
                    None => button(
                        &*host,
                        "minecraft:white_stained_glass_pane",
                        "Disc slot",
                        &["Click a music disc in your inventory to add it"],
                    ),
                };
            }
            for i in base..base + 9 {
                out[i] = fill.clone();
            }
            out[base] = button(&*host, "minecraft:arrow", "Back", &[]);
            out[base + 2] = if deck.playing {
                button(&*host, "minecraft:red_dye", "Stop", &["Stops the music"])
            } else {
                button(
                    &*host,
                    "minecraft:lime_dye",
                    "Play",
                    &["Plays the discs in the slots"],
                )
            };
            out[base + 3] = button(
                &*host,
                "minecraft:spectral_arrow",
                "Previous",
                &["The disc before this one"],
            );
            out[base + 4] = button(&*host, "minecraft:arrow", "Next", &["The next disc"]);
            out[base + 5] = if deck.shuffle {
                button(
                    &*host,
                    "minecraft:ender_pearl",
                    "Shuffle on",
                    &["Click: play in order"],
                )
            } else {
                button(
                    &*host,
                    "minecraft:snowball",
                    "Shuffle off",
                    &["Click: shuffle the discs"],
                )
            };
            let (name, lore) = match deck.repeat {
                Repeat::No => ("Repeat off", "Click: repeat the disc"),
                Repeat::One => ("Repeat one", "Click: repeat all discs"),
                Repeat::All => ("Repeat all", "Click: don't repeat"),
            };
            out[base + 6] = button(&*host, "minecraft:repeater", name, &[lore]);
            out[base + 8] = Some(up.clone());
        }
        View::Crafting { slot, selected } => {
            let Some(up) = c.upgrades.get(*slot).cloned().flatten() else {
                return out;
            };
            let grid = upgrades::grid(&*host, &up);
            for i in 0..base {
                out[i] = fill.clone();
            }
            for (k, &cell) in GRID.iter().enumerate() {
                out[cell] = match &grid[k] {
                    Some(st) => Some(st.clone()),
                    None if *selected == Some(k) => button(
                        &*host,
                        "minecraft:lime_stained_glass_pane",
                        "Selected",
                        &["Click an item in your inventory to put one here"],
                    ),
                    None => button(
                        &*host,
                        "minecraft:white_stained_glass_pane",
                        "Empty",
                        &["Click to select, then click an item in your inventory"],
                    ),
                };
            }
            out[12] = button(&*host, "minecraft:gray_stained_glass_pane", " ", &[]);
            out[13] = button(
                &*host,
                "minecraft:arrow",
                "Craft",
                &[
                    "Click the result to craft one",
                    "Shift-click: craft as many as the grid allows",
                ],
            );
            out[RESULT] = craft_result(host, s, &grid).map(|m| m.output);
            for i in base..base + 9 {
                out[i] = fill.clone();
            }
            out[base] = button(&*host, "minecraft:arrow", "Back", &[]);
            out[base + 4] = button(
                &*host,
                "minecraft:crafting_table",
                "Crafting",
                &["Empty grid slots are refilled from the backpack"],
            );
            out[base + 8] = button(
                &*host,
                "minecraft:barrier",
                "Clear grid",
                &["Puts the grid's items back in your inventory"],
            );
        }
    }
    // The upgrade column (`screen.rs` draws it left of the panel): the same stacks the legacy
    // control row shows, with the column's own empty-slot panes.
    let up = s.upgrade_base();
    for j in 0..7 {
        out[up + j] = match c.upgrades.get(j).cloned().flatten() {
            Some(u) => Some(u),
            None if j < c.upgrades.len() => button(
                &*host,
                "minecraft:light_gray_stained_glass_pane",
                "Upgrade slot",
                &["Shift-click an upgrade in your inventory to put it here"],
            ),
            None => fill.clone(),
        };
    }
    out
}

fn player_level(host: &dyn ServerHost, s: &Session, uuid: u128) -> Option<mod_api::LevelRef> {
    let dim = match &s.loc {
        Loc::Block { dim, .. } => dim.clone(),
        _ => host.player(uuid)?.dimension(host)?.to_string(),
    };
    host.level(&dim)
}

thread_local! {
    static CRAFT_PLAYER: std::cell::Cell<u128> = const { std::cell::Cell::new(0) };
}

fn craft_result(
    host: &dyn ServerHost,
    s: &Session,
    grid: &[Option<ItemStack>],
) -> Option<mod_api::RecipeMatch> {
    if grid.iter().all(Option::is_none) {
        return None;
    }
    let uuid = CRAFT_PLAYER.with(|c| c.get());
    let level = player_level(host, s, uuid)?;
    let input = RecipeInput::Crafting {
        width: 3,
        height: 3,
        slots: grid.to_vec(),
    };
    level
        .recipe_for(host, &Identifier::parse("minecraft:crafting").ok()?, &input)
        .ok()
        .flatten()
}

/// The inventory slot a click past the menu's own slots is on (27 main rows first, then the hotbar).
pub(crate) fn inventory_slot(s: &Session, slot: i32) -> Option<u32> {
    let rel = usize::try_from(slot).ok()?.checked_sub(s.own_slots())?;
    match rel {
        0..27 => Some(rel as u32 + 9),
        27..36 => Some(rel as u32 - 27),
        _ => None,
    }
}

/// Whether `stack` may go in a storage of `kind` (the disallowed lists and the container rules of
/// [`refuses_container`]); chests and barrels take anything.
pub fn may_store(host: &dyn Host, kind: &StorageItem, stack: &ItemStack) -> bool {
    if !matches!(kind.family, Family::Backpack | Family::ShulkerBox) {
        return true;
    }
    let id = contents::item_id(host, stack);
    let lists = crate::options::Lists::get(host);
    let opts = crate::options::Options::read(host);
    let backpack = kind.family == Family::Backpack;
    let refused = if backpack {
        &lists.backpack_disallowed
    } else {
        &lists.shulker_disallowed
    };
    if crate::options::listed(refused, &id) {
        return false;
    }
    !refuses_container(
        &id,
        storage_items::by_item(&id).map(|o| o.family),
        backpack,
        if backpack {
            opts.backpack_containers_denied
        } else {
            opts.storage_containers_denied
        },
        opts.in_container_items,
    )
}

/// [`may_store`] for a storage that holds `upgrades`: a backpack with an inception upgrade also takes backpacks that
/// have none (`BackpackInventoryHandler.isAllowed`).
pub fn may_store_in(
    host: &dyn Host,
    kind: &StorageItem,
    upgrades: &[Option<ItemStack>],
    stack: &ItemStack,
) -> bool {
    let id = contents::item_id(host, stack);
    let inner = match storage_items::by_item(&id) {
        Some(o) if kind.family == Family::Backpack && o.family == Family::Backpack => o,
        _ => return may_store(host, kind, stack),
    };
    let has = |ups: &[Option<ItemStack>]| {
        ups.iter()
            .flatten()
            .any(|u| upgrades::of(host, u).is_some_and(|k| k.kind == Kind::Inception))
    };
    let listed = crate::options::listed(&crate::options::Lists::get(host).backpack_disallowed, &id);
    nests(
        has(upgrades),
        has(&Contents::read(host, stack, inner).upgrades),
        listed,
    )
}

/// Whether a backpack goes into another: the outer one needs the inception upgrade, the inner one must not have it.
fn nests(outer_inception: bool, inner_inception: bool, listed: bool) -> bool {
    outer_inception && !inner_inception && !listed
}

/// The container rules of `BackpackInventoryHandler.isAllowed` and `StackStorageWrapper.isAllowedInStorage`: a
/// backpack never goes in a backpack (no inception upgrade), no shulker box goes in a shulker box, and with
/// `containerItemsDisallowed` on, nothing that cannot fit inside container items goes in: shulker boxes always,
/// backpacks unless `canBePlacedInContainerItems`.
fn refuses_container(
    id: &str,
    family: Option<Family>,
    into_backpack: bool,
    denied: bool,
    backpacks_fit: bool,
) -> bool {
    let shulker = id.ends_with("shulker_box") || family == Some(Family::ShulkerBox);
    let backpack = family == Some(Family::Backpack);
    if into_backpack {
        backpack || (denied && shulker)
    } else {
        shulker || (denied && backpack && !backpacks_fit)
    }
}

/// Can `u` go into upgrade slot `j`? (UpgradeHandler: slot free, the group's limit, a downgrade only when every
/// stack still fits.)
pub fn may_add_upgrade(
    host: &dyn Host,
    kind: &StorageItem,
    c: &Contents,
    j: usize,
    up: &ItemStack,
) -> Result<(), &'static str> {
    let Some(u) = upgrades::of(host, up) else {
        return Err("That isn't an upgrade");
    };
    if c.upgrades.get(j).is_none_or(Option::is_some) {
        return Err("That upgrade slot is taken");
    }
    let id = contents::item_id(host, up);
    if let Some((group, max)) = upgrades::group(&id, kind.family) {
        let n = c
            .upgrades
            .iter()
            .flatten()
            .filter(|x| {
                upgrades::group(&contents::item_id(host, x), kind.family)
                    .is_some_and(|g| g.0 == group)
            })
            .count();
        if n >= max {
            return Err("No more upgrades of this kind fit");
        }
    }
    crate::infinity::may_add(host, c, matches!(u.kind, Kind::Infinity(_)))?;
    if u.kind == Kind::Compression {
        crate::compression::may_add(host, kind, c)?;
    }
    if u.kind == Kind::Compacting
        && c.upgrades
            .iter()
            .flatten()
            .any(|x| upgrades::of(host, x).is_some_and(|o| o.kind == Kind::Compression))
    {
        return Err("There's already a Compression upgrade in another upgrade slot");
    }
    if u.kind == Kind::Everlasting
        && c.upgrades
            .iter()
            .flatten()
            .any(|x| upgrades::of(host, x).is_some_and(|o| o.kind == Kind::Everlasting))
    {
        return Err("There's already an Everlasting upgrade in another upgrade slot");
    }
    if u.kind == Kind::ToolSwapper
        && c.upgrades
            .iter()
            .flatten()
            .any(|x| upgrades::of(host, x).is_some_and(|o| o.kind == Kind::ToolSwapper))
    {
        return Err("There's already a Tool Swapper upgrade in another upgrade slot");
    }
    if matches!(u.kind, Kind::Tank | Kind::Battery)
        && c.upgrades
            .iter()
            .flatten()
            .any(|x| upgrades::of(host, x).is_some_and(|o| o.kind == u.kind))
    {
        return Err("Only one of these fits in a storage");
    }
    if let Kind::Stack(m) = u.kind {
        let after = upgrades::multiplier(host, kind, &c.upgrades) * m;
        let mut ups = c.upgrades.clone();
        ups[j] = Some(up.clone());
        if !liquids_fit(host, kind, c.slots.len(), &ups) {
            return Err("The tank or battery holds too much for this downgrade");
        }
        if c.slots
            .iter()
            .flatten()
            .any(|st| st.count() > upgrades::limit(host, st, after))
        {
            return Err("Too many items in a slot for this downgrade");
        }
    }
    Ok(())
}

/// Whether a tank's fluid and a battery's energy fit the capacity `ups` give them (IStackableContentsUpgrade).
fn liquids_fit(
    host: &dyn Host,
    kind: &StorageItem,
    slots: usize,
    ups: &[Option<ItemStack>],
) -> bool {
    let l = crate::fluids::limits_with(host, kind, slots, ups);
    ups.iter()
        .flatten()
        .all(|u| match upgrades::of(host, u).map(|u| u.kind) {
            Some(Kind::Tank) => crate::fluids::read_tank(u).amount <= l.tank_cap,
            Some(Kind::Battery) => crate::fluids::read_energy(u) <= l.battery_cap,
            _ => true,
        })
}

pub fn may_remove_upgrade(
    host: &dyn Host,
    kind: &StorageItem,
    c: &Contents,
    j: usize,
) -> Result<(), &'static str> {
    let Some(up) = c.upgrades.get(j).cloned().flatten() else {
        return Err("Empty");
    };
    if let Some(upgrades::Upgrade {
        kind: Kind::Stack(m),
        ..
    }) = upgrades::of(host, &up)
    {
        let after = upgrades::multiplier(host, kind, &c.upgrades) / m;
        let mut ups = c.upgrades.clone();
        ups[j] = None;
        if !liquids_fit(host, kind, c.slots.len(), &ups) {
            return Err("The tank or battery holds too much to lose this upgrade");
        }
        if c.slots
            .iter()
            .flatten()
            .any(|st| st.count() > upgrades::limit(host, st, after))
        {
            return Err("Take some items out first: they wouldn't fit without this upgrade");
        }
    }
    Ok(())
}

/// Merges equal stacks and sorts by item id, then by count (the jar's sort by name, close enough).
pub fn sort(host: &dyn Host, kind: &StorageItem, c: &mut Contents) {
    if kind.family == Family::LimitedBarrel || crate::infinity::level(host, &c.upgrades).is_some() {
        return;
    }
    let m = upgrades::multiplier(host, kind, &c.upgrades);
    let banks = crate::compression::Banks::of(host, kind, c);
    // Stand-ins of unknown items stay in their slots; a compression range keeps its slots; so do memory slots
    // (the original leaves them out of the sort).
    let free: Vec<bool> = (0..c.slots.len())
        .filter(|i| !banks.covers(*i))
        .map(|i| !c.sort_skips(i))
        .collect();
    let modes: Vec<u8> = free
        .iter()
        .map(|&f| {
            if f {
                contents::ACCEPTS
            } else {
                contents::REFUSES
            }
        })
        .collect();
    let mut all: Vec<ItemStack> = Vec::new();
    c.plain(&banks, |slots| {
        all = slots
            .iter_mut()
            .zip(&free)
            .filter(|(s, f)| **f && s.as_ref().is_some_and(|s| !contents::is_unknown(s)))
            .filter_map(|(s, _)| s.take())
            .collect();
        0
    });
    all.sort_by_key(|s| (contents::item_id(host, s), std::cmp::Reverse(s.count())));
    for st in all {
        let lim = upgrades::limit(host, &st, m);
        let n = st.count();
        let went = c.plain(&banks, |slots| {
            contents::insert_with(slots, &st, n, lim, true, Some(&modes))
        });
        debug_assert_eq!(went, n);
    }
}

/// The outcome of a click: what to tell the player.
pub enum Outcome {
    Changed(Contents),
    /// A change that also moves to another view (the crafting grid's selection).
    ChangedView(Contents, View),
    View(View),
    Close,
    /// The click isn't the mod's: the engine's own handling runs (a player slot's pickup).
    Pass,
    Nothing,
}

/// A click in the session's menu (`slot` the menu's index, `button`, `mode` ClickType's id).
///
/// The engine handles the player's own slots' pickup, place and hotbar swaps natively (they are
/// real slots with the real cursor); the mod's slots are Cancel-handled here with the same
/// cursor semantics, writing the cursor through `ItemPlace::PlayerCursor` in a transaction.
pub fn click(
    host: &mut dyn ServerHost,
    uuid: u128,
    s: &Session,
    c: &Contents,
    ev: &MenuClickedEvent,
) -> (Outcome, Option<&'static str>) {
    let Some(player) = host.player(uuid) else {
        return (Outcome::Close, None);
    };
    let own = s.own_slots() as i32;
    let in_inventory = ev.slot >= own;
    let Ok(i) = usize::try_from(ev.slot) else {
        // A click outside the window (the cursor) while a mod view is open: nothing of ours.
        return (Outcome::Pass, None);
    };
    // The drop key over a stored slot: the sort leaves it alone, or sorts it again. Anywhere
    // else (the player's slots, another view) it is the engine's own throw.
    if ev.mode == 4 {
        if let (View::Main { page }, true) = (&s.view, i < s.control()) {
            let mut c = c.clone();
            if c.toggle_no_sort(page * s.page_size() + i) {
                return (Outcome::Changed(c), None);
            }
            return (Outcome::Nothing, None);
        }
        return (Outcome::Pass, None);
    }
    // The engine picks up, places and hotbar-swaps in the player's own slots.
    if in_inventory && matches!(ev.mode, 0 | 2) {
        // Shift-clicks are mode 1 and still the mod's; pickup and swaps pass.
        return (Outcome::Pass, None);
    }
    if !matches!(ev.mode, 0 | 1 | 2 | 6) {
        return (Outcome::Nothing, None);
    }
    let shift = ev.mode == 1;
    let right = ev.button == 1;
    CRAFT_PLAYER.with(|cp| cp.set(uuid));
    // The number keys swap a storage slot with a hotbar slot.
    if ev.mode == 2 && !in_inventory {
        return swap_with_hotbar(host, player, s, c, i, ev.button);
    }
    // The drop key throws from a storage slot; over the player's slots the engine throws.
    if ev.mode == 6 {
        if in_inventory {
            return (Outcome::Pass, None);
        }
        return throw_from_slot(host, player, s, c, i);
    }
    let view = s.view.clone();
    match view {
        View::Main { page } => click_main(host, player, s, c, uuid, ev.slot, page, shift, right),
        View::Filter { .. } => crate::filter_view::click(host, player, s, c, ev.slot, &view, right),
        View::Tags { .. } => {
            crate::filter_view::click_tags(host, player, s, c, ev.slot, &view, right)
        }
        View::Jukebox { slot } => click_jukebox(host, player, s, c, ev.slot, slot, uuid),
        View::Cooking { slot } => click_cooking(host, player, s, c, ev.slot, slot, right),
        View::Hopper { slot } => {
            crate::hopper_view::click(host, player, s, c, ev.slot, slot, right)
        }
        View::Fluid { slot } => {
            crate::fluid_view::click(host, player, s, c, ev.slot, slot, right, shift)
        }
        View::Crafting { slot, selected } => {
            click_crafting(host, player, s, c, ev.slot, slot, selected, shift)
        }
        View::Stonecutter { slot, page } => crate::station::click_stonecutter(
            host,
            player,
            s,
            c,
            ev.slot,
            (slot, page),
            (right, shift),
        ),
        View::Smithing { slot, selected } => {
            crate::station::click_smithing(host, player, s, c, ev.slot, (slot, selected), shift)
        }
    }
}

/// Number-key swap: a storage slot's visible stack and a hotbar stack exchange places.
fn swap_with_hotbar(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    s: &Session,
    c: &Contents,
    i: usize,
    hotbar: i32,
) -> (Outcome, Option<&'static str>) {
    let View::Main { page } = s.view else {
        return (Outcome::Nothing, None);
    };
    if i >= s.control() || hotbar < 0 || hotbar >= 9 {
        return (Outcome::Nothing, None);
    }
    let idx = page * s.page_size() + i;
    let visible = c.visible(&*host, s.kind);
    let Some(st) = visible.get(idx).cloned().flatten() else {
        return (Outcome::Nothing, None);
    };
    if contents::is_unknown(&st) {
        return (Outcome::Nothing, Some(UNKNOWN_MSG));
    }
    let invs = places::inventory(host, player);
    let held_idx = usize::try_from(hotbar).unwrap_or(8);
    let Some(held) = invs.get(held_idx).cloned().flatten() else {
        // The hotbar slot is empty: the storage stack moves onto it.
        let max = host.max_stack_size(st.item()).unwrap_or(64).max(1);
        let take = st.count().min(max);
        let Some(moving) = contents::with_count(&st, take) else {
            return (Outcome::Nothing, None);
        };
        places::set_slot(host, player, held_idx as u32, Some(moving));
        let mut c = c.clone();
        c.take_from(&*host, s.kind, idx, take);
        return (Outcome::Changed(c), None);
    };
    if !may_store_in(&*host, s.kind, &c.upgrades, &held) {
        return (Outcome::Nothing, Some("That can't go in here"));
    }
    let mut c = c.clone();
    // The held stack goes in first; what fits decides how much of the stored stack comes out.
    let want = held.count();
    let went = if let Some(need) = crate::infinity::level(&*host, &c.upgrades) {
        if crate::infinity::permits(player.permission_level(&*host), need) {
            if crate::infinity::put(&mut c.slots, &held) {
                want
            } else {
                0
            }
        } else {
            0
        }
    } else {
        c.add(&*host, s.kind, &held, want)
    };
    if went == 0 {
        return (Outcome::Nothing, Some("It's full"));
    }
    let back = if went == want {
        None
    } else {
        held.clone().shrink(want - went)
    };
    // The stored stack (at most a stack of it) replaces what the hotbar gave up.
    let max = host.max_stack_size(st.item()).unwrap_or(64).max(1);
    let take = st.count().min(max);
    let Some(moving) = contents::with_count(&st, take) else {
        return (Outcome::Nothing, None);
    };
    c.take_from(&*host, s.kind, idx, take);
    places::set_slot(host, player, held_idx as u32, Some(moving));
    if let Some(back) = back {
        let left = places::give(host, player, &back);
        if left > 0 {
            if let Some(rest) = back.shrink(left) {
                places::give_or_drop(host, player, &rest);
            }
        }
    }
    (Outcome::Changed(c), None)
}

/// The drop key on a storage slot: the visible stack, or one item, to the player (dropping what
/// their inventory can't take, as a chest's Q does).
fn throw_from_slot(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    s: &Session,
    c: &Contents,
    i: usize,
) -> (Outcome, Option<&'static str>) {
    let View::Main { page } = s.view else {
        return (Outcome::Nothing, None);
    };
    if i >= s.control() {
        return (Outcome::Nothing, None);
    }
    let idx = page * s.page_size() + i;
    let visible = c.visible(&*host, s.kind);
    let Some(st) = visible.get(idx).cloned().flatten() else {
        return (Outcome::Nothing, None);
    };
    if contents::is_unknown(&st) {
        return (Outcome::Nothing, Some(UNKNOWN_MSG));
    }
    let max = host.max_stack_size(st.item()).unwrap_or(64).max(1);
    let take = st.count().min(max);
    let Some(moving) = contents::with_count(&st, take) else {
        return (Outcome::Nothing, None);
    };
    let mut c = c.clone();
    c.take_from(&*host, s.kind, idx, take);
    places::give_or_drop(host, player, &moving);
    (Outcome::Changed(c), None)
}

#[allow(clippy::too_many_arguments)]
fn click_main(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    s: &Session,
    c: &Contents,
    uuid: u128,
    slot: i32,
    page: usize,
    shift: bool,
    right: bool,
) -> (Outcome, Option<&'static str>) {
    let mut c = c.clone();
    let base = s.control();
    if let Some(inv) = inventory_slot(s, slot) {
        // Only shift-clicks reach the mod (pickup, place and number swaps in the player's own
        // slots are the engine's): a shift-clicked stack goes into the storage, an upgrade first
        // into a free upgrade slot.
        let invs = places::inventory(host, player);
        let Some(st) = invs[inv as usize].clone() else {
            return (Outcome::Nothing, None);
        };
        if !may_store_in(&*host, s.kind, &c.upgrades, &st) {
            return (Outcome::Nothing, Some("That can't go in here"));
        }
        if upgrades::of(&*host, &st).is_some()
            && let Some(j) = (0..c.upgrades.len()).find(|&j| c.upgrades[j].is_none())
        {
            let mut one = contents::with_count(&st, 1).unwrap_or(st.clone());
            match may_add_upgrade(&*host, s.kind, &c, j, &one) {
                Ok(()) => {
                    crate::compression::on_added(&*host, &c, &mut one);
                    c.upgrades[j] = Some(one);
                    places::set_slot(host, player, inv, st.clone().shrink(1));
                    return (Outcome::Changed(c), None);
                }
                Err(e) => return (Outcome::Nothing, Some(e)),
            }
        }
        let went = if let Some(need) = crate::infinity::level(&*host, &c.upgrades) {
            // Only an empty slot takes a stack, and only from a player with the upgrade's permission.
            if !crate::infinity::permits(player.permission_level(&*host), need) {
                return (
                    Outcome::Nothing,
                    Some("You can't put items into an infinity storage"),
                );
            }
            if crate::infinity::put(&mut c.slots, &st) {
                st.count()
            } else {
                0
            }
        } else {
            c.add(&*host, s.kind, &st, st.count())
        };
        if went == 0 {
            return (Outcome::Nothing, Some("It's full"));
        }
        places::set_slot(host, player, inv, st.clone().shrink(went));
        return (Outcome::Changed(c), None);
    }
    let Ok(i) = usize::try_from(slot) else {
        return (Outcome::Nothing, None);
    };
    if let Some(j) = s.upgrade_at(i) {
        return click_upgrade(host, player, s, &mut c, uuid, j, shift);
    }
    if i < base {
        let idx = page * s.page_size() + i;
        if shift && right {
            // Keeps the slot for what it holds (MemorySettingsCategory.selectSlot), or forgets it.
            let holds = c.shown_at(&*host, s.kind, idx);
            if !c.toggle_memory(idx, holds.as_ref()) {
                return (Outcome::Nothing, Some("Put the item in the slot first"));
            }
            return (Outcome::Changed(c), None);
        }
        return click_stored(host, player, s, &mut c, uuid, idx, right);
    }
    let (sort_at, page_at) = control_cells(base, crate::options::tune().sort_position);
    if Some(i) == sort_at {
        if right {
            c.exact = !c.exact;
            let msg = if c.exact {
                "Memory slots now match components too"
            } else {
                "Memory slots now match the item only"
            };
            return (Outcome::Changed(c), Some(msg));
        }
        sort(&*host, s.kind, &mut c);
        return (Outcome::Changed(c), None);
    }
    if i == page_at {
        let n = s.pages();
        if n > 1 {
            let next = if right {
                (page + n - 1) % n
            } else {
                (page + 1) % n
            };
            return (Outcome::View(View::Main { page: next }), None);
        }
        return (Outcome::Nothing, None);
    }
    (Outcome::Nothing, None)
}

/// A click on an upgrade slot: a plain click opens the upgrade's view, otherwise the upgrade
/// comes off (to the cursor, like a slot's pickup, or to the inventory when it can't go there).
fn click_upgrade(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    s: &Session,
    c: &mut Contents,
    uuid: u128,
    j: usize,
    shift: bool,
) -> (Outcome, Option<&'static str>) {
    let Some(up) = c.upgrades.get(j).cloned().flatten() else {
        // An empty column slot takes one of the cursor's upgrade, as the column's rules allow.
        if let Some(held) = cursor_stack(host, uuid) {
            let mut one = contents::with_count(&held, 1).unwrap_or(held.clone());
            if upgrades::of(&*host, &held).is_some()
                && may_add_upgrade(&*host, s.kind, c, j, &one).is_ok()
            {
                crate::compression::on_added(&*host, c, &mut one);
                cursor_shrink(host, uuid, 1);
                c.upgrades[j] = Some(one);
                return (Outcome::Changed(c.clone()), None);
            }
        }
        return (Outcome::Nothing, None);
    };
    if contents::is_unknown(&up) {
        return (Outcome::Nothing, Some(UNKNOWN_MSG));
    }
    let u = upgrades::of(&*host, &up);
    if !shift && let Some(u) = u.filter(kind_has_view) {
        let view = match u.kind {
            Kind::Crafting => View::Crafting {
                slot: j,
                selected: None,
            },
            Kind::Stonecutter | Kind::Smithing => {
                crate::station::view_of(u.kind, j).unwrap_or(View::Main { page: 0 })
            }
            Kind::Jukebox => View::Jukebox { slot: j },
            Kind::Cooking(_) => View::Cooking { slot: j },
            Kind::Hopper => View::Hopper { slot: j },
            Kind::Tank | Kind::Battery | Kind::Pump | Kind::XpPump => View::Fluid { slot: j },
            _ => View::Filter {
                slot: j,
                key: "",
                page: 0,
            },
        };
        return (Outcome::View(view), None);
    }
    if !crate::infinity::allowed(&*host, player, &c.upgrades) {
        return (
            Outcome::Nothing,
            Some("Only an operator can remove the infinity upgrade"),
        );
    }
    if let Err(e) = may_remove_upgrade(&*host, s.kind, c, j) {
        return (Outcome::Nothing, Some(e));
    }
    let mut back = up.clone();
    crate::compression::cleaned(&mut back);
    if shift {
        // Shift-click: the upgrade goes straight to the inventory.
        if places::give(host, player, &back) > 0 {
            return (Outcome::Nothing, Some("Your inventory is full"));
        }
        c.upgrades[j] = None;
        return (Outcome::Changed(c.clone()), None);
    }
    if cursor_stack(host, uuid).is_none() {
        // A plain click picks the upgrade up onto the cursor.
        let gone = cursor_put(host, uuid, &back, back.count());
        if gone == back.count() {
            c.upgrades[j] = None;
            return (Outcome::Changed(c.clone()), None);
        }
        if gone > 0 {
            cursor_shrink(host, uuid, gone);
        }
        return (Outcome::Nothing, Some("Your cursor is full"));
    }
    // The cursor already holds something: the upgrade goes to the inventory, as a slot that
    // can't take the cursor's stack keeps its own.
    if places::give(host, player, &back) > 0 {
        return (Outcome::Nothing, Some("Your inventory is full"));
    }
    c.upgrades[j] = None;
    (Outcome::Changed(c.clone()), None)
}

/// A click on a stored slot, with the cursor's vanilla semantics: pickup (all, or half with the
/// right button), place (all, or one), and the exchange of two different stacks.
fn click_stored(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    s: &Session,
    c: &mut Contents,
    uuid: u128,
    idx: usize,
    right: bool,
) -> (Outcome, Option<&'static str>) {
    let visible = c.visible(&*host, s.kind);
    let held = visible.get(idx).cloned().flatten();
    let cursor = cursor_stack(host, uuid);
    let Some(st) = held.clone() else {
        // The slot is empty: what the cursor carries goes in.
        let Some(carried) = cursor else {
            return (Outcome::Nothing, None);
        };
        if !may_store_in(&*host, s.kind, &c.upgrades, &carried) {
            return (Outcome::Nothing, Some("That can't go in here"));
        }
        let want = if right { 1 } else { carried.count() };
        let went = put_in(host, player, s.kind, c, want, &carried);
        if went == 0 {
            return (Outcome::Nothing, Some("It's full"));
        }
        cursor_shrink(host, uuid, went);
        return (Outcome::Changed(c.clone()), None);
    };
    if contents::is_unknown(&st) {
        return (Outcome::Nothing, Some(UNKNOWN_MSG));
    }
    let max = host.max_stack_size(st.item()).unwrap_or(64).max(1);
    match cursor {
        None => {
            // Pickup: the whole visible stack, or half of it (rounded up) with the right button.
            let take = st.count().min(max);
            let take = if right { take.div_ceil(2) } else { take };
            let Some(moving) = contents::with_count(&st, take) else {
                return (Outcome::Nothing, None);
            };
            let went = cursor_put(host, uuid, &moving, take);
            if went == 0 {
                return (Outcome::Nothing, Some("That doesn't fit on the cursor"));
            }
            c.take_from(&*host, s.kind, idx, went);
            (Outcome::Changed(c.clone()), None)
        }
        Some(carried) if contents::same(&carried, &st) => {
            // More of the same: all of it, or one with the right button.
            let want = if right { 1 } else { carried.count() };
            let fits = upgrades::limit(host, &st, upgrades::multiplier(host, s.kind, &c.upgrades))
                .saturating_sub(st.count());
            let want = want.min(fits).min(max);
            if want == 0 {
                return (Outcome::Nothing, None);
            }
            let went = if let Some(need) = crate::infinity::level(&*host, &c.upgrades) {
                if !crate::infinity::permits(player.permission_level(&*host), need) {
                    0
                } else {
                    want
                }
            } else {
                c.add(&*host, s.kind, &carried, want)
            };
            if went == 0 {
                return (Outcome::Nothing, Some("It's full"));
            }
            cursor_shrink(host, uuid, went);
            (Outcome::Changed(c.clone()), None)
        }
        Some(carried) => {
            // Two different stacks: the exchange, only when the slot can take the cursor's whole
            // stack (a swap never splits, as vanilla's doClick doesn't).
            if !may_store_in(&*host, s.kind, &c.upgrades, &carried) || right {
                return (Outcome::Nothing, Some("That can't go in here"));
            }
            let mut probe = c.clone();
            let went = if let Some(need) = crate::infinity::level(&*host, &probe.upgrades) {
                if !crate::infinity::permits(player.permission_level(&*host), need) {
                    0
                } else if crate::infinity::put(&mut probe.slots, &carried) {
                    carried.count()
                } else {
                    0
                }
            } else {
                probe.add(&*host, s.kind, &carried, carried.count())
            };
            if went != carried.count() {
                return (Outcome::Nothing, Some("It's full"));
            }
            c.take_from(&*host, s.kind, idx, st.count().min(max));
            *c = probe;
            let Some(replacement) = contents::with_count(&st, st.count().min(max)) else {
                return (Outcome::Nothing, None);
            };
            cursor_replace(host, uuid, &replacement);
            (Outcome::Changed(c.clone()), None)
        }
    }
}

/// Puts `want` of `st` into the storage (from the cursor's place, or a shift-click's inventory
/// stack): an infinity storage takes one stack whole, anything else through `Contents::add`.
fn put_in(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    kind: &'static storage_items::StorageItem,
    c: &mut Contents,
    want: u32,
    st: &ItemStack,
) -> u32 {
    if let Some(need) = crate::infinity::level(host, &c.upgrades) {
        if !crate::infinity::permits(player.permission_level(host), need) {
            return 0;
        }
        return if crate::infinity::put(&mut c.slots, st) {
            want
        } else {
            0
        };
    }
    c.add(host, kind, st, want)
}

/// The stack on the player's cursor, if the menu is theirs and the cursor holds one.
fn cursor_stack(host: &mut dyn ServerHost, uuid: u128) -> Option<ItemStack> {
    host.player(uuid)?
        .container_menu(host)?
        .carried(host)
        .flatten()
}

/// Puts up to `amount` of `st` on the cursor, in a transaction. How much went.
fn cursor_put(host: &mut dyn ServerHost, uuid: u128, st: &ItemStack, amount: u32) -> u32 {
    let Some(menu) = host.player(uuid).and_then(|p| p.container_menu(host)) else {
        return 0;
    };
    let res = mod_api::ItemResource::of(st);
    host.transaction(|host, tx| {
        let cur = mod_api::ItemPlace::PlayerCursor { menu };
        cur.insert(host, tx, &res, amount).map_err(|_| ())
    })
    .unwrap_or(0)
}

/// Takes up to `amount` off the cursor, in a transaction. What was taken.
fn cursor_take(host: &mut dyn ServerHost, uuid: u128, amount: u32) -> Option<ItemStack> {
    let menu = host.player(uuid).and_then(|p| p.container_menu(host))?;
    host.transaction(|host, tx| {
        let cur = mod_api::ItemPlace::PlayerCursor { menu };
        let res = cur.resource(host).ok_or(())?;
        let gone = cur.extract(host, tx, &res, amount).map_err(|_| ())?;
        res.to_stack(gone).ok_or(())
    })
    .ok()
}

/// Shrinks the cursor's stack by `gone` (a place's insert of what doesn't stack has put the rest
/// in the player's inventory; the cursor only ever holds one stack here).
fn cursor_shrink(host: &mut dyn ServerHost, uuid: u128, gone: u32) {
    if gone == 0 {
        return;
    }
    if cursor_take(host, uuid, gone).is_none() {
        // The cursor's stack didn't match (it changed under us): nothing to shrink.
    }
}

/// Replaces the cursor's whole stack with `st` (a swap's other half).
fn cursor_replace(host: &mut dyn ServerHost, uuid: u128, st: &ItemStack) {
    let menu = host.player(uuid).and_then(|p| p.container_menu(host));
    let Some(menu) = menu else { return };
    let res = mod_api::ItemResource::of(st);
    let _ = host.transaction(|host, tx| {
        let cur = mod_api::ItemPlace::PlayerCursor { menu };
        let had = cur.resource(host).ok_or(())?;
        let n = cur.amount(host);
        let _ = cur.extract(host, tx, &had, n).map_err(|_| ())?;
        cur.insert(host, tx, &res, st.count()).map_err(|_| ())?;
        Ok::<(), ()>(())
    });
}

fn render_cooking(
    host: &mut dyn ServerHost,
    s: &Session,
    c: &Contents,
    j: usize,
    out: &mut [Option<ItemStack>],
) {
    let fill = filler(&*host);
    let base = s.control();
    let Some(up) = c.upgrades.get(j).cloned().flatten() else {
        return;
    };
    let Some(Kind::Cooking(k)) = upgrades::of(&*host, &up).map(|u| u.kind) else {
        return;
    };
    for cell in out.iter_mut().take(base + 9) {
        *cell = fill.clone();
    }
    let cook = crate::cooking::read(&*host, &up);
    let labels = [
        ("minecraft:white_stained_glass_pane", "Input"),
        ("minecraft:black_stained_glass_pane", "Fuel"),
        ("minecraft:gray_stained_glass_pane", "Output"),
    ];
    for (i, (id, name)) in labels.iter().enumerate() {
        out[i] = match &cook.slots[i] {
            Some(st) => Some(st.clone()),
            None => button(
                &*host,
                id,
                name,
                &[if i == 2 {
                    "Smelted items collect here"
                } else {
                    "Click an item in your inventory to put it here"
                }],
            ),
        };
    }
    let level = host
        .level("minecraft:overworld")
        .and_then(|l| l.game_time(&*host))
        .unwrap_or(0);
    let burning = cook.burning(level) && cook.burn_total > 0;
    out[4] = if burning {
        let left = (cook.burn_finish - level).max(0);
        button(
            &*host,
            "minecraft:blaze_powder",
            "Burning",
            &[&format!(
                "{} of {} ticks of fuel left",
                left, cook.burn_total
            )],
        )
    } else {
        button(&*host, "minecraft:gunpowder", "Not burning", &[])
    };
    if k.auto {
        let (fi, ff) = crate::cooking::filters(&*host, &up, k);
        for (at, f, mode) in [(6usize, &fi, "Input filter"), (7, &ff, "Fuel filter")] {
            let name = format!(
                "{mode}: {}",
                if f.allow { "allow list" } else { "block list" }
            );
            out[at] = button(
                &*host,
                if f.allow {
                    "minecraft:lime_dye"
                } else {
                    "minecraft:red_dye"
                },
                &name,
                &["Click: edit the filter"],
            );
        }
    }
    out[base] = button(&*host, "minecraft:arrow", "Back", &[]);
    out[base + 8] = Some(up);
}

/// A click in a cooking upgrade's view: items in and out of the furnace's slots, the automatic upgrades' filters.
fn click_cooking(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    s: &Session,
    c: &Contents,
    slot: i32,
    j: usize,
    right: bool,
) -> (Outcome, Option<&'static str>) {
    use crate::cooking::{Env, FUEL, INPUT, OUTPUT, Real};
    let mut c = c.clone();
    let base = s.control();
    let Some(mut up) = c.upgrades.get(j).cloned().flatten() else {
        return (Outcome::View(View::Main { page: 0 }), None);
    };
    let Some(Kind::Cooking(k)) = upgrades::of(&*host, &up).map(|u| u.kind) else {
        return (Outcome::View(View::Main { page: 0 }), None);
    };
    let mut cook = crate::cooking::read(&*host, &up);
    let (mut fi, mut ff) = crate::cooking::filters(&*host, &up, k);
    let Some(level) = host.level("minecraft:overworld") else {
        return (Outcome::Nothing, None);
    };
    if let Some(inv) = inventory_slot(s, slot) {
        let invs = places::inventory(host, player);
        let Some(st) = invs[inv as usize].clone() else {
            return (Outcome::Nothing, None);
        };
        let env = Real {
            host: &*host,
            level,
            kind: k,
        };
        let is_input = env.recipe(&st).is_some();
        let is_fuel = env.burn(&st) > 0;
        if right && k.auto {
            let (f, what) = if is_input {
                (&mut fi, "input")
            } else if is_fuel {
                (&mut ff, "fuel")
            } else {
                return (Outcome::Nothing, Some("It can't be cooked or burnt"));
            };
            if f.items.iter().flatten().any(|x| x.same_item(&st)) {
                return (Outcome::Nothing, Some("Already in the filter"));
            }
            let Some(free) = f.items.iter().position(Option::is_none) else {
                return (Outcome::Nothing, Some("The filter is full"));
            };
            f.items[free] = contents::with_count(&st, 1);
            let key = if what == "input" {
                "inputFilter"
            } else {
                "fuelFilter"
            };
            f.write(&*host, &mut up, key);
        } else {
            let (target, ok) = if is_input && (!k.auto || fi.matches(&*host, &st)) {
                (INPUT, true)
            } else if is_fuel && (!k.auto || ff.matches(&*host, &st)) {
                (FUEL, true)
            } else {
                (INPUT, false)
            };
            if !ok {
                return (Outcome::Nothing, Some("It can't be cooked or burnt here"));
            }
            let max = env.max(&st);
            let held = cook.slots[target].clone();
            let moved = match &held {
                None => st.count().min(max),
                Some(h) if contents::same(h, &st) => st.count().min(max.saturating_sub(h.count())),
                Some(_) => 0,
            };
            if moved == 0 {
                return (Outcome::Nothing, Some("That slot is full"));
            }
            let total = held.as_ref().map_or(0, |h| h.count()) + moved;
            cook.slots[target] = contents::with_count(&st, total);
            places::set_slot(host, player, inv, st.clone().shrink(moved));
            crate::cooking::write(&*host, &mut up, &cook);
        }
    } else {
        let Ok(i) = usize::try_from(slot) else {
            return (Outcome::Nothing, None);
        };
        if i <= OUTPUT {
            let Some(st) = cook.slots[i].take() else {
                return (Outcome::Nothing, None);
            };
            places::give_or_drop(host, player, &st);
            crate::cooking::write(&*host, &mut up, &cook);
        } else if k.auto && (6..=7).contains(&i) {
            let key = if i == 6 { "inputFilter" } else { "fuelFilter" };
            return (
                Outcome::View(View::Filter {
                    slot: j,
                    key,
                    page: 0,
                }),
                None,
            );
        } else if i == base {
            return (Outcome::View(View::Main { page: 0 }), None);
        } else {
            return (Outcome::Nothing, None);
        }
    }
    c.upgrades[j] = Some(up);
    (Outcome::Changed(c), None)
}

/// A click in a jukebox upgrade's view: discs in and out, the player's buttons.
fn click_jukebox(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    s: &Session,
    c: &Contents,
    slot: i32,
    j: usize,
    uuid: u128,
) -> (Outcome, Option<&'static str>) {
    let mut c = c.clone();
    let base = s.control();
    let Some(mut up) = c.upgrades.get(j).cloned().flatten() else {
        return (Outcome::View(View::Main { page: 0 }), None);
    };
    let Some(u) = upgrades::of(&*host, &up) else {
        return (Outcome::View(View::Main { page: 0 }), None);
    };
    let mut deck = Deck::read(&*host, &up, upgrades::disc_slots(&u));
    let Some(id) = s.id.into_iter().any(|x| x != 0).then_some(s.id) else {
        return (Outcome::Nothing, None);
    };
    let source = match &s.loc {
        Loc::Block { dim, pos } => Source::Block {
            dim: dim.clone(),
            pos: *pos,
            slot: j,
        },
        _ => Source::Carried {
            player: uuid,
            slot: j,
        },
    };
    let seed =
        u64::from(id[1] as u32) ^ (deck.discs.len() as u64).wrapping_mul(0x9E37_79B9) ^ slot as u64;
    if let Some(inv) = inventory_slot(s, slot) {
        let invs = places::inventory(host, player);
        let Some(st) = invs[inv as usize].clone() else {
            return (Outcome::Nothing, None);
        };
        if !Deck::valid(&*host, &st) {
            return (Outcome::Nothing, Some("Only music discs go here"));
        }
        let Some(free) = deck.discs.iter().position(Option::is_none) else {
            return (Outcome::Nothing, Some("The disc slots are full"));
        };
        deck.discs[free] = contents::with_count(&st, 1);
        places::set_slot(host, player, inv, st.clone().shrink(1));
    } else {
        let Ok(i) = usize::try_from(slot) else {
            return (Outcome::Nothing, None);
        };
        if i < deck.discs.len() {
            let Some(disc) = deck.discs[i].take() else {
                return (Outcome::Nothing, None);
            };
            // Taking out the disc that plays stops the music (the slot's setChanged).
            if deck.playing && deck.active == Some(i) {
                jukebox::stop(host, id, &mut deck);
            }
            places::give_or_drop(host, player, &disc);
        } else if i == base {
            return (Outcome::View(View::Main { page: 0 }), None);
        } else if i == base + 2 {
            if deck.playing {
                jukebox::stop(host, id, &mut deck);
            } else if !jukebox::play(host, id, &mut deck, source, seed) {
                return (Outcome::Nothing, Some("Put a music disc in first"));
            }
        } else if i == base + 3 || i == base + 4 {
            if deck.playing {
                jukebox::skip(host, id, &mut deck, i == base + 4, seed);
            }
        } else if i == base + 5 {
            deck.shuffle = !deck.shuffle;
            deck.played = deck.active.map_or(0, |a| 1u64 << a);
        } else if i == base + 6 {
            deck.repeat = deck.repeat.next();
        } else {
            return (Outcome::Nothing, None);
        }
    }
    deck.write(&*host, &mut up);
    c.upgrades[j] = Some(up);
    (Outcome::Changed(c), None)
}

#[allow(clippy::too_many_arguments)]
fn click_crafting(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    s: &Session,
    c: &Contents,
    slot: i32,
    j: usize,
    selected: Option<usize>,
    shift: bool,
) -> (Outcome, Option<&'static str>) {
    let mut c = c.clone();
    let base = s.control();
    let Some(mut up) = c.upgrades.get(j).cloned().flatten() else {
        return (Outcome::View(View::Main { page: 0 }), None);
    };
    let mut grid = upgrades::grid(&*host, &up);
    if let Some(inv) = inventory_slot(s, slot) {
        // One of an inventory stack into the selected (or first empty) grid cell.
        let invs = places::inventory(host, player);
        let Some(st) = invs[inv as usize].clone() else {
            return (Outcome::Nothing, None);
        };
        let cell = selected
            .filter(|&k| grid[k].is_none())
            .or_else(|| grid.iter().position(Option::is_none));
        let Some(k) = cell else {
            return (Outcome::Nothing, Some("The grid is full"));
        };
        grid[k] = contents::with_count(&st, 1);
        places::set_slot(host, player, inv, st.clone().shrink(1));
        upgrades::set_grid(&*host, &mut up, &grid);
        c.upgrades[j] = Some(up);
        let next = grid.iter().position(Option::is_none);
        return (
            Outcome::ChangedView(
                c,
                View::Crafting {
                    slot: j,
                    selected: next,
                },
            ),
            None,
        );
    }
    let Ok(i) = usize::try_from(slot) else {
        return (Outcome::Nothing, None);
    };
    if let Some(k) = GRID.iter().position(|&g| g == i) {
        match grid[k].take() {
            Some(st) if contents::is_unknown(&st) => return (Outcome::Nothing, Some(UNKNOWN_MSG)),
            Some(st) => {
                places::give_or_drop(host, player, &st);
                upgrades::set_grid(&*host, &mut up, &grid);
                c.upgrades[j] = Some(up);
                return (Outcome::Changed(c), None);
            }
            None => {
                return (
                    Outcome::View(View::Crafting {
                        slot: j,
                        selected: Some(k),
                    }),
                    None,
                );
            }
        }
    }
    if i == RESULT {
        let times = if shift { 64 } else { 1 };
        let mut crafted = 0;
        let mut first: Option<ItemStack> = None;
        for _ in 0..times {
            let Some(m) = craft_result(&*host, s, &grid) else {
                break;
            };
            if let Some(f) = &first
                && !contents::same(f, &m.output)
            {
                break;
            }
            first.get_or_insert(m.output.clone());
            // Consume one of each ingredient; remainders go back to their cell, else to the player.
            for k in 0..9 {
                if let Some(st) = grid[k].take() {
                    grid[k] = st.shrink(1);
                }
                if let Some(Some(rem)) = m.remainders.get(k) {
                    if grid[k].is_none() {
                        grid[k] = Some(rem.clone());
                    } else {
                        places::give_or_drop(host, player, rem);
                    }
                }
            }
            places::give_or_drop(host, player, &m.output);
            crafted += 1;
            // Refill emptied cells from the storage with what they held.
            let before = upgrades::grid(&*host, &up);
            for k in 0..9 {
                if grid[k].is_none()
                    && let Some(was) = &before[k]
                    && c.remove(&*host, s.kind, was, 1) == 1
                {
                    grid[k] = contents::with_count(was, 1);
                }
            }
            upgrades::set_grid(&*host, &mut up, &grid);
        }
        if crafted == 0 {
            return (Outcome::Nothing, None);
        }
        c.upgrades[j] = Some(up);
        return (Outcome::Changed(c), None);
    }
    if i == base {
        return (Outcome::View(View::Main { page: 0 }), None);
    }
    if i == base + 8 {
        for k in 0..9 {
            if grid[k].as_ref().is_some_and(contents::is_unknown) {
                continue;
            }
            if let Some(st) = grid[k].take() {
                places::give_or_drop(host, player, &st);
            }
        }
        upgrades::set_grid(&*host, &mut up, &grid);
        c.upgrades[j] = Some(up);
        return (Outcome::Changed(c), None);
    }
    (Outcome::Nothing, None)
}

/// Opens the menu for a storage at `loc`: its contents get an id if they have none. The menu is
/// the mod's own type (`sophisticatedcore:storage_9_*`), whose screen (`screen.rs`) draws the
/// original Java layout; the session's state travels in the data slots (`sync`).
pub fn open(
    host: &mut dyn ServerHost,
    uuid: u128,
    loc: Loc,
    replace: MenuReplace,
) -> Option<Session> {
    let (mut st, kind) = places::storage_at(host, uuid, &loc)?;
    let had = contents::uuid(&st);
    let id = contents::ensure_uuid(&mut st);
    if had.is_none() && !places::write(host, uuid, &loc, Some(st.clone())) {
        return None;
    }
    let c = Contents::read(&*host, &st, kind);
    let slots = c.slots.len();
    // A double chest (twice the tier's slots) shows its own 12-wide layout; anything else its
    // 9-wide pages.
    let columns = if slots > kind.slot_count() && kind.slot_count() == 12 {
        12
    } else {
        9
    };
    let rows = (slots.div_ceil(columns as usize).clamp(1, 5) + 1) as u8;
    let mut s = Session {
        window: 0,
        loc,
        id,
        kind,
        slots,
        view: View::Main { page: 0 },
        rows,
        columns,
        also: None,
    };
    let title = title(&*host, &st, kind);
    let player = host.player(uuid)?;
    let menu_id = s.menu_id();
    let Some(key) = host
        .menu_keys()
        .into_iter()
        .find(|k| k.id(host).is_some_and(|n| n.as_str() == menu_id))
    else {
        eprintln!("[sophisticatedcore] menu type {menu_id} isn't declared (data/*/sunrise/menu)");
        return None;
    };
    let mut request = mod_api::ModMenuOpen::new(key, Text::literal(title));
    request.extra = encode_open(&s);
    request.data = initial_data(&*host, &s, &c);
    request.replace = replace;
    match player.open_mod_menu(host, request) {
        Ok(Some(menu)) => {
            let Some(window) = menu.container_id(&*host) else {
                let _ = menu.close_container(host);
                return None;
            };
            s.window = window;
            let items = render(host, &s, &c);
            let _ = menu.set_items(host, items);
            sync(host, menu, &s, &c);
            Some(s)
        }
        Ok(None) => None,
        Err(e) => {
            eprintln!("[sophisticatedcore] open_mod_menu: {e:?}");
            None
        }
    }
}

/// The menu's data slots at open: view, page, pages, upgrade count, and the switch flags.
pub fn initial_data(host: &dyn mod_api::Host, s: &Session, c: &Contents) -> Vec<i32> {
    let mut data = vec![0i32; 16];
    fill_data(&mut data, host, s, c);
    data
}

/// Writes the session's state into the menu's data slots (`screen.rs::draw` reads them).
pub fn sync(host: &mut dyn ServerHost, menu: MenuRef, s: &Session, c: &Contents) {
    let mut data = vec![0i32; 16];
    fill_data(&mut data, &*host, s, c);
    for (i, v) in data.iter().enumerate() {
        let _ = menu.set_data_slot(host, i, *v);
    }
}

/// The screen's data slots, `screen.rs`'s layout: view, page, pages, upgrades, selected, exact,
/// the view's upgrade slot, the view's own page count, the enabled and switchable flags.
fn fill_data(data: &mut [i32], host: &dyn mod_api::Host, s: &Session, c: &Contents) {
    data[0] = i32::from(view_id(&s.view));
    let (page, selected, view_pages) = match &s.view {
        View::Main { page } => (*page, -1, s.pages()),
        View::Filter { slot: j, page, .. } => (*page, -1, filter_view_pages(host, s, c, *j)),
        View::Tags { page, .. } => (*page, -1, s.pages()),
        View::Crafting { slot: _, selected } => (0, selected.map_or(-1, |k| k as i32), 1),
        View::Stonecutter { page, .. } => (*page, -1, s.pages()),
        _ => (0, -1, 1),
    };
    data[1] = page as i32;
    data[2] = s.pages() as i32;
    data[3] = c.upgrades.len().clamp(0, 7) as i32;
    data[4] = match &s.view {
        View::Main { .. } => -1,
        v => view_slot(v).map_or(-1, |j| j as i32),
    };
    data[5] = view_pages as i32;
    data[6] = i32::from(c.exact);
    data[7] = selected;
    data[8] = 0;
    data[9] = 0;
    for (j, up) in c.upgrades.iter().enumerate().take(7) {
        let Some(up) = up else { continue };
        if upgrades::of(host, up).is_some_and(|u| switchable(&u)) {
            data[9] |= 1 << j;
        }
        if upgrades::flag(up, "enabled", true) {
            data[8] |= 1 << j;
        }
    }
    // The view's own page count for the drawn arrows (a filter's pages, or the storage's).
    if !matches!(s.view, View::Main { .. }) {
        data[2] = view_pages as i32;
    }
}

/// The upgrades a switch column shows (`KeybindHandler`'s toggleable set: the upgrades whose
/// working the enabled flag turns on and off; the structural and one-of-a-kind ones have none).
fn switchable(u: &upgrades::Upgrade) -> bool {
    matches!(
        u.kind,
        Kind::Pickup
            | Kind::Magnet
            | Kind::Void
            | Kind::Feeding
            | Kind::Restock
            | Kind::Deposit
            | Kind::Refill
            | Kind::Pump
            | Kind::XpPump
            | Kind::Hopper
            | Kind::Cooking(_)
            | Kind::ToolSwapper
    )
}

/// The upgrade slot a view is showing, if any.
fn view_slot(view: &View) -> Option<usize> {
    match view {
        View::Filter { slot, .. }
        | View::Tags { slot, .. }
        | View::Crafting { slot, .. }
        | View::Jukebox { slot }
        | View::Cooking { slot }
        | View::Hopper { slot }
        | View::Stonecutter { slot, .. }
        | View::Smithing { slot, .. }
        | View::Fluid { slot } => Some(*slot),
        View::Main { .. } => None,
    }
}

/// How many pages the current filter view shows (a filter of `base` items per page).
fn filter_view_pages(host: &dyn mod_api::Host, s: &Session, c: &Contents, j: usize) -> usize {
    let Some(up) = c.upgrades.get(j).cloned().flatten() else {
        return 1;
    };
    let Some(u) = upgrades::of(host, &up) else {
        return 1;
    };
    let key = match &s.view {
        View::Filter { key, .. } | View::Tags { key, .. } => *key,
        _ => "",
    };
    let n = crate::filter_view::count_items(host, &up, &u, key);
    n.div_ceil(s.control().max(1)).max(1)
}

/// The player's open menu, when it is the window `window`.
pub fn live(host: &dyn ServerHost, uuid: u128, window: i32) -> Option<MenuRef> {
    let menu = host.player(uuid)?.container_menu(host)?;
    (menu.container_id(host) == Some(window)).then_some(menu)
}

/// A pressed drawn control (`screen.rs` sends its id as a menu button). The actions reuse the
/// legacy control row's click logic, so the pane slots stay a working fallback for them.
pub fn press(
    host: &mut dyn ServerHost,
    uuid: u128,
    s: &Session,
    c: &Contents,
    id: i32,
) -> (Outcome, Option<&'static str>) {
    let Some(player) = host.player(uuid) else {
        return (Outcome::Close, None);
    };
    let view = s.view.clone();
    match id {
        BTN_SORT => {
            let mut c = c.clone();
            sort(host, s.kind, &mut c);
            (Outcome::Changed(c), None)
        }
        BTN_SORT_EXACT => {
            let mut c = c.clone();
            c.exact = !c.exact;
            let msg = if c.exact {
                "Memory slots now match components too"
            } else {
                "Memory slots now match the item only"
            };
            (Outcome::Changed(c), Some(msg))
        }
        BTN_PAGE_NEXT => page_turn(host, player, s, c, false),
        BTN_PAGE_PREV => page_turn(host, player, s, c, true),
        BTN_BACK => (Outcome::View(View::Main { page: 0 }), None),
        n if (BTN_SWITCH..BTN_SWITCH + 7).contains(&n) => {
            switch_upgrade(host, s, c, (n - BTN_SWITCH) as usize)
        }
        n if n >= BTN_TOGGLE_BASE => toggle(host, player, uuid, s, c, &view, n - BTN_TOGGLE_BASE),
        _ => (Outcome::Nothing, None),
    }
}

/// A page arrow, in the view the session shows.
fn page_turn(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    s: &Session,
    c: &Contents,
    back: bool,
) -> (Outcome, Option<&'static str>) {
    let right = back;
    let base = s.control() as i32;
    match &s.view {
        View::Main { page } => {
            let n = s.pages();
            if n <= 1 {
                return (Outcome::Nothing, None);
            }
            let next = if right {
                (page + n - 1) % n
            } else {
                (page + 1) % n
            };
            (Outcome::View(View::Main { page: next }), None)
        }
        View::Filter { .. } => {
            crate::filter_view::click(host, player, s, c, base, &s.view.clone(), right)
        }
        View::Tags { .. } => {
            crate::filter_view::click_tags(host, player, s, c, base + 3, &s.view.clone(), right)
        }
        View::Stonecutter { slot, page } => crate::station::click_stonecutter(
            host,
            player,
            s,
            c,
            base + 4,
            (*slot, *page),
            (right, false),
        ),
        _ => (Outcome::Nothing, None),
    }
}

/// An upgrade column switch: the upgrade's enabled flag flips, as the open key's toggle does.
fn switch_upgrade(
    host: &mut dyn ServerHost,
    _s: &Session,
    c: &Contents,
    j: usize,
) -> (Outcome, Option<&'static str>) {
    let Some(up) = c.upgrades.get(j).cloned().flatten() else {
        return (Outcome::Nothing, None);
    };
    if !upgrades::of(host, &up).is_some_and(|u| switchable(&u)) {
        return (Outcome::Nothing, None);
    }
    let mut c = c.clone();
    let Some(up) = c.upgrades.get_mut(j).and_then(Option::as_mut) else {
        return (Outcome::Nothing, None);
    };
    let on = !upgrades::flag(up, "enabled", true);
    upgrades::set_flag(up, "enabled", on);
    (
        Outcome::Changed(c),
        Some(if on {
            "Upgrade switched on"
        } else {
            "Upgrade switched off"
        }),
    )
}

/// A settings view's drawn toggle, as the legacy control row's pane of the same role.
fn toggle(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    uuid: u128,
    s: &Session,
    c: &Contents,
    view: &View,
    k: i32,
) -> (Outcome, Option<&'static str>) {
    let base = s.control() as i32;
    match view_id(view) {
        VIEW_FILTER => {
            let slot = match k {
                0 => base + 1,
                1 => base + 2,
                2 => base + 3,
                3 => base + 6,
                _ => base + 7,
            };
            crate::filter_view::click(host, player, s, c, slot, view, false)
        }
        VIEW_TAGS => crate::filter_view::click_tags(host, player, s, c, base + 7, view, false),
        VIEW_JUKEBOX => {
            let slot = base + 2 + k.clamp(0, 4);
            click_jukebox(host, player, s, c, slot, view_slot(view).unwrap_or(0), uuid)
        }
        VIEW_COOKING => {
            let j = view_slot(view).unwrap_or(0);
            let key = if k == 0 { "inputFilter" } else { "fuelFilter" };
            (
                Outcome::View(View::Filter {
                    slot: j,
                    key,
                    page: 0,
                }),
                None,
            )
        }
        VIEW_CRAFTING => {
            let (j, selected) = match view {
                View::Crafting { slot, selected } => (*slot, *selected),
                _ => return (Outcome::Nothing, None),
            };
            click_crafting(host, player, s, c, base + 8, j, selected, false)
        }
        _ => (Outcome::Nothing, None),
    }
}

/// The menu's title: the stack's own name, else the storage's (with its wood: "Oak Chest").
fn title(host: &dyn Host, st: &ItemStack, kind: &StorageItem) -> String {
    let _ = host;
    let wood = contents::get_str(&contents::custom_data(st), "woodType")
        .filter(|_| storage_items::wooden(kind));
    let own = match wood {
        Some(w) if !storage_items::wood_name(&w).is_empty() => {
            match kind.name.strip_prefix("Limited ") {
                Some(rest) => format!("Limited {} {rest}", storage_items::wood_name(&w)),
                None => format!("{} {}", storage_items::wood_name(&w), kind.name),
            }
        }
        _ => kind.name.to_string(),
    };
    let double = contents::slots_of(st, kind) > kind.slot_count();
    let own = if double { format!("Large {own}") } else { own };
    match st
        .components()
        .and_then(|c| contents::Nbt::at(c.as_nbt(), "minecraft:custom_name").cloned())
    {
        Some(Tag::String(s)) => s.to_string_lossy(),
        Some(Tag::Compound(t)) => contents::get_str(&t, "text").unwrap_or(own),
        _ => own,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn control_cells_follow_the_position() {
        assert_eq!(control_cells(27, 0), (Some(27), 35));
        assert_eq!(control_cells(27, 1), (Some(35), 27));
        assert_eq!(control_cells(27, 2), (Some(35), 27));
        assert_eq!(control_cells(27, 3), (None, 35));
    }

    use super::*;

    #[test]
    fn a_backpack_nests_only_with_an_inception_upgrade_outside_and_none_inside() {
        assert!(nests(true, false, false));
        assert!(!nests(false, false, false));
        assert!(!nests(true, true, false));
        assert!(!nests(true, false, true));
    }

    #[test]
    fn container_rules_follow_the_original() {
        let sh = Some(Family::ShulkerBox);
        let bp = Some(Family::Backpack);
        // A backpack never goes in a backpack; a shulker box goes in one unless the setting denies containers.
        assert!(refuses_container(
            "sophisticatedbackpacks:backpack",
            bp,
            true,
            false,
            false
        ));
        assert!(!refuses_container(
            "minecraft:red_shulker_box",
            None,
            true,
            false,
            false
        ));
        assert!(refuses_container(
            "minecraft:red_shulker_box",
            None,
            true,
            true,
            false
        ));
        assert!(!refuses_container(
            "minecraft:stone",
            None,
            true,
            true,
            false
        ));
        // No shulker box in a shulker box; a backpack goes in unless the setting denies it and it cannot fit.
        assert!(refuses_container(
            "sophisticatedstorage:shulker_box",
            sh,
            false,
            false,
            false
        ));
        assert!(!refuses_container(
            "sophisticatedbackpacks:backpack",
            bp,
            false,
            false,
            false
        ));
        assert!(refuses_container(
            "sophisticatedbackpacks:backpack",
            bp,
            false,
            true,
            false
        ));
        assert!(!refuses_container(
            "sophisticatedbackpacks:backpack",
            bp,
            false,
            true,
            true
        ));
    }

    #[test]
    fn rows() {
        let leather = storage_items::by_item("sophisticatedbackpacks:backpack").unwrap();
        assert_eq!(rows_for(leather.slots), 4);
        let s = Session {
            window: 1,
            loc: Loc::Inv(0),
            id: [0; 4],
            kind: leather,
            slots: 27,
            view: View::Main { page: 0 },
            rows: 4,
            columns: 9,
            also: None,
        };
        assert_eq!(
            (s.page_size(), s.pages(), s.control(), s.own_slots()),
            (27, 1, 27, 43)
        );
        let gold = storage_items::by_item("sophisticatedbackpacks:gold_backpack").unwrap();
        let s = Session {
            kind: gold,
            slots: gold.slots,
            rows: rows_for(gold.slots),
            ..s
        };
        assert_eq!((s.rows, s.page_size(), s.pages()), (6, 45, 2));
        let nether = storage_items::by_item("sophisticatedbackpacks:netherite_backpack").unwrap();
        let s = Session {
            kind: nether,
            slots: nether.slots,
            rows: rows_for(nether.slots),
            ..s
        };
        assert_eq!(s.pages(), 3);
        assert_eq!(inventory_slot(&s, s.own_slots() as i32), Some(9));
        assert_eq!(inventory_slot(&s, s.own_slots() as i32 + 27), Some(0));
    }
}
