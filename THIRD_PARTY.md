# Other people's work

| Project | Author | Licence | Used here |
|---|---|---|---|
| [Zakuro](https://github.com/fearkov/zakuro) | fearkov | MIT, [copy](licenses/zakuro-LICENSE.txt) | runs the port; `runtime/` and `loader/` change it and quote small parts |
| [3dsrecomp](https://github.com/fearkov/3dsrecomp) | fearkov | MIT, declared as `license = "MIT"` in its `Cargo.toml` (commit d143f2c51834); it has no licence file of its own | translates the game's code; `recompiler/` uses it and quotes small parts |
| [Anime4K](https://github.com/bloc97/Anime4K) | bloc97 | MIT, [copy](licenses/anime4k-LICENSE.txt) | the numbers of its network `Upscale_CNN_x2_L`, which redraws the menus' pictures (`runtime/zakuro_patches/0036`); the code that runs it is our own |
| [libctru](https://github.com/devkitPro/libctru) | devkitPro and the libctru contributors | zlib, [copy](licenses/libctru-LICENSE.txt) | the 3DS program in `console_updater/` is built with it; not included here |
| [Lua](https://www.lua.org/) 5.4.8 | Lua.org, PUC-Rio | MIT, text at the end of `console/lua/lua.h` | runs the cheats in the 3DS build of the game; unchanged, in `console/lua/` |
| [Murecho](https://github.com/positype/Murecho-Project) | The Murecho Project Authors | SIL OFL 1.1, [copy](licenses/murecho-LICENSE.txt) | the game's text is drawn from it (`loader/letters.rs`); the font file is `runtime/fonts/Murecho-wght.ttf`, unchanged |
| [Input Prompts](https://kenney.nl/assets/input-prompts) 1.5A | Kenney (www.kenney.nl) | CC0 1.0, [copy](licenses/kenney-input-prompts-LICENSE.txt) | the signs of Xbox buttons and of keys in `runtime/buttons/glyphs.png`, recolored by `loader/buttons.rs`; the PlayStation ones there are our own drawings |
| [DejaVu Sans](https://dejavu-fonts.github.io/) | Bitstream, Tavmjong Bah, the DejaVu project | free, [copy](licenses/dejavu-LICENSE.txt) | the letters of that program, drawn into `console_updater/source/font.h` |
| Dragon Ball Fusion Save Editor 1.5 | Tinifan ("Copyright © Tinifan 2022" in the program) | none stated | features, save layouts and the level table of `runtime/save_editor_window.rs` and `runtime/save_editor_levels.txt`; no code copied |
| [The icon](https://commons.wikimedia.org/wiki/File:Dragonballstar.png) | Kaishin, on Wikimedia Commons | public domain | `runtime/icon/` |
| FusionStudio | NecroRex | Python part GPL-3.0-or-later, the rest not stated | its notes on the game's code; no code copied |
| Rust libraries | each its own authors | [list and texts](licenses/rust-crates.txt), made by `scripts/release/make_crate_licences.py` | in the built program |
| [type2-runtime](https://github.com/AppImage/type2-runtime) 20251108 | the AppImage project | MIT; it contains libfuse (LGPL-2.1), squashfuse, zstd and zlib, whose sources its address names | the part of the AppImage that starts it, unchanged |
| Rust libraries only the Linux program has | each its own authors | [list and texts](scripts/linux/rust-crates.txt), made by `scripts/release/make_crate_licences.py --linux` | in the AppImage |
| [gilrs](https://gitlab.com/gilrs-project/gilrs) | the gilrs project | see its own licence files | controllers; `runtime/fix_gilrs.py` changes one check in it |
| [DragonballFusionsNTR](https://github.com/ThisisCanada98/DragonballFusionsNTR) | ThisisCanada98, iSharingan, jmapjp; kimto for the zenkai code | none stated | the cheat codes in `cheats/`, which the Lua scripts were rewritten from |

Zakuro, 3dsrecomp, gilrs and the Rust libraries are not included in this repository; a released program contains them in compiled form.
Is something of yours used here in a way you don't want, or named wrongly? Open an issue and it gets changed.
