# Tasks

## 1. Normalizer

- [x] 1.1 Whitespace collapse + apostrophe folding as one shared pass used by the renderer's round-trip comparisons and the `draft` report's canonical text line.

## 2. Renderer

- [x] 2.1 `render_ability`: triggered abilities — trigger phrase table (mirroring `one_trigger_prefix`), prefix-implied conditions, usage policy; refuse multi-trigger, non-implied conditions, and uncovered trigger variants.
- [x] 2.2 `render_effect`: sequence join on ", then", optional wrapping ("You may …"), player clauses (draw, lore, lose-lore, discards, reveal/look top-of-deck), self modifiers/keyword grants, object clauses via descriptor rendering (chosen and `each …` descriptors, deal/remove damage, banish, exert, ready, return-to-hand, ±N stats, keyword grants, your-characters grants).
- [x] 2.3 Typed `RenderError` for everything else; unit tests per phrase family.

## 3. Gates

- [x] 3.1 Widen the parse oracle to every configured set, including definition-level action effects; canonical form gained the signed-amount and selected-`MoveCards` unifications the widening demanded (befuddle, painting-the-roses-red). No divergence remains.
- [x] 3.2 Round-trip harness: render → normalize → re-parse → oracle equality with printed text carried through; covered-shape floor (128 shapes at landing).

## 4. Docs and gate

- [x] 4.1 Document the grammar, renderer, and both gates in `docs/testing.md`.
- [x] 4.2 `scripts/docker-run.sh ./scripts/check.sh` green — every stage passes except the pre-existing stale trained artifact (`lorcana-nn/assets/trained` vs the regenerated vocabulary; fails identically on HEAD without this change). A resumable training run is prepared under `runs/refresh-artifact` (`cargo run --release -p lorcana-nn --bin train -- --out runs/refresh-artifact`); promoting its best checkpoint completes this task.
  - Completed 2026-12-29 by the retuned-policy promotion (`runs/witness-after2/best`, iteration 150, 62.5% vs heuristic — the refresh-artifact cursor was stale and superseded). The full gate passes with no exceptions (GATE_EXIT=0, openspec 86/86).

