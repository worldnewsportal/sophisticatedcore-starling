//! The storage screens as registered mod menu screens (`register_menu_screen`): the original Java
//! backgrounds (`storage_background_9/12*.png`), the left upgrade column with its switches, the
//! sort button, the page scrollbar, and the upgrade settings as a right-side tab panel — drawn
//! from the bundled textures with the Java mod's own UV rectangles.
//!
//! The menu's slots are the mod's (`menu.rs`): the engine draws the stacks the server pushes into
//! them; this module draws everything around them and maps presses on drawn controls to menu
//! buttons (`menu.rs::button`). Slot positions follow StorageScreenBase: the grid at x 8 + 18 * col,
//! y 18 + 18 * row; the upgrade column 15 px left of the panel, 16 px apart from y 6; the player
//! inventory at the label + 12.
use std::sync::Arc;

use mod_api::{ClientHost, DrawContext, MenuScreen, MenuScreenLayout, MenuScreenOpen, Registrar, ScreenSlot, Text};

use crate::menu;

/// gui_controls.png's controls, as ButtonDefinitions/GuiHelper name them.
const CONTROLS: &str = "sophisticatedcore:gui/gui_controls";
/// icons.png's small button foregrounds.
const ICONS: &str = "sophisticatedcore:gui/icons";
/// The slot frames sheet (12 columns of 18 px frames).
const SLOT_FRAMES: &str = "sophisticatedcore:gui/slots_background";

const SMALL_BUTTON: [f32; 2] = [29.0, 18.0];
const SMALL_BUTTON_HOVER: [f32; 2] = [41.0, 18.0];
const SWITCH: [f32; 2] = [65.0, 0.0];
const SWITCH_HOVER: [f32; 2] = [71.0, 0.0];
/// The settings tab panel drawn right of the storage screen.
const TAB_PANEL: [f32; 2] = [130.0, 0.0];
const TAB_PANEL_SIZE: [f32; 2] = [123.0, 255.0];

/// What the server opened the menu with (`menu.rs::open`), kept by the screen's callbacks.
#[derive(Clone, Debug)]
struct Snapshot {
    /// Storage rows shown per page (1..=5, or 2 for a double chest's 12-wide grid).
    rows: u8,
    /// Columns on a line: 9, or 12 for a double chest.
    columns: u8,
}

impl Snapshot {
    /// The menu's own slots below the player's: the grid region plus the control row and the
    /// upgrade column (`menu.rs`'s layout).
    fn base(&self) -> usize {
        usize::from(self.columns) * usize::from(self.rows)
    }
    fn own_slots(&self) -> usize {
        self.base() + 16
    }
    /// 176/182 or 230/236, wider by 6 when a scrollbar shows.
    fn image_width(&self, pages: usize) -> f32 {
        let wide = f32::from(self.columns) * 18.0 + 14.0;
        if pages > 1 {
            wide + 6.0
        } else {
            wide
        }
    }
    fn image_height(&self) -> f32 {
        114.0 + 18.0 * f32::from(self.rows)
    }
}

/// Where a press landed, as `menu.rs::press` ids.
#[derive(Clone, Copy)]
enum Hit {
    Sort,
    PageNext,
    PagePrev,
    Switch(usize),
    Back,
    Toggle(usize),
}

fn decode(extra: &[u8]) -> Snapshot {
    // rows, columns packed by `menu.rs::encode_open` (little endian).
    let rows = extra.first().copied().unwrap_or(3).clamp(1, 5);
    let columns = extra.get(1).copied().unwrap_or(9);
    Snapshot { rows, columns }
}

/// Registers the screens for the storage menus (and, later, the decoration table's).
pub fn register(r: &mut dyn Registrar) {
    for rows in 1..=5u8 {
        let id = format!("sophisticatedcore:storage_9_{rows}");
        r.register_menu_screen(&id, Arc::new(move |_: &dyn ClientHost, open: MenuScreenOpen<'_>| {
            Some(build(decode(open.extra), open.title.cloned()))
        }))
        .unwrap_or_else(|e| eprintln!("[sophisticatedcore] {id}: {e}"));
    }
    r.register_menu_screen(
        "sophisticatedcore:storage_12_2",
        Arc::new(|_: &dyn ClientHost, open: MenuScreenOpen<'_>| {
            Some(build(decode(open.extra), open.title.cloned()))
        }),
    )
    .unwrap_or_else(|e| eprintln!("[sophisticatedcore] storage_12_2: {e}"));
}

fn build(snap: Snapshot, title: Option<Text>) -> MenuScreen {
    let layout = MenuScreenLayout {
        width: snap.image_width(1),
        height: snap.image_height(),
        slots: layout_slots(&snap),
        inventory_x: 8.0,
        inventory_y: snap.image_height() - 82.0,
        own_labels: true,
        own_background: true,
        ..Default::default()
    };
    let state = ScreenState {
        snap: snap.clone(),
        title,
    };
    let draw_state = state.clone();
    let click_state = state.clone();
    MenuScreen::new(layout)
        .with_draw(move |_host, frame, draw| draw_state.draw(frame, draw))
        .with_click(move |_, frame, right| click_state.click(frame, right))
        .with_tooltip(move |_, frame, slot, lines| state.tooltip(frame, slot, lines))
}

/// The declared slot places (the Main view's; the draw callback repositions per view).
fn layout_slots(snap: &Snapshot) -> Vec<Option<ScreenSlot>> {
    let base = snap.base();
    let mut slots = Vec::with_capacity(snap.own_slots());
    let cols = usize::from(snap.columns);
    for i in 0..base {
        let col = (i % cols) as f32;
        let row = (i / cols) as f32;
        slots.push(Some(ScreenSlot {
            position: [8.0 + 18.0 * col, 18.0 + 18.0 * row],
            no_item_icon: None,
        }));
    }
    // The legacy control row: the drawn buttons replace it; its slots stay off screen.
    for _ in 0..9 {
        slots.push(Some(ScreenSlot {
            position: [-2000.0, -2000.0],
            no_item_icon: None,
        }));
    }
    // The upgrade column, 15 px left of the panel, 16 px apart from y 6.
    for i in 0..7 {
        slots.push(Some(ScreenSlot {
            position: [-15.0, 6.0 + 16.0 * i as f32],
            no_item_icon: None,
        }));
    }
    slots
}

#[derive(Clone)]
struct ScreenState {
    snap: Snapshot,
    /// The menu's title (the storage's name), lent once at construction.
    title: Option<Text>,
}

/// A drawn control's hit box, panel-relative.
struct Zone {
    at: [f32; 2],
    size: [f32; 2],
    hit: Hit,
}

impl ScreenState {
    /// The drawn controls of the current view, panel-relative, hit boxes and ids.
    fn zones(&self, view: u8, _page: usize, pages: usize, upgrades: usize, width: f32) -> Vec<Zone> {
        let mut v = Vec::new();
        if view == menu::VIEW_MAIN {
            // Sort button, top right on the title line (SortButtonsPosition default).
            v.push(Zone {
                at: [width - 31.0, 4.0],
                size: [12.0, 12.0],
                hit: Hit::Sort,
            });
            if pages > 1 {
                // The scrollbar's ends move a page (the original scrolls rows; the port pages).
                let x = width - 13.0;
                v.push(Zone {
                    at: [x, 17.0],
                    size: [12.0, 12.0],
                    hit: Hit::PagePrev,
                });
                v.push(Zone {
                    at: [x, self.snap.image_height() - 99.0],
                    size: [12.0, 12.0],
                    hit: Hit::PageNext,
                });
            }
            for i in 0..upgrades {
                v.push(Zone {
                    at: [-24.0, 6.0 + 16.0 * i as f32],
                    size: [6.0, 12.0],
                    hit: Hit::Switch(i),
                });
            }
        } else {
            v.push(Zone {
                at: [width + 6.0, 4.0],
                size: [12.0, 12.0],
                hit: Hit::Back,
            });
            // The settings views' toggles and controls, along the panel's top row.
            for (k, _label) in view_buttons(view).iter().enumerate() {
                v.push(Zone {
                    at: [width + 22.0 + 14.0 * k as f32, 4.0],
                    size: [12.0, 12.0],
                    hit: Hit::Toggle(k),
                });
            }
        }
        v
    }

    fn draw(&self, frame: mod_api::MenuScreenFrame<'_>, draw: &mut dyn DrawContext) {
        let data = frame.data;
        let view = data.first().copied().unwrap_or(i32::from(menu::VIEW_MAIN)) as u8;
        let page = data.get(1).copied().unwrap_or(0).max(0) as usize;
        let pages = data.get(2).copied().unwrap_or(1).max(1) as usize;
        let upgrades = data.get(3).copied().unwrap_or(0).clamp(0, 7) as usize;
        let enabled = data.get(8).copied().unwrap_or(0) as u32;
        let switchable = data.get(9).copied().unwrap_or(0) as u32;
        let width = self.snap.image_width(if view == menu::VIEW_MAIN { pages } else { 1 });
        let height = self.snap.image_height();
        let [ox, oy] = frame.origin;
        let at = frame.at;
        let zones = self.zones(view, page, pages, upgrades, width);
        let hovered = zones.iter().position(|z| {
            at[0] >= ox + z.at[0] && at[0] < ox + z.at[0] + z.size[0]
                && at[1] >= oy + z.at[1] && at[1] < oy + z.at[1] + z.size[1]
        });

        // The panel behind everything but the player's inventory area.
        let _ = storage_background(draw, ox, oy, self.snap.columns, width, height);
        if view != menu::VIEW_MAIN {
            // The settings tab panel right of the screen, where the view's slots go.
            let _ = draw.sprite(
                CONTROLS,
                [TAB_PANEL[0], TAB_PANEL[1], TAB_PANEL_SIZE[0], 160.0],
                [ox + width, oy + 4.0, TAB_PANEL_SIZE[0], 160.0],
                None,
            );
        }

        // Slot frames for the grid, the original's slots_background.png one blit per block of rows.
        if view == menu::VIEW_MAIN {
            let _ = draw.sprite(
                SLOT_FRAMES,
                [0.0, 0.0, width - 14.0, height - 114.0],
                [ox + 7.0, oy + 17.0, width - 14.0, height - 114.0],
                None,
            );
        }

        // The upgrade column's background and the switches, StorageScreenBase.drawUpgradeBackground.
        if view == menu::VIEW_MAIN && upgrades > 0 {
            let col_x = ox - 21.0;
            let without_bottom = 4 + 16 * upgrades;
            let _ = draw.sprite(CONTROLS, [0.0, 0.0, 26.0, 4.0], [col_x, oy, 26.0, 4.0], None);
            let _ = draw.sprite(
                CONTROLS,
                [0.0, 4.0, 25.0, (without_bottom - 4) as f32],
                [col_x, oy + 4.0, 25.0, (without_bottom - 4) as f32],
                None,
            );
            let _ = draw.sprite(
                CONTROLS,
                [0.0, 198.0, 25.0, 6.0],
                [col_x, oy + without_bottom as f32, 25.0, 6.0],
                None,
            );
            for i in 0..upgrades {
                if switchable & (1 << i) != 0 {
                    let y = oy + 5.0 + 16.0 * i as f32;
                    let _ = draw.sprite(
                        CONTROLS,
                        [0.0, 204.0, 7.0, 18.0],
                        [col_x - 4.0, y, 7.0, 18.0],
                        None,
                    );
                }
            }
        }

        // The drawn controls.
        for (i, z) in zones.iter().enumerate() {
            let hover = hovered == Some(i);
            match z.hit {
                Hit::Sort => {
                    let _ = draw.sprite(
                        CONTROLS,
                        [if hover { SMALL_BUTTON_HOVER[0] } else { SMALL_BUTTON[0] },
                         if hover { SMALL_BUTTON_HOVER[1] } else { SMALL_BUTTON[1] }, 12.0, 12.0],
                        [ox + z.at[0], oy + z.at[1], 12.0, 12.0],
                        None,
                    );
                    let _ = draw.sprite(ICONS, [0.0, 144.0, 12.0, 12.0],
                        [ox + z.at[0], oy + z.at[1], 12.0, 12.0], None);
                }
                Hit::PagePrev | Hit::PageNext => {
                    let _ = draw.sprite(
                        CONTROLS,
                        [if hover { SMALL_BUTTON_HOVER[0] } else { SMALL_BUTTON[0] },
                         if hover { SMALL_BUTTON_HOVER[1] } else { SMALL_BUTTON[1] }, 12.0, 12.0],
                        [ox + z.at[0], oy + z.at[1], 12.0, 12.0],
                        None,
                    );
                    let arrow_y = if matches!(z.hit, Hit::PagePrev) { 156.0 } else { 168.0 };
                    let _ = draw.sprite(ICONS, [12.0, arrow_y, 12.0, 12.0],
                        [ox + z.at[0], oy + z.at[1], 12.0, 12.0], None);
                }
                Hit::Switch(i) => {
                    let on = enabled & (1 << i) != 0;
                    let _ = draw.sprite(
                        CONTROLS,
                        [if hover { SWITCH_HOVER[0] } else { SWITCH[0] },
                         if hover { SWITCH_HOVER[1] } else { SWITCH[1] }, 6.0, 12.0],
                        [ox + z.at[0], oy + z.at[1], 6.0, 12.0],
                        None,
                    );
                    let _ = draw.sprite(ICONS, [if on { 4.0 } else { 0.0 }, 128.0, 4.0, 10.0],
                        [ox + z.at[0] + 1.0, oy + z.at[1] + 1.0, 4.0, 10.0], None);
                }
                Hit::Back => {
                    let _ = draw.sprite(
                        CONTROLS,
                        [if hover { SMALL_BUTTON_HOVER[0] } else { SMALL_BUTTON[0] },
                         if hover { SMALL_BUTTON_HOVER[1] } else { SMALL_BUTTON[1] }, 12.0, 12.0],
                        [ox + z.at[0], oy + z.at[1], 12.0, 12.0],
                        None,
                    );
                    let _ = draw.sprite(ICONS, [12.0, 156.0, 12.0, 12.0],
                        [ox + z.at[0], oy + z.at[1], 12.0, 12.0], None);
                }
                Hit::Toggle(k) => {
                    let _ = draw.sprite(
                        CONTROLS,
                        [if hover { SMALL_BUTTON_HOVER[0] } else { SMALL_BUTTON[0] },
                         if hover { SMALL_BUTTON_HOVER[1] } else { SMALL_BUTTON[1] }, 12.0, 12.0],
                        [ox + z.at[0], oy + z.at[1], 12.0, 12.0],
                        None,
                    );
                    if let Some(uv) = view_toggle_icon(view, k as u8) {
                        let _ = draw.sprite(ICONS, [uv[0], uv[1], 12.0, 12.0],
                            [ox + z.at[0], oy + z.at[1], 12.0, 12.0], None);
                    }
                }
            }
        }

        // The scrollbar rail between the arrows.
        if view == menu::VIEW_MAIN && pages > 1 {
            let x = width - 13.0;
            let top = 29.0;
            let bottom = height - 99.0;
            if bottom > top {
                let _ = draw.sprite(
                    CONTROLS,
                    [113.0, 4.0, 4.0, 52.0],
                    [ox + x, oy + top, 4.0, bottom - top],
                    None,
                );
                let span = (bottom - top - 20.0).max(0.0);
                let knob = (span * (page as f32) / ((pages - 1).max(1) as f32)).round();
                let _ = draw.sprite(
                    CONTROLS,
                    [113.0, 16.0, 4.0, 20.0],
                    [ox + x, oy + top + knob, 4.0, 20.0],
                    None,
                );
            }
        }

        // The title and the inventory label, as the screen's own labels.
        if let Some(title) = &self.title {
            let _ = draw.draw_gui(&mut |canvas| canvas.text(title, [8.0, 6.0], 0x40404040, false));
        }
        let _ = draw.text("Inventory", [ox + 8.0, oy + height - 94.0], 0x40404040, false);
    }

    fn click(&self, frame: mod_api::MenuScreenFrame<'_>, right: bool) -> Option<i32> {
        let data = frame.data;
        let view = data.first().copied().unwrap_or(i32::from(menu::VIEW_MAIN)) as u8;
        let pages = data.get(2).copied().unwrap_or(1).max(1) as usize;
        let upgrades = data.get(3).copied().unwrap_or(0).clamp(0, 7) as usize;
        let width = self.snap.image_width(if view == menu::VIEW_MAIN { pages } else { 1 });
        let [ox, oy] = frame.origin;
        let zones = self.zones(view, data.get(1).copied().unwrap_or(0).max(0) as usize, pages, upgrades, width);
        let at = frame.at;
        for z in &zones {
            if at[0] >= ox + z.at[0] && at[0] < ox + z.at[0] + z.size[0]
                && at[1] >= oy + z.at[1] && at[1] < oy + z.at[1] + z.size[1]
            {
                return Some(button_id(z.hit, right));
            }
        }
        None
    }

    fn tooltip(
        &self,
        frame: mod_api::MenuScreenFrame<'_>,
        slot: Option<u32>,
        lines: &mut Vec<(Text, u32)>,
    ) {
        if slot.is_some() {
            return;
        }
        let data = frame.data;
        let view = data.first().copied().unwrap_or(i32::from(menu::VIEW_MAIN)) as u8;
        let pages = data.get(2).copied().unwrap_or(1).max(1) as usize;
        let upgrades = data.get(3).copied().unwrap_or(0).clamp(0, 7) as usize;
        let width = self.snap.image_width(if view == menu::VIEW_MAIN { pages } else { 1 });
        let [ox, oy] = frame.origin;
        let zones = self.zones(view, data.get(1).copied().unwrap_or(0).max(0) as usize, pages, upgrades, width);
        let at = frame.at;
        for z in &zones {
            if at[0] >= ox + z.at[0] && at[0] < ox + z.at[0] + z.size[0]
                && at[1] >= oy + z.at[1] && at[1] < oy + z.at[1] + z.size[1]
            {
                for (name, lore) in zone_tooltip(&z.hit) {
                    lines.push((Text::literal(name), 0xFFFFFFFF));
                    for l in lore {
                        lines.push((Text::literal(*l), 0xFFA0A0A0));
                    }
                }
                return;
            }
        }
    }
}

/// The background panel, `StorageGuiHelper.renderStorageBackground`: a top band, the player
/// inventory section from the sheet's bottom edge.
fn storage_background(
    draw: &mut dyn DrawContext,
    x: f32,
    y: f32,
    columns: u8,
    width: f32,
    height: f32,
) -> bool {
    let tex = match columns {
        12 => "sophisticatedcore:gui/storage_background_12",
        _ => "sophisticatedcore:gui/storage_background_9",
    };
    let rows_height = height - 114.0;
    let top_bottom = (rows_height / 2.0).min(150.0);
    let top = 17.0 + top_bottom;
    if !draw.sprite(tex, [0.0, 0.0, width, top], [x, y, width, top], None) {
        return false;
    }
    let bottom = 97.0 + top_bottom;
    let v = 256.0 - bottom;
    draw.sprite(tex, [0.0, v, width, bottom], [x, y + top, width, bottom], None)
}

/// The small controls of a settings view: `(icon uv, button kind)` per view, in row order.
fn view_buttons(view: u8) -> &'static [(&'static str, u8)] {
    match view {
        menu::VIEW_FILTER => &[("match", 0), ("list", 1), ("primary", 2), ("durability", 3), ("components", 4)],
        menu::VIEW_JUKEBOX => &[("play", 0), ("prev", 1), ("next", 2), ("shuffle", 3), ("repeat", 4)],
        menu::VIEW_COOKING => &[("input_filter", 0), ("fuel_filter", 1)],
        menu::VIEW_CRAFTING => &[("clear", 0)],
        _ => &[],
    }
}

fn view_toggle_icon(view: u8, k: u8) -> Option<[f32; 2]> {
    match (view, k) {
        (menu::VIEW_JUKEBOX, 0) => Some([32.0, 96.0]),
        (menu::VIEW_JUKEBOX, 1) => Some([48.0, 96.0]),
        (menu::VIEW_JUKEBOX, 2) => Some([64.0, 96.0]),
        (menu::VIEW_JUKEBOX, 3) => Some([80.0, 96.0]),
        (menu::VIEW_JUKEBOX, 4) => Some([96.0, 96.0]),
        (menu::VIEW_COOKING, 0) => Some([0.0, 32.0]),
        (menu::VIEW_COOKING, 1) => Some([16.0, 32.0]),
        (menu::VIEW_CRAFTING, 0) => Some([224.0, 64.0]),
        _ => None,
    }
}

fn zone_tooltip(hit: &Hit) -> Vec<(&'static str, &'static [&'static str])> {
    match hit {
        Hit::Sort => vec![(
            "Sort",
            &[
                "Merges and sorts the contents by item",
                "Right-click: memory slots match components too (or not)",
            ],
        )],
        Hit::PagePrev => vec![("Previous page", &["Click: the page before this one"])],
        Hit::PageNext => vec![("Next page", &["Click: the page after this one"])],
        Hit::Switch(_) => vec![(
            "Upgrade switch",
            &["Click: switch this upgrade on or off"],
        )],
        Hit::Back => vec![("Back", &["Click: back to the storage"])],
        Hit::Toggle(_) => vec![("Setting", &["Click: change this setting"])],
    }
}

/// A pressed control's menu button id, with the right button folded in where it means something.
fn button_id(hit: Hit, right: bool) -> i32 {
    match hit {
        Hit::Sort => {
            if right {
                menu::BTN_SORT_EXACT
            } else {
                menu::BTN_SORT
            }
        }
        Hit::PageNext => menu::BTN_PAGE_NEXT,
        Hit::PagePrev => menu::BTN_PAGE_PREV,
        Hit::Switch(i) => menu::BTN_SWITCH + i as i32,
        Hit::Back => menu::BTN_BACK,
        Hit::Toggle(k) => menu::BTN_TOGGLE_BASE + k as i32,
    }
}
