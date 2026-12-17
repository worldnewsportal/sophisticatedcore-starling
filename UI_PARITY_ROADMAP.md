# UI Parity Roadmap — Sophisticated Backpacks & Storage (Sunrise / Starling)

This project starts from the **fixed `sophisticatedcore-starling-0.9.2` source** (22,682 lines of Rust across 36 modules, pinned to Sunrise `814d486a73389a36d02a4e5b1e04e43edd13a439` / mixins `e59da9094f0c2fdda6c627fe9eff22dec6a906f0`).

## Fixes Already Applied

- Fixed **44 reversed vanilla wood IDs** (`minecraft:<wood>_stripped_<type>` → `minecraft:stripped_<wood>_<type>`) in:
  - `data/sophisticatedbackpacks/recipe/auto_smoking_upgrade_from_auto_smelting_upgrade.json`
  - `data/sophisticatedbackpacks/recipe/smoking_upgrade_from_smelting_upgrade.json`
- Removed **14 unused Chipped compatibility recipes** inside `data/sophisticatedstorage/recipe/` (which `src/crafting.rs:52,159` intentionally excludes).
- Removed stale legacy registry entries (`page.toml`, `page/world.png`).

## Bundled Original GUI Textures (Already Present)

| Texture Path | Dimensions (px) | Format |
| :--- | :--- | :--- |
| `assets/sophisticatedcore/textures/gui/gui_controls.png` | 256×256 | RGBA |
| `assets/sophisticatedcore/textures/gui/icons.png` | 256×256 | RGBA |
| `assets/sophisticatedcore/textures/gui/slots_background.png` | 256×256 | RGBA |
| `assets/sophisticatedcore/textures/gui/storage_background_12.png` | 256×256 | RGBA |
| `assets/sophisticatedcore/textures/gui/storage_background_12_wider.png` | 256×256 | RGBA |
| `assets/sophisticatedcore/textures/gui/storage_background_9.png` | 256×256 | RGBA |
| `assets/sophisticatedcore/textures/gui/storage_background_9_wider.png` | 256×256 | RGBA |
| `assets/sophisticatedstorage/textures/gui/decoration_table.png` | 256×256 | RGBA |
| `assets/sophisticatedstorage/textures/gui/decoration_table_elements.png` | 64×64 | RGBA |
| `assets/sophisticatedstorage/textures/gui/limited_barrels.png` | 256×256 | RGBA |

## What Separates Current `src/menu.rs` from Exact Java Parity

1. **Menu container vs. custom screen**: `src/menu.rs` currently uses Sunrise's generic `open_menu` chest layout (paged rows + single bottom control row) instead of rendering the bundled `storage_background_9/12*.png` textures with scrollbars and exact slot coordinates.
2. **Cursor / drag-and-drop engine limit**: As noted at the top of `src/menu.rs`, a Sunrise mod menu's cursor and player slots cannot currently be written for the host player — clicking moves stacks directly instead of picking them up onto the cursor. Achieving true Java drag-and-drop requires either upstream `mod_api` menu-cursor support or a `[[native.bridge]]` / `[[native.mixin]]` patch against Starling/Sunrise's screen handler.
3. **Side Upgrade Tabs**: `src/filter_view.rs`, `src/fluid_view.rs`, and `src/hopper_view.rs` currently place controls into the chest menu's top/control rows instead of collapsible side tabs drawn from `gui_controls.png` and `icons.png`.

## Recommended Incremental Order (Using GitHub Actions CI)

1. Confirm baseline `cargo sunrise-mod check` and `cargo sunrise-mod build` pass on `814d486a73389a36d02a4e5b1e04e43edd13a439`.
2. Add a client-side `CustomScreen` / bridge drawing `storage_background_9.png` and `storage_background_12.png` with exact slot framing and scrollbar.
3. Add collapsible right-side Upgrade Tab chrome using `gui_controls.png` and `icons.png` UVs.
4. Port each upgrade tab view (`filter_view`, `fluid_view`, `hopper_view`, `cooking`, `crafting`, `jukebox`) into its side tab.
5. Enable real cursor + player-slot writes once supported by Sunrise/Starling's menu host API (or via a dedicated native bridge).
