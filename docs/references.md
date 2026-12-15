# References

This document lists official and research sources used by the design. Third-party data is used for bootstrap, discovery, and inventory only; official rules and card text remain authoritative.

## Primary official sources

- [Comprehensive Rules 2.3.0](https://files.disneylorcana.com/CRUpdate_EN_Oct-2026.pdf)
- [Official Lorcana resources page](https://disneylorcana.com/en/resources/)
- [Official card gallery](https://cards.disneylorcana.com/en-US/)

The official PDF is the governing rules document. The searchable HTML mirror below is convenient for section anchors, but it is not the authority:

- [Searchable Comprehensive Rules mirror](https://lorcana.gg/rules/comprehensive-rules/)

## Official set notes

- [The First Chapter Set Notes](https://cdn.ravensburger.com/lorcana/s1-set-notes-en)
- [Fabled Set Notes](https://disneylorcana.com/en/news/2025/08/2025-8-release-notes-fabled/)
- [Whispers in the Well Set Notes](https://disneylorcana.com/en/news/2025/11/2025-10_release-notes/)
- [Winterspell Set Notes](https://disneylorcana.com/en/news/2026/02/winterspell-release-notes/)
- [Attack of the Vine Set Notes](https://disneylorcana.com/en/news/2026/07/disney-lorcana-tcg-set-release-notes-attack-of-the-vine/)
- [Hyperia City Set Notes](https://disneylorcana.com/en/news/2026/10/disney-lorcana-tcg-set-release-notes-hyperia-city/)

Older set notes may contain useful timing examples, but later comprehensive-rule revisions and card errata can supersede them.

## Specific official announcements

- [Dual-Ink Cards](https://disneylorcana.com/en/news/2025/02/2025-2-10_dual-ink/)
- [Attack of the Vine set notes](https://disneylorcana.com/en/news/2026/07/disney-lorcana-tcg-set-release-notes-attack-of-the-vine/)
- [Hyperia City set notes](https://disneylorcana.com/en/news/2026/10/disney-lorcana-tcg-set-release-notes-hyperia-city/)

These were used for future-compatibility constraints such as dual inks, dual-named characters, Shift variants, ink-drop counters, and newer keyword behavior.

## Research sources and pinned snapshots

New-set content is bootstrapped from the two research sources below; the
workflow that consumes them is documented in
[`set-workflow.md`](set-workflow.md). The same APIs across numbered sets
were previously used to inventory card text patterns and identify high-risk
mechanics.

`scripts/fetch-set-snapshot.sh <set-number>` pins one snapshot of both into
`research/sets/set-N/` and records each file's source URL, retrieval date,
and SHA-256 in that directory's `SOURCE.ron`. The snapshot is committed to
the repo, and `lorcana-cli import-set` verifies the recorded hashes before
reading anything, refusing a snapshot whose bytes no longer match — so every
import is reproducible offline and pinned to exact bytes.

| File | Source | Provides |
| --- | --- | --- |
| `cards.json` | [Lorcast set API](https://api.lorcast.com/v0/sets/1/cards), `/v0/sets/N/cards` | Statistics, printings (collector numbers, rarities), classifications, display text |
| `abilities.json` | [LorcanaJSON](https://lorcanajson.org/) set data, `setdata.N.json` | Structured keyword instances with values, typed abilities, action effects |

Neither source is authoritative. Card behavior must be checked against
official English card text and current rules.

### Terms and attribution

Both sites state the same terms (recorded from their pages, December 2026):
they use trademarks and/or copyrights associated with Disney Lorcana TCG
under [Ravensburger's Community Code Policy](https://cdn.ravensburger.com/lorcana/community-code-en),
are expressly prohibited from charging for access to the content, and are
not published, endorsed, or specifically approved by Disney or Ravensburger.

- [Lorcast](https://lorcast.com/docs/api) — REST API documentation. The API
  is beta and rate-limited (a 50–100 ms delay between requests is asked
  for); our usage is a single two-file fetch per set.
- [LorcanaJSON](https://lorcanajson.org/) — card-data files for tool
  developers, not affiliated with Ravensburger or Disney; publishes
  checksums alongside each download.

## Commonly referenced rule sections

| Section | Meaning used by this design |
| --- | --- |
| [CR 1.5](https://lorcana.gg/rules/comprehensive-rules/#r-1-5) | Costs, payment modifiers, alternate costs |
| [CR 1.6](https://lorcana.gg/rules/comprehensive-rules/#r-1-6) | Ability categories |
| [CR 1.8](https://lorcana.gg/rules/comprehensive-rules/#r-1-8) | Game-state checks |
| [CR 1.9](https://lorcana.gg/rules/comprehensive-rules/#r-1-9) | Damage |
| [CR 3](https://lorcana.gg/rules/comprehensive-rules/#r-3-1) | Turn structure |
| [CR 4](https://lorcana.gg/rules/comprehensive-rules/#r-4-1) | Turn actions |
| [CR 5.1](https://lorcana.gg/rules/comprehensive-rules/#r-5-1) | Card states and stacks |
| [CR 6.1](https://lorcana.gg/rules/comprehensive-rules/#r-6-1) | General ability/effect semantics |
| [CR 6.2](https://lorcana.gg/rules/comprehensive-rules/#r-6-2) | Triggered abilities |
| [CR 6.4](https://lorcana.gg/rules/comprehensive-rules/#r-6-4) | Static abilities |
| [CR 6.5](https://lorcana.gg/rules/comprehensive-rules/#r-6-5) | Replacement effects |
| [CR 6.7](https://lorcana.gg/rules/comprehensive-rules/#r-6-7) | Resolving cards and effects |
| [CR 7](https://lorcana.gg/rules/comprehensive-rules/#r-7-1) | Zones and the bag |
| [CR 8](https://lorcana.gg/rules/comprehensive-rules/#r-8-1) | Keywords |
| [CR 9](https://lorcana.gg/rules/comprehensive-rules/#r-9-1) | Multiplayer |

## Engineering sources

Rust coding standards used by this repository are summarized in [`rust-guidelines.md`](rust-guidelines.md); the primary sources:

- [Rust API Guidelines](https://rust-lang.github.io/api-guidelines/)
- [Clippy lint groups](https://doc.rust-lang.org/clippy/lints.html)
- [Microsoft Pragmatic Rust Guidelines](https://microsoft.github.io/rust-guidelines/)
- [Rust Engineering Best Practices (auser gist)](https://gist.github.com/auser/c3161f55a8393faa8af5ddda68c6befa)

## Cards frequently used as design proofs

These card names appear throughout the docs as semantic examples. They should be checked against the official card gallery when implementing.

- Ariel – Spectacular Singer
- Rapunzel – Gifted with Healing
- Ursula – Power Hungry
- Stitch – Rock Star
- Hades – King of Olympus
- Cheshire Cat – Not All There
- Steal from the Rich
- Be Prepared
- Moana – Of Motunui
- A Whole New World
- Thomas O’Malley – Savvy Vagabond
- The Black Cauldron
- Belle – Apprentice Inventor
- Intense Research
- Port Authority – Center Hub
- Minnie Mouse – Urban Visionary
- Merlin’s Wand
- I2I
- Baymax – Amped Up
