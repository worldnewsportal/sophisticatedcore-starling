# Complete Technical Handoff — Sophisticated Backpacks & Storage (Sunrise / Starling 0.9.2)

This document gives an autonomous coding agent everything needed to bring this **Minecraft Rust Edition (Sunrise / Starling 0.9.2)** port of **Sophisticated Backpacks & Sophisticated Storage** to **true Java Edition UI/UX parity ("Zero Difference")** without wasting turns rediscovering the codebase.

## 1. Environment & Pinned Build

- Target runtime: **Starling 0.9.2 (Sunrise 0.1.0)** on Android (Vulkan, Mali-G57 MC2) and desktop Sunrise.
- Game version: **Minecraft: Java Edition 26.3** (rewritten in Rust, no JVM).
- Mod ID: `sophisticatedcore`, version `0.5.4`
- Namespaces declared: `["sophisticatedbackpacks", "sophisticatedstorage"]`
- Sunrise API: `api = "0.2"`, `capabilities = ["registries"]`
- Pinned commits (`sunrise-mod.toml`):
```toml
# Sophisticated Backpacks and Storage for Sunrise: native code in src/ with its data/ and assets/.
id = "sophisticatedcore"
name = "Sophisticated Backpacks and Storage"
version = "0.5.4"
description = "Tiered backpacks, chests, barrels and shulker boxes whose contents travel with them, with upgrades that work while you carry them."
authors = ["P3pp3rF1y", "Ridanisaurus", "Salandora", "arismoko"]
license = "GPL-3.0-only"
credits = "Ported to Minecraft 26.3 by lavoide, and to Sunrise by arismoko."
homepage = "https://github.com/arismoko/sunrise-ports"
side = "both"
namespaces = ["sophisticatedbackpacks", "sophisticatedstorage"]
api = "0.2"
capabilities = ["registries"]

[native]
game = "26.3"
sunrise = "814d486a73389a36d02a4e5b1e04e43edd13a439"
mixins = "e59da9094f0c2fdda6c627fe9eff22dec6a906f0"
```

## 2. Prior Fixes Already Applied (Do Not Revert)

1. Fixed **44 reversed vanilla wood IDs** (`minecraft:<wood>_stripped_<type>` → `minecraft:stripped_<wood>_<type>`) across:
   - `data/sophisticatedbackpacks/recipe/auto_smoking_upgrade_from_auto_smelting_upgrade.json`
   - `data/sophisticatedbackpacks/recipe/smoking_upgrade_from_smelting_upgrade.json`
2. Removed **14 unused Chipped compatibility recipes** inside `data/sophisticatedstorage/recipe/` (which `src/crafting.rs:52` and `src/crafting.rs:159` intentionally exclude).
3. Removed stale registry metadata files (`page.toml`, `page/world.png`).
4. Note from original port patch (`STARLING-0.9.2-COMPATIBILITY.txt`):
```text
Compatibility patch for Starling 0.9.2 / Sunrise SDK 814d486

Changes:
- EntityRef::velocity -> EntityRef::delta_movement.
- EntityRef::set_velocity -> EntityRef::set_delta_movement; the Result is intentionally
  ignored, preserving the source mod's previous best-effort movement behavior.
- AttachmentCodec encode/decode callbacks now accept CodecContext; encode returns
  Ok(Some(compound)) under the SDK's current persistence contract.
- Updated the [native].sunrise pin to the SDK whose API source matches Starling 0.9.2.
- Kept the existing horizon-mixins revision; it matches Starling 0.9.2's source.

This is a source/API compatibility patch only. A successful Starling build and in-game
behavior still need to be verified on the target device.
```

## 3. Codebase Map (36 Rust Modules)

| Module | Lines |
| :--- | ---: |
| `src/chest_render.rs` | 497 |
| `src/compression.rs` | 1227 |
| `src/contents.rs` | 777 |
| `src/cooking.rs` | 823 |
| `src/crafting.rs` | 768 |
| `src/everlasting.rs` | 180 |
| `src/filter.rs` | 392 |
| `src/filter_view.rs` | 694 |
| `src/fluid_view.rs` | 578 |
| `src/fluids.rs` | 1185 |
| `src/hopper.rs` | 468 |
| `src/hopper_view.rs` | 261 |
| `src/inception.rs` | 80 |
| `src/infinity.rs` | 115 |
| `src/jukebox.rs` | 621 |
| `src/lib.rs` | 2408 |
| `src/liquid_caps.rs` | 226 |
| `src/menu.rs` | 1589 |
| `src/mobs.rs` | 522 |
| `src/network.rs` | 1104 |
| `src/options.rs` | 864 |
| `src/paintbrush.rs` | 258 |
| `src/places.rs` | 276 |
| `src/render.rs` | 814 |
| `src/states.rs` | 68 |
| `src/station.rs` | 510 |
| `src/storage.rs` | 1708 |
| `src/storage_items.rs` | 478 |
| `src/swapper.rs` | 462 |
| `src/table.rs` | 692 |
| `src/ticking.rs` | 936 |
| `src/tool.rs` | 281 |
| `src/upgrade_click.rs` | 117 |
| `src/upgrades.rs` | 391 |
| `src/worn.rs` | 229 |
| `src/xp_bucket.rs` | 83 |

### Key UI & Rendering Files

- `src/menu.rs` — Currently uses Sunrise's generic `open_menu` chest layout: paged rows of slots + a single bottom control row (sort, upgrade slots, page button). Explicitly notes the engine limit: **a mod menu's cursor and player slots cannot be written for the host player**, so clicks currently transfer stacks directly instead of picking them up onto the cursor.
- `src/filter_view.rs` — Upgrade filter screen flattened into the control row / top row.
- `src/fluid_view.rs` — Tank, battery, pump, and XP pump views flattened into top/control rows.
- `src/hopper_view.rs` — Hopper upgrade 6-side mode + input/output filter view flattened into top/control rows.
- `src/table.rs` — Decoration Table container & logic.
- `src/render.rs` — 3D renderer for painted barrels & Limited Barrels front items, counts, fill levels, and upgrade icons.
- `src/chest_render.rs` — 3D renderer for animated chest & shulker box lids, locks, paint, and tier overlays.
- `src/upgrade_click.rs` — World click handling to insert upgrades into placed storages/controllers.
- `src/lib.rs` — Entrypoint (`#[mod_api::sunrise_mod]`), hook wiring, session management, client keys, and tooltip handling.

## 4. Bundled Original Java GUI Textures (Already in `assets/`)

| Texture Path | Dimensions | Mode |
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

## 5. Target Parity Specification (Original Java Edition Behavior)

### Sophisticated Backpacks
- **6 Tiers** & upgrade slot counts: Leather (**1**), Copper (**1**), Iron (**2**), Gold (**3**), Diamond (**5**), Netherite (**7**).
- Wearable in chestplate/Curio slot, dyeable, placeable with `Shift+Right-Click`, picked up with bare hand, slot memory & sorting.
- **Upgrades**: Pickup/Advanced (9/16 slots), Magnet/Advanced (3/5 blocks, 16 slots), Filter/Advanced (9/16), Restock/Advanced (9/16), Deposit/Advanced (9/16), Refill/Advanced (6/12 with slot targeting & middle-click pick), Compacting/Advanced, Void/Advanced (overflow mode), Smelting/Smoking/Blasting (+ auto), Crafting, Stonecutter, Anvil, Smithing Table, Feeding/Advanced, Tool Swapper, Tank, Pump, Battery, Experience Pump (XP storage + Mending repair), Jukebox/Advanced (1/12 discs, shuffle/repeat), Everlasting (immune to explosions/fire/lava/cactus/despawn/void), Inception (1 layer deep), Infinity (Admin/Survival).
- **Stack Upgrades** (multiplicative, max 3 in backpack): Starter (`1.5×`), T1 (`2×`), T2 (`4×`), T3 (`8×`), T4 (`16×`), Omega (`2,147,483,647`). Stack Downgrades: `÷8`, `÷16`, `÷32`.

### Sophisticated Storage
- **Containers**: Chests (combinable double chests), Barrels (all woods, omnidirectional), Shulker Boxes (inventory right-click stash), **Limited Barrels I–IV** (1–4 slots, front item + count + fill level; Limited I = 32 stacks base, IV = 8 stacks/slot, Netherite Limited I = 160 stacks, no stack-upgrade cap).
- **Tier Upgrades**: Basic Wooden → Copper → Iron → Gold → Diamond → Netherite in-world while preserving items, upgrades, and appearance.
- **Network**: Storage Controller (15-block range + Storage Links), Storage Tool (link/unlink + toggle fill/tier/upgrade visibility), Decoration Table & Paintbrush (per-face main/accent + inner accent on Limited II–IV; right-click Controller paints whole network).

## 6. Exact Steps to Reach "Zero Difference"

1. Run `cargo sunrise-mod check` and `cargo sunrise-mod build` against SDK `814d486a73389a36d02a4e5b1e04e43edd13a439` (verify `STARLING-0.9.2-COMPATIBILITY.txt` compiles cleanly on Rust/Starling first).
2. Inspect exact UV rectangles of the 10 bundled textures (`gui_controls.png`, `icons.png`, `storage_background_9/12*.png`, `decoration_table.png`, `decoration_table_elements.png`, `slots_background.png`).
3. Replace the generic `open_menu` paged-chest visual presentation in `src/menu.rs` with custom screen rendering (using Sunrise's client rendering/UI API or `[[native.bridge]]` / `[[native.mixin]]` against the pinned build) reproducing:
   - Exact 9-column and 12-column backgrounds with scrollbars.
   - Left/right side panels, sort/memory/settings buttons, search bar, and collapsible **Upgrade Tabs** on the right edge.
4. Port `filter_view.rs`, `fluid_view.rs`, `hopper_view.rs`, `cooking.rs`, `crafting.rs`, `jukebox.rs`, and `table.rs` views into their authentic side-tab / Decoration Table layouts using the exact button icons from `gui_controls.png` and `icons.png`.
5. Implement real cursor stack pickup, drag-and-drop, shift-click, right-click half-stack, and middle-click support (via upstream `mod_api` menu-cursor support or a clean `[[native.bridge]]` to Starling/Sunrise's screen handler).
6. Validate with `cargo sunrise-mod check`, `cargo sunrise-mod build`, `uses.json` regeneration if API symbols change, and runtime screenshots on Starling 0.9.2 / Sunrise (no panics, no missing textures, no refused recipes).

## 7. Known Non-Blocking Warnings in Starling 0.9.2 Logs

- `ignoring minecraft:ambient_entity_effect: no such vanilla particle in this version`
- `couldn't bind fluid tag c:experience: missing required member`
- `Narrator/ERROR` (Android unsupported), `wgpu_core` (`SURFACE_VIEW_FORMATS` / `@invariant`), `no title panorama`
