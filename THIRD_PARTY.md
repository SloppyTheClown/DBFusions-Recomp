# Other people's work

| Project | Author | Licence | Used here |
|---|---|---|---|
| [Zakuro](https://github.com/fearkov/zakuro) | fearkov | MIT, [copy](licenses/zakuro-LICENSE.txt) | runs the port; `runtime/` and `loader/` change it and quote small parts |
| [3dsrecomp](https://github.com/fearkov/3dsrecomp) | fearkov | MIT, declared as `license = "MIT"` in its `Cargo.toml` (commit d143f2c51834); it has no licence file of its own | translates the game's code; `recompiler/` uses it and quotes small parts |
| Dragon Ball Fusion Save Editor 1.5 | Tinifan ("Copyright © Tinifan 2022" in the program) | none stated | features, save layouts and the level table of `runtime/save_editor_window.rs` and `runtime/save_editor_levels.txt`; no code copied |
| [The icon](https://commons.wikimedia.org/wiki/File:Dragonballstar.png) | Kaishin, on Wikimedia Commons | public domain | `runtime/icon/` |
| FusionStudio | NecroRex | Python part GPL-3.0-or-later, the rest not stated | its notes on the game's code; no code copied |
| Rust libraries | each its own authors | [list and texts](licenses/rust-crates.txt), made by `scripts/release/make_crate_licences.py` | in the built program |
| [gilrs](https://gitlab.com/gilrs-project/gilrs) | the gilrs project | see its own licence files | controllers; `runtime/fix_gilrs.py` changes one check in it |
| [DragonballFusionsNTR](https://github.com/ThisisCanada98/DragonballFusionsNTR) | ThisisCanada98, iSharingan, jmapjp; kimto for the zenkai code | none stated | the cheat codes in `cheats/`, which the Lua scripts were rewritten from |

Zakuro, 3dsrecomp, gilrs and the Rust libraries are not included in this repository; a released program contains them in compiled form.
Is something of yours used here in a way you don't want, or named wrongly? Open an issue and it gets changed.
