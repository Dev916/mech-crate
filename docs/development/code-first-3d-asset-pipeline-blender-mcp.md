---
title: "A Code-First 3D Asset Pipeline for Agents: Blender MCP, Headless Builds, Engine Verification and Sprite Baking"
category: frontend
languages: [python, typescript, javascript]
complexity: advanced
publish: false
use_cases:
  - "having an agent build 3D models, props or kits in Blender for three.js, react-three-fiber or Godot and proving they are right in the engine"
  - "choosing between driving Blender through the Blender MCP and running build scripts headless"
  - "matching generated assets to concept art with a build, bake and compare loop a script can run"
  - "shipping many units as 2D sprites baked from 3D models so no model reaches the player's device"
  - "writing an ASSETS.md rules file and an asset brief that give an agent numbers to hit"
  - "setting up the blender-asset-pipeline skill and the MCP for Blender add-on on a new machine"
summary: "The asset pipeline built for Siegeframe and packaged as the blender-asset-pipeline skill, with everything needed to reuse it. The rule it enforces is that Blender is not the finish line: an asset is done when the target engine loads the exported file and reports the size, triangle count, origin and names in the brief. Covers the ingredients (Blender, the MCP for Blender add-on, the skill's three Python modules and its headless three.js and Godot verifiers), the rules file and the brief, the eight-step loop, detail tiers and what makes an asset stop looking low poly, articulated machines without a skeleton, the move from MCP sessions to one headless command per asset, a build, bake and compare loop against concept boards, baking 3D models to pixel-art sprite sheets with four render passes at one scale, the limits found (parallel Blender workers, unseeded bakes, drafts overwriting real sheets), measured times and sizes, and an adoption checklist."
provenance: researched
researched: 2026-12-27
sources:
  - ~/.claude/skills/blender-asset-pipeline/SKILL.md (repository nyvorin/claude-skills)
  - ~/.claude/skills/blender-asset-pipeline/scripts/asset_pipeline.py, hardsurface.py, bake_pbr.py
  - ~/.claude/skills/blender-asset-pipeline/scripts/three/verify_three.mjs, shot_harness.mjs, viewer.html
  - ~/.claude/skills/blender-asset-pipeline/scripts/godot/verify_godot.gd
  - ~/.claude/skills/blender-asset-pipeline/engines/threejs.md, godot.md
  - Dev916/Siegeframe at 3ecc8c3 (2026-12-26), ASSETS.md
  - Dev916/Siegeframe CLAUDE.md ("Assets"), README.md ("Sprites", "Assets")
  - Dev916/Siegeframe art/try.sh, art/bake_sprites.mjs, art/compare_board.py, art/compare_views.py
  - Dev916/Siegeframe art/blender/sprite_common.py, hero_common.py, vehicle_tank/build.py
  - Dev916/Siegeframe apps/game/src/client/bake.ts, engine/pixelart.ts
  - Dev916/Siegeframe docs/handoffs/ (sessions 10, 14, 20, 22)
---

# A Code-First 3D Asset Pipeline for Agents

This is the art pipeline built for Siegeframe (an isometric strategy game) and packaged as a
Claude Code skill, `blender-asset-pipeline`. It lets an agent build 3D assets in Blender by
writing Python, prove each one in the real engine, and, for a game with many small units, bake
them to 2D sprite sheets so no 3D model reaches the player.

It is written so another project can pick it up: what to install, the rules that make it work,
the scripts and what each does, and what went wrong on the way. The process and engineering
side of the same project is in `agent-built-realtime-game-playbook.md`.

## The one rule

**Blender is not the finish line.** An asset is done when the target engine loads the exported
file and reports the numbers in the brief. "I created the mesh" is not done.

Everything else follows from it:

- Every build has numbers to hit, so "about a metre" cannot become 17 metres.
- A script, not an eye, measures the exported file in the engine.
- A failure found in the engine is fixed in Blender, never patched in engine code.
- A picture is taken and read after the last change. An agent that did not look does not say
  done.

## Ingredients

| Piece | What it is | Where it comes from |
|---|---|---|
| Blender | The modelling tool. Verified with Blender 5.3. | `/Applications/Blender.app` on a Mac |
| MCP for Blender | An MCP server and a Blender add-on that let an agent run Python in a live Blender and look at the viewport | `uvx mcp-for-blender`; add-on: `uvx mcp-for-blender install-addon`, enable it in Preferences, then N sidebar, "MCP for Blender", Connect. It listens on port 9876. |
| The skill | `SKILL.md`, three Python modules, two engine verifiers, two engine notes | `blender-asset-pipeline/` in the `nyvorin/claude-skills` repository, installed at `~/.claude/skills/blender-asset-pipeline` |
| A headless browser | Playwright's Chromium, with three.js beside it | `cd <skill>/scripts/three && npm install && npx playwright install chromium`, once |
| A rules file | `ASSETS.md` in the project root | Written before the first asset |

The MCP server is registered per project: `"blender": { "command": "uvx", "args":
["mcp-for-blender"] }`. A session started before the server was added does not see its tools;
restart the session.

The MCP tools the skill uses: `get_addon_status`, `get_scene_info`, `execute_blender_code`,
`look` (viewport pictures from several angles, in solid, material or wireframe mode),
`search_assets` and `import_asset` (asset libraries), `generate_3d` (a generator, only when the
user asks, since it may cost credits).

### What the skill's scripts do

`scripts/asset_pipeline.py` (import as `ap` inside Blender):

| Function | Purpose |
|---|---|
| `validate(names, size=, max_tris=, tol=0.005, origin=)` | Measures the evaluated meshes against the brief. Fails on size, triangle count, origin and broken geometry; warns on lesser geometry problems, missing UVs, default names (`Cube`, `.001`) and mesh data not named like its object. |
| `export_glb(names, path, at_origin=True, **gltf)` | Exports only the named objects, modifiers applied, +Y up, then reads the file back. Moves a kit piece to the origin for the export and puts it back. Restores the user's selection. |
| `hierarchy(root)` | The names under an articulated asset's root, for `validate` and `export_glb`. |
| `checkpoint(dir)` | Saves a copy of the scene. Never saves over or re-points the user's own file. |
| `unwrap(names)` | A smart-project UV unwrap. |
| `material_users(name)` | Every asset using a shared material, since changing it changes them all. |
| `read_glb(path)` | Reads a GLB's contents back without an engine. |

`scripts/hardsurface.py`: a `Kit` class for layered hard-surface geometry. Its parts are `box`
(tapers, bevels, inset panels), `cyl`, `ell`, `shell` (an armour plate cut from an ellipsoid,
with a rim), `arc`, `tube`, `bolt`, `bolt_ring`, `boss`, `piston`, `slats`, `vent`, `text`, and
`assemble(name, pivots, parents, materials)`, which turns named groups of geometry into a
parent-child hierarchy with each part's origin at its joint.

`scripts/bake_pbr.py`: turns flat-colour materials into baked texture sets (base colour, normal,
roughness and metalness, emission) with wear built from the geometry: tint per plate, grime in
crevices, chipped edges, streaks. The calls are `prepare(sets, out_dir, prefix, sizes=,
samples=)`, `start()`, which runs the passes in the background and writes a marker file when
finished, and `finish()`.

`scripts/three/verify_three.mjs`: opens a GLB in real three.js in headless Chromium, measures
it, takes a screenshot, prints a JSON report and exits 1 on any failure.

```bash
node verify_three.mjs model.glb --size 1.0,0.8,0.9 --max-tris 800 --origin bottom_center
node verify_three.mjs mech.glb --pose "Mech_01_Arm_Upper_L:-70,0,0;Mech_01_Head:0,-30,0"
```

It fails when: three.js cannot load the file; the size differs from the brief by more than the
tolerance; the triangle count is over budget; the base is not at Y = 0 or the pivot is off
centre; the top node's scale is not 1; a mesh has no normals; a material has no name; or
`--pose` names a node that is not in the file. It warns when the file requires an extension
the app's loader must be set up for. `--size` is always given in Blender axes, the same numbers
passed to `validate`, and the script converts.

`scripts/godot/verify_godot.gd` does the same in headless Godot, with the same flags.

`scripts/three/shot_harness.mjs` screenshots any page that sets `window.__harness` when it has
loaded. It is 15 lines and worth having in any web project:

```js
import { chromium } from 'playwright';
const [url, out, w = '1400', h = '1200', js = ''] = process.argv.slice(2);
const b = await chromium.launch({ args: ['--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist'] });
const p = await b.newPage({ viewport: { width: +w, height: +h } });
const errs = []; p.on('pageerror', (e) => errs.push(String(e))); p.on('console', (m) => { if (m.type() === 'error') errs.push(m.text()); });
await p.goto(url);
await p.waitForFunction('window.__harness !== undefined', null, { timeout: 180000 });
if (js) await p.evaluate(js);
await p.waitForTimeout(2500);
await p.screenshot({ path: out });
console.log(JSON.stringify({ ...(await p.evaluate('window.__harness')), parts: undefined, errors: errs }));
await b.close();
```

**Adding an engine** means adding one verifier that loads the file with the engine's own
importer, takes the same `--size`, `--max-tris`, `--origin` and `--tol` flags, prints a JSON
report with `pass`, and exits non-zero on failure, plus a note file with that engine's import
gotchas.

## The rules file and the brief

**`ASSETS.md` first.** If the project has none, write it before building and confirm it with
the owner. It fixes what every brief inherits:

- the engine target and file format
- units (metres) and axes: Blender is Z-up with the front facing −Y; three.js is Y-up with the
  front facing +Z; "never rescale in code to fix an export"
- the origin convention: bottom centre for props, on the floor between the feet for characters
- the naming pattern: objects `<Thing>_<Variant>_<NN>`, files in lower case, materials
  `<Surface>_<Family>_<Variant>`, letters, digits, `_` and `-` only
- triangle budgets per class of asset
- the export folder
- the palette, as named materials with values

If assets already exist, the rules follow them, not the skill's examples.

**The brief** is one block of numbers, stated back before building:

```
Name: Crate_SciFi_01          Materials: Metal_Hazard_A, Stripe_Hazard_A
Size: 1.0 x 0.8 x 0.9 m (Blender X, Y, Z-up)   Budget: <= 800 tris
Origin: bottom centre at Z=0  Style: hard edges, slight bevel
Target: three.js, GLB         Export: assets/models/crate_01.glb
```

If the request lacks numbers, fill them from the rules file and proceed. Ask only when the size
or the target cannot be known.

## The loop

| # | Step | How |
|---|---|---|
| 1 | Inspect | `get_scene_info`. Report what exists. Never delete the user's objects without saying so. |
| 2 | Checkpoint | `ap.checkpoint(...)` before the first build and before any big change. |
| 3 | Build | `execute_blender_code` in small steps: blockout, then refine. |
| 4 | Look | `look` from several angles, once shaded and once in wireframe. Judge against the brief. |
| 5 | Validate | `ap.validate(names, size=, max_tris=)`. Fix every failure, decide on every warning. |
| 6 | Export | `ap.export_glb(names, path)`. |
| 7 | Verify in engine | The engine's verify script with the same `--size` and `--max-tris`. Read the screenshot. |
| 8 | Report | Path, the engine's measured size and triangle count, warnings, anything not verified. |

Steps 5 to 7 repeat after every fix.

**Done means all five**, or the task is reported open with the missing one named:

1. The engine's measured size and triangle count match the brief.
2. A multi-angle look was taken after the last geometry change, and the engine screenshot was
   read.
3. Origin and scale are right in the engine: base at Y = 0, top node scale 1.
4. Names are publishable: no `.001`, no `Cube` or `Material`, mesh data named like its object.
5. Credits are recorded for anything from a library or a generator: source, author, licence.

## Detail tiers

State the tier in the brief. "It looks low poly" means the tier is wrong, not that it needs a
few more boxes.

| Tier | Use for | Geometry | Surface |
|---|---|---|---|
| Blockout | Proportions, a first look | Plain boxes | Flat colours |
| Prop | Kit pieces, background props: hundreds to a few thousand triangles | Hand-written `bmesh` | Flat-colour materials |
| Hero | Characters, vehicles, anything seen close: 100,000 triangles and more is normal | `hardsurface.Kit` | `bake_pbr` texture sets |

A hero asset needs all three of these. Any one missing and it still reads as low poly:

1. **Dense, layered geometry.** Curves at 24 to 40 segments, two-segment bevels, face-weighted
   normals. Armour is plates cut from an ellipsoid with gaps between them over a dark core, not
   one smooth blob. Then pistons, vents, tubes, bolt rings and inset panels.
2. **Baked surfaces.** `bake_pbr` with a `distress` from 0 (factory fresh) to 1 (faded, flaked,
   rusted). Tune at small textures and few samples, which takes seconds, look in the engine, and
   only then bake full size. Wear lightens a surface: judge it lit, not in the texture.
3. **Lighting in the viewer.** An environment map, filmic tone mapping, a warm key light with
   shadows, a cool rim, bloom on emissive parts. The same file looks like a toy under flat light.

Memory is the budget, not file size. A 4K texture is about 85 MB on the GPU with mipmaps. The
project's first hero mech was 155,000 triangles and its textures took about 400 MB of graphics
memory, which is why it never shipped in the game.

## Things that move

Ask before building anything with limbs, doors, turrets or wheels: **will it move?** A single
merged mesh can only move as a whole, and splitting it later means a rebuild.

For rigid machines, use a parent-child hierarchy and no skeleton:

- One Empty root named like the asset, on the floor at the pivot.
- One mesh object per moving part, named `<Asset>_<Part>`, with `_L` and `_R` for the asset's
  own left and right. Each part's origin sits at its joint. Zero rotation at rest.
- Parent in chain order (hips, torso, head; upper arm, lower arm, hand).
- Bake with `isolate=True`, so no part carries shadows from its neighbours in the rest pose.
- Test the pose twice: in Blender, and in the engine with `--pose`. A misspelt node name fails
  the run.

The engine then drives parts by name. In three.js a part with several materials arrives as a
`Group` and a part with one as a `Mesh`, under the same name either way. One shared set of part
names lets every walker use one walk cycle.

Soft or organic characters need an armature and skinning. The skill does not cover that.

## From MCP sessions to one headless command

The project started by building through the MCP, one tool call at a time. It ended with almost
nothing going through the MCP. Each asset is a script, and one command builds it:

```bash
/Applications/Blender.app/Contents/MacOS/Blender -b --python art/blender/<asset>/build.py
```

The script builds the geometry, validates it, and exports the file in the same run. The
project's rules say: change the script and run it again; do not edit meshes by hand. The MCP is
kept for looking at a model interactively and for the one bake that needs a live session.

Why this won:

- **An asset is reviewable and repeatable.** The source is text in git; the model is a build
  product.
- **Workers can run in parallel**, each its own Blender process, with no shared live scene.
- **A shared kit grows.** `sprite_common.py` and `hero_common.py` hold the palette as named
  materials and the project's own parts (`plate`, `hazard`, `rail`, `mast`, `lamp`, `pipe`,
  `silo`, `stairs`, `tread`, lettering, and more), on top of the skill's `Kit`. A new asset
  starts by copying the script most like it.
- **A draft switch.** `HERO_DRAFT=1` uses small textures and few samples: 40 seconds for the
  shapes, against 3 to 10 minutes for the real build.

A build script opens with the reference described in words: proportions, the parts list, each
face, the colours, and what the reference does not show. Writing that first is the skill's rule
for reference images, and it is what the build is checked against afterwards.

The first GPU bake on a machine compiles ray-tracing kernels and can sit for ten minutes with
Blender idle. A tool call will time out while the bake is still running. Do not send it again:
wait for the texture file to appear.

## Matching concept art: build, bake, compare

Each asset has a concept board in `art/reference/`. One command does the whole loop:

```bash
HERO_DRAFT=1 art/try.sh <build folder> <unit id> <sprite folder> <board prefix>   # 40 s
art/try.sh <build folder> <unit id> <sprite folder> <board prefix>                # 3 to 10 minutes
```

It runs the headless build, bakes the sprite sheet, and writes one picture to
`docs/sprite-proof/`: the baked result enlarged, the board's own in-game tile, and the result at
the size the game draws it. The agent reads that picture every time.

What made this work:

- **The acceptance bar is the comparison.** Workers reported "closer" as done. The rule became:
  "closer, but not a match" is rejected.
- **Judge in the product's own view.** An asset is judged on the page that renders it as the
  game will, not in a model viewer.
- **Protect what was accepted.** Once one view of a building is accepted, work on its other
  sides must not change that view: keep a copy of the accepted picture and compare after every
  bake.
- **Know what the pipeline repaints.** The sprite step replaces hue with a palette, so a worker
  cannot make a sprite warmer by changing a material's colour.
- **Refuse unknown ids.** The bake script refuses an id it does not know. The baker page drew a
  default model for an unknown id, which would have been saved over that model's real sheet.

### Reference art and other people's work

"All assets are generated for this project." A reference image that is someone else's product
or game asset is a style guide, not something to reproduce. An artist's tile kit turned out to
follow another game's files, and the owner's rule was: "do not use risky art directly, may
reference." The response was to list which families were affected, look at them for the look,
and build the project's own shapes from scratch.

Lettering on a model is real text read from its board, set in a real typeface, never invented
strokes.

## Baking 3D models to 2D sprites

For a game with many small units, the model is the source and a sprite sheet is what the
player's device loads. **No 3D model ships to players.** The saving only exists if sprites are
baked to image files ahead of time: rendering them live means loading the model first.

**One scale for everything.** Every unit is drawn at 0.153 metres per pixel, so each is its
true size beside the others and finer detail is wasted. Nothing is stretched to fill a square:
the baker gives each unit the smallest cell that holds it, in steps of 8 pixels. One exception
was made on the owner's word, because a 20-pixel soldier did not read: infantry are drawn 1.5
times true size, by the baker only. The models stay true.

**Four renders of every frame** (`src/client/bake.ts`, `engine/pixelart.ts`):

| Pass | What it gives |
|---|---|
| Lit | Each pixel's tone |
| Unlit paint and glow | Which pixels are accent colours, so a highlight on red stays red and a lamp stays amber |
| Depth | A dark line wherever one surface stands in front of another |
| Parts | A line where two jointed parts meet |

Each frame is then shrunk by a whole factor (a pixel is kept only when at least half its block
was covered, and is then fully opaque: sprites have no soft edges) and reduced to the palette
by distance in Oklab, where distance matches how different two colours look.

**The sheet.** A unit gets one row per facing (8, or 16 where the art needs it) and one column
per walk frame, at plain and `@2x` sizes; phones load only the plain one. Beside it,
`sheet.json` records the cell size, the anchor pixel that sits on the unit's map position,
metres per pixel and metres walked per animation loop, so the game never guesses.

**Still assets in four views.** A building is baked once for each quarter turn of the camera.
The game downloads only the view in use and drops it when the camera turns, so four views cost
a phone no more memory than one.

**Metadata passes that cannot change a picture.** Some passes only record where things are in
a picture (where smoke comes out, where lights sit). Each renders the picture again and refuses
to write unless it matches the file on disk pixel for pixel. A later tool can then never
silently change art that was already accepted.

**The baker is a page.** The bake runs in the browser on a tool page with the same rendering
setup as the viewer, driven by a script through the headless browser, so what is judged on the
page is exactly what is saved.

One unit's sheets are 81 KB on disk and 1.1 MB in memory.

## bpy notes that cost time

- Build parts in a temporary `bmesh` and merge; set `material_index` per part.
- Triangle counts: a box is 12; a box with every edge bevelled once is 44; a capped N-sided
  cylinder is 4N − 4.
- A script that fails halfway leaves orphans, and the retry then makes `Name.001`. After any
  error, remove what the failed run created before running again.
- Set colour on the Principled BSDF node, found by `node.type == "BSDF_PRINCIPLED"`.
- Set `material.use_backface_culling = True` on materials for closed props, or the exported
  material is double-sided.
- Reuse kit materials by name. Changing a shared material changes every asset that uses it.
- Operator enum lists can read empty; pass the value and catch `TypeError`.
- One Blender object with several materials becomes a group with one child mesh per material in
  three.js. Look an asset up by the group's name.
- Metal renders black in three.js until the app sets `scene.environment`.

## What went wrong

| What happened | What to do |
|---|---|
| An agent reported done without looking | The look step and done-criterion 2 |
| A size given as "about a metre" came out 17 m | Numbers in the brief; `validate(size=...)` |
| The pivot orbited a corner in the engine | The origin check in validate and verify |
| Ten Blender workers at once took the machine's load over 300; it ran out of memory and restarted | Three or four at most |
| A draft build was saved over a finished sheet | Drafts go to their own folder, or are never baked to the real one |
| Rebuilding an asset did not give the same pixels | The texture bake is unseeded. Seed it if repeatable output matters. |
| A worker tried to shift a sprite's colour by changing a material | The sprite step repaints hue; change the tone ramp instead |
| A glowing material over a large area baked to white | Use a painted colour for big areas and keep glows small |
| Blender's curve offset left text meshes with hundreds of open edges, and validation failed | Use the typeface's outlines as they are |
| A saved change to the baker's code, or a restart of the dev server, reloaded every baker page mid-bake | Do not edit the baker while bakes run |
| The dev server did not see a new sprite folder | Restart it: it only notices new folders at start |
| Another tool's install removed the shared headless browser | Its location can be overridden with an environment variable; reinstall it |

Parallel workers also slow each other: with several baking at once, one large unit's bake went
from 5 minutes to 15 and then 30. Run few enough that each still finishes in its usual time.

## Adopting this in a new project

1. Install Blender, the MCP for Blender add-on and the skill; run the one-time
   `npm install && npx playwright install chromium` in the skill's `scripts/three`.
2. Write `ASSETS.md`: target, units and axes, origin, names, budgets, export folder, palette.
3. Build one asset through the MCP with the eight-step loop, to learn the scene and settle the
   look with the owner.
4. Move it to a headless `build.py` on a shared kit file. From then on, new assets are scripts.
5. Add a page in the app that renders an asset the way the product will, and sets
   `window.__harness`. Judge there.
6. If there is reference art, write the compare script that puts the result beside it, and make
   "matches the reference" the bar.
7. If units are many and small, add the sprite baker: one scale, the four passes, a
   `sheet.json`, and the rule that no model ships.
8. Keep a credits file from the first library or generated asset.

## Related

- `agent-built-realtime-game-playbook.md`: the same project's process and server design,
  including the page-state hooks and checks this pipeline's scripts are reused for.

## Sources

Read on 27 December 2026:

1. `~/.claude/skills/blender-asset-pipeline/SKILL.md`, from the `nyvorin/claude-skills`
   repository.
2. The skill's `scripts/asset_pipeline.py`, `hardsurface.py`, `bake_pbr.py`,
   `three/verify_three.mjs`, `three/shot_harness.mjs`, `godot/verify_godot.gd`, and
   `engines/threejs.md`.
3. `Dev916/Siegeframe` at commit `3ecc8c3`: `ASSETS.md`; `CLAUDE.md`, "Assets"; `README.md`,
   "Sprites" and "Assets".
4. `Dev916/Siegeframe` `art/try.sh`, `art/bake_sprites.mjs`, `art/compare_board.py`,
   `art/blender/sprite_common.py`, `art/blender/hero_common.py`,
   `art/blender/vehicle_tank/build.py`.
5. `Dev916/Siegeframe` `apps/game/src/client/engine/pixelart.ts` and the header of
   `src/client/bake.ts`.
6. `Dev916/Siegeframe` `docs/handoffs/`, sessions 10, 14, 20 and 22, for the incidents and
   times.

## Verification notes

- The skill's text and the function lists were read from the installed files. The scripts were
  not run for this document.
- The pass list for the sprite baker is from `ASSETS.md` and the README; `bake.ts` itself (1,444
  lines) was not read in full.
- Times and sizes are the project's own records.
- The skill is verified by its author against three.js r187 and Blender 5.3. The Godot verifier
  exists; a Bevy one does not.
