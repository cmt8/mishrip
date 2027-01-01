//! Plain-text rendering of events, views and decisions for `watch` and `play`.
//! This is a client: it is fed one seat's redacted events (`client::EventView`, D-090) and
//! names only what that seat may see; a prompt is built from the `PlayerView` only. It never
//! sees the `GameState` (D-092, checked by `cargo xtask check-deps`): it starts from the
//! catalog and the seat's view. `harness::narrate` is the host-side shortcut that makes both
//! from a state.
//!
//! The engine's event order is not the order a reader wants (a spell's targets come before
//! its `SpellCast`, a non-permanent spell's `Resolved` comes after its effects, a draw is a
//! `ZoneChange` followed by `Drew`). The [`Narrator`] therefore keeps a little state: it
//! buffers the details of a cast until the cast is announced, and holds back one event when
//! the next one explains it. What it used to guess (when a resolution begins, which mana was
//! paid, what a search found) the events say (D-090 part 2).

use card_model::describe;
use engine_core::client::{HIDDEN, Seat};
use engine_core::events::{DamageTarget, Event};
use engine_core::mana::ManaType;
use engine_core::stack::Target;
use engine_core::turn::Step;
use engine_core::view::{ObjectView, StackView};
use engine_core::zones::Zone;
use engine_core::{ObjectId, OptionDesc, PendingDecision, PlayerId, PlayerView};

fn p(p: PlayerId) -> String {
    format!("P{}", p.0)
}

/// What the narrator remembers about an object id (CR 400.7 gives every move a new id).
#[derive(Debug, Clone)]
struct Info {
    name: String,
    /// The catalog entry of the card (its front face), for turning it over.
    card: Option<card_model::CardDefId>,
    /// Which face is up (CR 712.6); 0 unless a `Transformed` event said otherwise.
    face: u8,
    owner: Option<PlayerId>,
    creature: bool,
}

/// An event held back until the next one shows whether it needs a line of its own.
#[derive(Debug, Clone)]
enum Pend {
    /// A permanent became tapped: for mana (next event `ManaAdded`), by attacking (next
    /// event `AttackerDeclared`), or by something else.
    Tap(ObjectId),
    /// A zone change that a following event may already say (`Drew`, `Discarded`,
    /// `Sacrificed`, `LandPlayed`).
    Move {
        new: ObjectId,
        from: Zone,
        to: Zone,
        /// Whose card (known even when which card isn't: CR 400.2).
        owner: Option<PlayerId>,
    },
    /// Damage to a player: a `LifeChanged` right after is the same news.
    Damage {
        source: ObjectId,
        target: PlayerId,
        amount: u32,
        combat: bool,
    },
    /// One card revealed (activating an ability from hand reveals it).
    Reveal { player: PlayerId, card: ObjectId },
    /// A discard that may turn out to be the cost of cycling.
    Discard { player: PlayerId, card: ObjectId },
}

/// Tracks object names through zone changes (CR 400.7 gives every move a new id), so log
/// lines can name objects that have since moved, and the state needed to put the engine's
/// events into reading order.
#[derive(Debug)]
pub struct Narrator {
    info: std::collections::BTreeMap<ObjectId, Info>,
    catalog: std::sync::Arc<card_model::CardCatalog>,
    pend: Option<Pend>,
    /// Consecutive `PriorityPassed` events since anything else happened.
    /// A resolution that began (`ResolutionBegan`), to be said once it doesn't fizzle.
    announce: Option<ObjectId>,
    /// Spells and abilities on the stack, bottom first, as announced.
    stack: Vec<ObjectId>,
    /// The stack object whose resolution is being narrated (its effects are indented).
    resolving: Option<ObjectId>,
    /// A spell moved to the stack whose `SpellCast` has not come yet, and where from.
    casting: Option<Zone>,
    /// Lines of that cast (targets, modes, payment), shown after the `casts` line.
    cast_buf: Vec<String>,
    /// Triggered abilities that have triggered but are not on the stack yet.
    triggers: Vec<(ObjectId, PlayerId, card_model::AbilityId)>,
    /// The ability just put on the stack, while nothing else has happened.
    just_announced: Option<ObjectId>,
    /// Permanents tapped for mana and mana added since the last payment.
    adds: Vec<(ManaType, u32)>,
    adds_src: Option<ObjectId>,
    adds_player: Option<PlayerId>,
    /// The last event was a `ManaAdded` (more mana from the same source follows).
    adds_open: bool,
    /// The permanent whose tap the next `ManaAdded` belongs to.
    tap_src: Option<ObjectId>,
    /// How much mana remains after the payment.
    pool: std::collections::BTreeMap<PlayerId, u32>,
    /// A search that has not (yet) taken a card out of the library.
    searching: Option<(PlayerId, bool)>,
    /// A step heading shown before the next line that happens in that step.
    pending_step: Option<&'static str>,
    /// The heading last shown this turn.
    last_heading: Option<&'static str>,
    /// Permanents untapped in the untap step (one summary line).
    untapped: Vec<ObjectId>,
    step: Option<Step>,
    /// Permanents tapped in the declare attackers step, until `AttackerDeclared` says
    /// they attack (the engine taps them all before declaring).
    attack_taps: Vec<ObjectId>,
    active: Option<PlayerId>,
    /// The damage just dealt, for "(X's damage)" on lifelink.
    last_damage: Option<(ObjectId, u32)>,
    /// Set by the settled `Move` before a `Sacrificed` / by `Reveal` before an activation.
    sacrificed_died: bool,
    from_hand: bool,
}

fn label(name: &str, id: ObjectId) -> String {
    if name.is_empty() {
        format!("nameless creature #{}", id.0)
    } else {
        name.into()
    }
}

impl Narrator {
    /// A narrator for `seat`: it names the objects the seat may see now, and learns the
    /// rest from the seat's redacted stream (`Event::Identified`), which is all it must be
    /// fed (D-090).
    ///
    /// What it starts from is what a client has (D-092): the catalog, and the seat's view of
    /// the game as the events begin (`engine_core::seat_view`).
    pub fn new(catalog: std::sync::Arc<card_model::CardCatalog>, view: &PlayerView) -> Self {
        let mut info = std::collections::BTreeMap::new();
        let mut learn = |o: &ObjectView| {
            // The printed name of the card (a copy is named by what it is, not what it shows).
            let card = o.printed.unwrap_or(o.card);
            info.insert(
                o.id,
                Info {
                    name: format!("{} ({})", label(&catalog.get(card).name, o.id), p(o.owner)),
                    card: Some(card),
                    face: o.face,
                    owner: Some(o.owner),
                    creature: o.card_types.contains(&card_model::CardType::Creature),
                },
            );
        };
        for o in view
            .battlefield
            .iter()
            .chain(&view.hand)
            .chain(&view.exile)
            .chain(&view.command)
            .chain(&view.revealed)
        {
            learn(o);
        }
        for pl in &view.players {
            let hidden = pl.hand.iter().chain(&pl.library).flatten();
            for o in pl.graveyard.iter().chain(&pl.library_top).chain(hidden) {
                learn(o);
            }
        }
        // Spells on the stack are objects too (abilities are named by their source).
        for s in view.stack.iter().filter(|s| s.ability.is_none()) {
            info.insert(
                s.id,
                Info {
                    name: format!(
                        "{} ({})",
                        label(&catalog.get(s.card).name, s.id),
                        p(s.controller)
                    ),
                    card: Some(s.card),
                    face: s.face,
                    owner: Some(s.controller),
                    creature: catalog
                        .get(s.card)
                        .card_types
                        .contains(&card_model::CardType::Creature),
                },
            );
        }
        Narrator {
            info,
            catalog,
            pend: None,
            announce: None,
            stack: Vec::new(),
            resolving: None,
            casting: None,
            cast_buf: Vec::new(),
            triggers: Vec::new(),
            just_announced: None,
            adds: Vec::new(),
            adds_src: None,
            adds_player: None,
            adds_open: false,
            tap_src: None,
            pool: std::collections::BTreeMap::new(),
            searching: None,
            pending_step: None,
            last_heading: None,
            untapped: Vec::new(),
            step: None,
            attack_taps: Vec::new(),
            active: None,
            last_damage: None,
            sacrificed_died: false,
            from_hand: false,
        }
    }

    pub fn name(&self, id: ObjectId) -> String {
        if id == ObjectId::NO_SOURCE {
            return "the monarch".into();
        }
        if id == HIDDEN {
            return "a card".to_string();
        }
        self.info
            .get(&id)
            .map(|i| i.name.clone())
            .unwrap_or_else(|| format!("#{}", id.0))
    }

    /// The name without the owner ("Forest", not "Forest (P0)").
    fn short(&self, id: ObjectId) -> String {
        let n = self.name(id);
        match n.rsplit_once(" (P") {
            Some((a, _)) => a.to_string(),
            None => n,
        }
    }

    fn owner(&self, id: ObjectId) -> Option<PlayerId> {
        self.info.get(&id).and_then(|i| i.owner)
    }

    /// Narrate a batch of events, merging consecutive draws by the same player. State
    /// carries over to the next batch (a cast or a resolution can span a decision).
    pub fn lines(&mut self, events: &[Event]) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let mut last_drawer: Option<PlayerId> = None;
        for e in events {
            let before = out.len();
            self.feed(e, &mut out);
            let drawer = match e {
                Event::Drew { player, .. } => Some(*player),
                _ => None,
            };
            // Only draws with nothing between them but their own zone changes are one line,
            // and only at the same nesting: a draw step is not a spell's draw.
            if !matches!(e, Event::Drew { .. } | Event::ZoneChange { .. }) {
                last_drawer = None;
            }
            if out.len() > before {
                if let (Some(d), Some(l)) = (drawer, last_drawer)
                    && d == l
                    && out.len() == before + 1
                    && before > 0
                    && indent(&out[before]) == indent(&out[before - 1])
                {
                    let line = out.pop().unwrap_or_default();
                    let what = line.split_once(" draws ").map_or("", |x| x.1);
                    let prev = out.last_mut().expect("previous draw");
                    if what == "a card" {
                        *prev = merge_count(prev);
                    } else {
                        prev.push_str(", ");
                        prev.push_str(what);
                    }
                }
                last_drawer = drawer;
            }
        }
        self.end_batch(&mut out);
        out
    }

    /// Feed one event; returns its log line(s), joined by newlines, if any. (Some events
    /// are held back until the next one, so a line may appear one call late.)
    pub fn line(&mut self, e: &Event) -> Option<String> {
        let mut out = Vec::new();
        self.feed(e, &mut out);
        if out.is_empty() {
            None
        } else {
            Some(out.join("\n"))
        }
    }

    /// Nothing more will be said about the held-back events of this batch.
    fn end_batch(&mut self, out: &mut Vec<String>) {
        // (Nothing fizzles after a suspension: the resolution has really begun.)
        if let Some(top) = self.announce.take() {
            if let Some(h) = self.pending_step.take() {
                self.last_heading = Some(h);
                out.push(h.to_string());
            }
            out.push(format!("  {} resolves", self.name(top)));
        }
        self.flush_adds(out);
        self.adds_open = false;
        // A tap may still turn into a mana tap in the next batch (a choice of color).
        if !matches!(self.pend, Some(Pend::Tap(_))) {
            self.flush_pend(out);
        }
        self.flush_untaps(out);
        self.drain_cast(out);
    }

    fn flush_attack_taps(&mut self, out: &mut Vec<String>) {
        for o in std::mem::take(&mut self.attack_taps) {
            let l = format!("  {} taps", self.name(o));
            self.emit(l, out);
        }
    }

    fn drain_cast(&mut self, out: &mut Vec<String>) {
        self.casting = None;
        out.append(&mut self.cast_buf);
    }

    fn flush_untaps(&mut self, out: &mut Vec<String>) {
        if self.untapped.is_empty() {
            return;
        }
        let ids = std::mem::take(&mut self.untapped);
        let who = self.active.map_or(String::new(), |a| format!("{} ", p(a)));
        out.push(format!(
            "  {who}untaps {} permanent(s): {}",
            ids.len(),
            self.counted(&ids, 60)
        ));
    }

    /// "4x Forest, Elf": names with counts, in order of first appearance, cut at `max`.
    fn counted(&self, ids: &[ObjectId], max: usize) -> String {
        let mut seen: Vec<(String, usize)> = Vec::new();
        for &id in ids {
            let n = self.short(id);
            match seen.iter_mut().find(|(s, _)| *s == n) {
                Some((_, c)) => *c += 1,
                None => seen.push((n, 1)),
            }
        }
        let mut s = String::new();
        for (i, (n, c)) in seen.iter().enumerate() {
            let part = if *c > 1 {
                format!("{c}x {n}")
            } else {
                n.clone()
            };
            if i > 0 {
                s.push_str(", ");
            }
            if s.len() + part.len() > max {
                s.push_str("...");
                break;
            }
            s.push_str(&part);
        }
        s
    }

    /// A line of the game log: indented under the resolving object, or kept back until the
    /// cast it belongs to is announced.
    fn emit(&mut self, line: String, out: &mut Vec<String>) {
        if let Some(h) = self.pending_step.take() {
            self.last_heading = Some(h);
            out.push(h.to_string());
        }
        let line = if self.resolving.is_some() && !line.starts_with('\n') {
            format!("    {}", line.trim_start())
        } else {
            line
        };
        if self.casting.is_some() {
            self.cast_buf.push(line);
        } else {
            out.push(line);
        }
    }

    fn flush_pend(&mut self, out: &mut Vec<String>) {
        let Some(pend) = self.pend.take() else {
            return;
        };
        let line = match pend {
            Pend::Tap(o) => Some(format!("  {} taps", self.name(o))),
            Pend::Move {
                new,
                from,
                to,
                owner,
            } => self.zone_line(new, from, to, owner),
            Pend::Damage {
                source,
                target,
                amount,
                combat,
            } => Some(self.damage_line(source, &p(target), amount, combat, "")),
            Pend::Reveal { player, card } => {
                Some(format!("  {} reveals {}", p(player), self.name(card)))
            }
            Pend::Discard { player, card } => {
                Some(format!("{} discards {}", p(player), self.name(card)))
            }
        };
        if let Some(l) = line {
            self.emit(l, out);
        }
    }

    fn damage_line(
        &self,
        source: ObjectId,
        to: &str,
        amount: u32,
        combat: bool,
        tail: &str,
    ) -> String {
        let kind = if combat { " combat damage" } else { " damage" };
        format!("  {} deals {amount}{kind} to {to}{tail}", self.name(source))
    }

    /// Let the held-back event be explained by `e`. Returns true if `e` is used up.
    fn settle(&mut self, e: &Event, out: &mut Vec<String>) -> bool {
        let Some(pend) = self.pend.clone() else {
            return false;
        };
        match (&pend, e) {
            (Pend::Tap(o), Event::ManaAdded { .. } | Event::ManaBundleAdded { .. }) => {
                self.tap_src = Some(*o);
                self.pend = None;
            }
            (Pend::Tap(o), Event::AttackerDeclared { attacker, .. }) if o == attacker => {
                self.pend = None;
            }
            (Pend::Move { new, from, to, .. }, ev) => {
                let explained = match (from, to, ev) {
                    (Zone::Library, Zone::Hand, Event::Drew { card, .. }) => card == new,
                    (Zone::Hand, Zone::Graveyard, Event::Discarded { card, .. }) => card == new,
                    (Zone::Hand, Zone::Battlefield, Event::LandPlayed { land, .. }) => land == new,
                    (Zone::Battlefield, Zone::Graveyard, Event::Sacrificed { object, .. }) => {
                        if object == new {
                            self.sacrificed_died = true;
                        }
                        object == new
                    }
                    _ => false,
                };
                if explained {
                    self.pend = None;
                } else {
                    self.flush_pend(out);
                }
            }
            (
                Pend::Damage {
                    source,
                    target,
                    amount,
                    combat,
                },
                Event::LifeChanged {
                    player,
                    delta,
                    life,
                },
            ) if player == target && *delta == -(*amount as i32) => {
                self.pend = None;
                let tail = format!(" ({} at {life})", p(*player));
                let l = self.damage_line(*source, &p(*target), *amount, *combat, &tail);
                self.emit(l, out);
                return true;
            }
            (Pend::Reveal { card, .. }, Event::AbilityActivated { source, .. })
                if card == source =>
            {
                self.from_hand = true;
                self.pend = None;
            }
            (Pend::Discard { player, card }, Event::Cycled { card: c, .. }) if card == c => {
                self.pend = None;
                let l = format!("{} cycles {}", p(*player), self.name(*card));
                self.emit(l, out);
                return true;
            }
            _ => self.flush_pend(out),
        }
        false
    }

    /// CR 117.4: when every player passes in a row with something on the stack, its top
    /// object starts to resolve, and everything until its `Resolved` belongs to it.
    /// "X resolves", once the event after `ResolutionBegan` shows it didn't fizzle (a
    /// spell whose targets are all illegal doesn't resolve, CR 608.2b).
    fn begin_resolution(&mut self, e: &Event, out: &mut Vec<String>) {
        if let Some(top) = self.announce.take()
            && !matches!(e, Event::Fizzled { object } if *object == top)
        {
            if let Some(h) = self.pending_step.take() {
                self.last_heading = Some(h);
                out.push(h.to_string());
            }
            out.push(format!("  {} resolves", self.name(top)));
        }
    }

    fn track_names(&mut self, e: &Event) {
        match e {
            // The seat gets to see this object (D-090): what it is.
            Event::Identified {
                object,
                card,
                face,
                owner,
            } => {
                // CR 708.8–9. The id can become known as a different
                // printing on a reveal or when a permanent turns up.
                if self.info.get(object).is_some_and(|i| i.card == Some(*card)) {
                    return;
                }
                let def = self.catalog.get(self.catalog.face(*card, *face));
                self.info.insert(
                    *object,
                    Info {
                        name: format!("{} ({})", label(&def.name, *object), p(*owner)),
                        card: Some(*card),
                        face: *face,
                        owner: Some(*owner),
                        creature: def.card_types.contains(&card_model::CardType::Creature),
                    },
                );
            }
            Event::ZoneChange {
                old, new, creature, ..
            } => {
                if let Some(mut i) = self.info.get(old).cloned() {
                    // As it last existed (D-090 part 2): what "dies" needs.
                    i.creature |= *creature;
                    // CR 712.6a: off the stack and battlefield a card has its front face.
                    if i.face != 0
                        && let Some(c) = i.card
                    {
                        i.face = 0;
                        let owner = i.owner.map_or(String::new(), |o| format!(" ({})", p(o)));
                        i.name = format!("{}{owner}", self.catalog.get(c).name);
                        i.creature = self
                            .catalog
                            .get(c)
                            .card_types
                            .contains(&card_model::CardType::Creature);
                    }
                    self.info.insert(*new, i);
                }
            }
            Event::MergedSeparated {
                new, owner, card, ..
            }
            | Event::MeldSeparated {
                new, owner, card, ..
            } => {
                let def = self.catalog.get(*card);
                self.info.insert(
                    *new,
                    Info {
                        name: format!("{} ({})", label(&def.name, *new), p(*owner)),
                        card: Some(*card),
                        face: 0,
                        owner: Some(*owner),
                        creature: def.card_types.contains(&card_model::CardType::Creature),
                    },
                );
            }
            Event::Mutated {
                object,
                spell,
                above: true,
            } => {
                if let Some(mut top) = self.info.get(spell).cloned() {
                    if let Some(card) = top.card {
                        top.name = label(
                            &self.catalog.get(self.catalog.face(card, top.face)).name,
                            *object,
                        );
                    }
                    self.info.insert(*object, top);
                }
            }
            Event::Melded { object, .. } => {
                if let Some(i) = self.info.get_mut(object)
                    && let Some(card) = i.card
                {
                    let def = self.catalog.get(self.catalog.face(card, 1));
                    i.name = label(&def.name, *object);
                    i.face = 1;
                    i.creature = def.card_types.contains(&card_model::CardType::Creature);
                }
            }
            Event::Transformed { object, face } => {
                if let Some(i) = self.info.get_mut(object)
                    && let Some(c) = i.card
                {
                    let def = self.catalog.get(self.catalog.face(c, *face));
                    let owner = i.owner.map_or(String::new(), |o| format!(" ({})", p(o)));
                    i.face = *face;
                    i.name = format!("{}{owner}", def.name);
                    i.creature = def.card_types.contains(&card_model::CardType::Creature);
                }
            }
            Event::AttackerDeclared { attacker: o, .. }
            | Event::BlockerDeclared { blocker: o, .. }
            | Event::DamageDealt {
                source: o,
                combat: true,
                ..
            } => {
                // CR 700.4: a creature that dies was a creature on the battlefield, however
                // it became one; attacking, blocking or dealing combat damage proves it.
                if let Some(i) = self.info.get_mut(o) {
                    i.creature = true;
                }
            }
            Event::CopiedInExile {
                copy, card, player, ..
            } => {
                self.info.insert(
                    *copy,
                    Info {
                        name: format!("{} (copy)", self.catalog.get(*card).name),
                        card: Some(*card),
                        face: 0,
                        owner: Some(*player),
                        creature: false,
                    },
                );
            }
            Event::Prepared {
                spell,
                card,
                player,
                ..
            } => {
                self.info.insert(
                    *spell,
                    Info {
                        name: format!("{} (prepare spell)", self.catalog.get(*card).name),
                        card: Some(*card),
                        face: 0,
                        owner: Some(*player),
                        creature: false,
                    },
                );
            }
            Event::TokenCreated {
                object,
                card,
                controller,
            } => {
                let def = self.catalog.get(*card);
                self.info.insert(
                    *object,
                    Info {
                        name: format!("{} token ({})", def.name, p(*controller)),
                        card: Some(*card),
                        face: 0,
                        owner: Some(*controller),
                        creature: def.card_types.contains(&card_model::CardType::Creature),
                    },
                );
            }
            _ => {}
        }
    }

    /// First ~40 characters of an ability's rules text.
    fn tag(&self, id: card_model::AbilityId) -> String {
        let def = self.catalog.get(id.card);
        let text = describe::ability_text(def, self.catalog.ability(id));
        let text: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if text.chars().count() > 40 {
            let cut: String = text.chars().take(40).collect();
            format!("{}...", cut.trim_end())
        } else {
            text
        }
    }

    fn flush_adds(&mut self, out: &mut Vec<String>) {
        if self.adds.is_empty() {
            return;
        }
        let syms: String = std::mem::take(&mut self.adds)
            .into_iter()
            .map(|(m, n)| {
                if n <= 8 {
                    m.symbol().repeat(n as usize)
                } else {
                    format!("{n}×{}", m.symbol())
                }
            })
            .collect();
        let who = self.adds_player.take().map_or(String::new(), p);
        let l = match self.adds_src.take() {
            Some(o) => format!("  {who} taps {} for {syms}", self.short(o)),
            None => format!("  {who} adds {syms}"),
        };
        self.emit(l, out);
    }

    /// A search that took nothing from the library says so when it is over.
    fn finish_search(&mut self, out: &mut Vec<String>) {
        if let Some((who, false)) = self.searching.take() {
            let l = format!("  {} finds nothing", p(who));
            self.emit(l, out);
        }
        self.searching = None;
    }

    fn end_resolution(&mut self) {
        self.resolving = None;
    }

    fn feed(&mut self, e: &Event, out: &mut Vec<String>) {
        self.track_names(e);
        // What the seat gets to see is no news by itself (and must not end a held-back line).
        if let Event::Identified { .. } = e {
            return;
        }
        if !matches!(
            e,
            Event::ManaAdded { .. } | Event::ManaBundleAdded { .. } | Event::ManaCarries { .. }
        ) {
            self.flush_adds(out);
            self.adds_open = false;
        }
        if matches!(
            e,
            Event::Shuffled { .. }
                | Event::Resolved { .. }
                | Event::PriorityPassed { .. }
                | Event::StepBegan { .. }
                | Event::TurnBegan { .. }
                | Event::SpellCast { .. }
                | Event::AbilityActivated { .. }
        ) {
            self.finish_search(out);
        }
        if let Event::ZoneChange {
            from: Zone::Library,
            ..
        }
        | Event::MovedUnseen {
            from: Zone::Library,
            ..
        } = e
            && let Some((_, found)) = &mut self.searching
        {
            *found = true;
        }
        if let Event::PriorityPassed { .. } = e {
            // Nothing resolves while players pass (CR 117.3d).
            self.end_resolution();
            self.flush_pend(out);
            self.flush_untaps(out);
            self.flush_attack_taps(out);
            self.drain_cast(out);
            self.triggers.clear();
            self.just_announced = None;
            self.last_damage = None;
            return;
        }
        if !matches!(e, Event::Untapped { .. }) {
            self.flush_untaps(out);
        }
        if !matches!(e, Event::Tapped { .. } | Event::AttackerDeclared { .. }) {
            self.flush_attack_taps(out);
        }
        self.begin_resolution(e, out);
        if self.settle(e, out) {
            self.last_damage = None;
            self.just_announced = None;
            return;
        }
        let announced = self.just_announced.take();
        let last_damage = self.last_damage.take();
        match e {
            Event::GameStarted { seed, num_players } => out.push(format!(
                "== game start: seed {seed}, {num_players} players =="
            )),
            Event::CompanionRevealed{player,card}=>{
                self.emit(format!("{} reveals {} as their companion",p(*player),self.catalog.get(*card).name),out);
            }
            Event::CommanderSetAside{player,card,..}=>{
                self.emit(format!("{} puts {} in the command zone",p(*player),self.catalog.get(*card).name),out);
            }
            Event::CompanionToHand{player,card,..}=>{
                self.emit(format!("{} puts {} into their hand from outside the game",p(*player),self.catalog.get(*card).name),out);
            }
            Event::NameStickerPlaced {player, object, name, ..} => {
                self.emit(format!("{} adds a name sticker to {}. The new name is {}",p(*player),self.name(*object),name),out);
            }
            Event::StickerSheetsRevealed {player, sheets, selected} => {
                let names=selected.map(|i| sheets[i as usize].names.join(" "));
                self.emit(format!("{} reveals {} sticker sheets and selects {}", p(*player), sheets.len(),names.join(", ")),out);
            }
            Event::GameRestarted { starting, .. } => {
                self.emit(format!("The game restarts. {} goes first.", p(*starting)), out);
            }
            Event::StartingPlayerChosen { chooser, starting } => {
                let l = format!("{} chooses {} to go first", p(*chooser), p(*starting));
                self.emit(l, out);
            }
            Event::Shuffled { player } => {
                let l = format!("{} shuffles their library", p(*player));
                self.emit(l, out);
            }
            Event::MulliganDeclared { player, mulligan } => {
                let l = format!(
                    "{} {}",
                    p(*player),
                    if *mulligan { "mulligans" } else { "keeps" }
                );
                self.emit(l, out);
            }
            Event::TurnBegan { turn, active } => {
                self.drain_cast(out);
                self.active = Some(*active);
                self.triggers.clear();
                self.end_resolution();
                self.pending_step = None;
                self.last_heading = None;
                out.push(format!("\n--- turn {turn}: {} ---", p(*active)));
            }
            Event::StepBegan { step } => {
                self.step = Some(*step);
                self.drain_cast(out);
                self.end_resolution();
                // Headings appear only if something happens in the step (combat: any of
                // its steps), so a reader can check timing without noise.
                let in_combat = self.pending_step == Some("  -- combat --");
                self.pending_step = match step {
                    Step::Upkeep => Some("  -- upkeep --"),
                    // The draw after an upkeep with actions in it needs its own heading.
                    Step::Draw if self.last_heading == Some("  -- upkeep --") => {
                        Some("  -- draw --")
                    }
                    Step::BeginningOfCombat => Some("  -- combat --"),
                    Step::PostcombatMain => Some("  -- second main --"),
                    Step::End => Some("  -- end step --"),
                    Step::DeclareAttackers
                    | Step::DeclareBlockers
                    | Step::CombatDamage
                    | Step::EndOfCombat
                        if in_combat =>
                    {
                        Some("  -- combat --")
                    }
                    _ => None,
                };
            }
            Event::ZoneChange {
                new, from, to, old, ..
            } => {
                let _ = old;
                if *to == Zone::Stack && *from != Zone::Stack {
                    // Announcing a spell (CR 601.2a): its details follow, `SpellCast` last.
                    self.casting = Some(*from);
                } else if matches!(
                    (from, to),
                    (Zone::Library, Zone::Hand)
                        | (Zone::Hand, Zone::Graveyard)
                        | (Zone::Battlefield, Zone::Graveyard)
                        | (Zone::Hand, Zone::Battlefield)
                ) {
                    self.pend = Some(Pend::Move {
                        new: *new,
                        from: *from,
                        to: *to,
                        owner: self.owner(*new),
                    });
                } else if let Some(l) = self.zone_line(*new, *from, *to, self.owner(*new)) {
                    self.emit(l, out);
                }
                if *from == Zone::Stack {
                    self.stack.retain(|s| s != old);
                }
            }
            // A card moved that this seat may not identify (D-090): whose, from where to
            // where — not which.
            Event::MovedUnseen {
                owner,
                old,
                new,
                from,
                to,
                ..
            } => {
                let named = if *new == HIDDEN { *old } else { *new };
                if *to == Zone::Stack && *from != Zone::Stack {
                    self.casting = Some(*from);
                } else if matches!(
                    (from, to),
                    (Zone::Library, Zone::Hand)
                        | (Zone::Hand, Zone::Graveyard)
                        | (Zone::Battlefield, Zone::Graveyard)
                        | (Zone::Hand, Zone::Battlefield)
                ) {
                    self.pend = Some(Pend::Move {
                        new: named,
                        from: *from,
                        to: *to,
                        owner: Some(*owner),
                    });
                } else if let Some(l) = self.zone_line(named, *from, *to, Some(*owner)) {
                    self.emit(l, out);
                }
                if *from == Zone::Stack {
                    self.stack.retain(|s| s != old);
                }
            }
            Event::Drew { player, card } => {
                let l = if *card == HIDDEN {
                    format!("{} draws a card", p(*player))
                } else {
                    format!("{} draws {}", p(*player), self.name(*card))
                };
                self.emit(l, out);
            }
            Event::RepeatedDrawEvents { previous,repetitions }=>{
                self.emit(format!("The preceding {previous} draw events repeat {repetitions} more times."),out);
            }
            Event::DrewFromEmptyLibrary { player } => {
                let l = format!("{} tries to draw from an empty library!", p(*player));
                self.emit(l, out);
            }
            Event::PriceChosen{player,source,..}=>{
                let line=format!("{} uses the alternative cost of {} #{}",p(*player),self.name(*source),source.0);
                self.emit(line,out);
            }
            Event::ZoneCastChosen{player,source,..}=>{
                let line=format!("{} uses the casting permission of {} #{}",p(*player),self.name(*source),source.0);
                self.emit(line,out);
            }
            Event::GraveyardPlayChosen{player,source,card,kind}=>{
                let line=format!("{} uses the {kind:?} permission of {} for {} from the graveyard",p(*player),self.name(*source),self.name(*card));
                self.emit(line,out);
            }
            Event::LandPlayed { player, land } => {
                let l = format!("{} plays {}", p(*player), self.name(*land));
                self.emit(l, out);
            }
            Event::SpellCast {
                player, spell, alt, ..
            } => {
                let from = self.casting.take();
                let mut tail = match from {
                    Some(Zone::Command) => " from the command zone",
                    Some(Zone::Graveyard) => " from the graveyard",
                    Some(Zone::Exile) => " from exile",
                    Some(Zone::Library) => " from the library",
                    _ => "",
                }
                .to_string();
                // CR 118.9: how it was paid for, when not its mana cost.
                if let Some(a) = alt
                    && let card_model::AbilityDef::AlternativeCost(c) = self.catalog.ability(*a)
                {
                    tail.push_str(match &c.kind {
                        card_model::AltKind::GraveyardExile { .. }=>" from your graveyard for its alternative cost",
                        card_model::AltKind::Escape { .. } => " for its escape cost",
                        card_model::AltKind::Flashback => " for its flashback cost",
                        card_model::AltKind::CommanderReducedFlashback => " for its flashback cost with a commander reduction",
                        card_model::AltKind::Mayhem => " for its mayhem cost",
                        card_model::AltKind::Bestow{..}=>" for its bestow cost",
                        card_model::AltKind::Spectacle=>" for its spectacle cost",
                        card_model::AltKind::Mutate=>" for its mutate cost",
                        card_model::AltKind::Prowl(_)=>" for its prowl cost",
                        card_model::AltKind::Freerunning=>" for its freerunning cost",
                        card_model::AltKind::Sneak=>" for its sneak cost",
                        card_model::AltKind::Emerge(_)=>" for its emerge cost",
                        card_model::AltKind::WebSlinging=>" for its web-slinging cost",
                        card_model::AltKind::Harmonize=>" for its harmonize cost",
                        card_model::AltKind::Madness { .. } => " for its madness cost",
                        card_model::AltKind::Miracle { .. } | card_model::AltKind::ReducedMiracle { .. } => " for its miracle cost",
                        card_model::AltKind::Warp { .. } => " for its warp cost",
                        card_model::AltKind::Evoke => " for its evoke cost",
                        card_model::AltKind::Dash { .. } => " for its dash cost",
                        card_model::AltKind::Blitz { .. } | card_model::AltKind::GrantedBlitz{..} => " for its blitz cost",
                        card_model::AltKind::Impending{..}=>" for its impending cost",
                        card_model::AltKind::Overload(_) => " with overload",
                        card_model::AltKind::Cleave(_) => " for its cleave cost",
                        card_model::AltKind::WithoutManaCost(_) | card_model::AltKind::ExileChoice(card_model::ExileChoice::SpellType(_))=> " without paying its mana cost",
                        card_model::AltKind::Rather if c.cost.mana.is_none() => {
                            " without paying its mana cost"
                        }
                        card_model::AltKind::Disturb => " transformed for its disturb cost",
                        card_model::AltKind::MoreThanMeetsTheEye => " converted for its More Than Meets the Eye cost",
                        card_model::AltKind::Foretell => " for its foretell cost",
                        card_model::AltKind::Plot {..} => " without paying its mana cost (plotted)",
                        card_model::AltKind::ExileChoice(card_model::ExileChoice::LinkedSpell)=>" as one free spell from the linked cards",
                        card_model::AltKind::ExileChoice(card_model::ExileChoice::Free | card_model::ExileChoice::LinkedCard)=>" as the one free play from exile",
                        card_model::AltKind::ResolvingLife|card_model::AltKind::LibraryTopLife|card_model::AltKind::ExileChoice(card_model::ExileChoice::Life)|card_model::AltKind::LinkedExileLife=>" by paying life equal to its mana value",
                        card_model::AltKind::Rather if *a==card_model::AbilityId::AIRBEND=>" for its airbend cost",
                        card_model::AltKind::Rather | card_model::AltKind::LimitedPrice(_) | card_model::AltKind::FixedSpellPrice => " for an alternative cost",
                        card_model::AltKind::PermanentEnergyPrice => " for energy",
                    });
                }
                let l = format!("{} casts {}{tail}", p(*player), self.name(*spell));
                self.emit(l, out);
                out.append(&mut self.cast_buf);
                self.stack.push(*spell);
            }
            Event::Resolved { spell } => {
                self.stack.retain(|s| s != spell);
                if self.resolving != Some(*spell) {
                    let l = format!("  {} resolves", self.name(*spell));
                    self.emit(l, out);
                }
                // Whatever was being narrated is over (the stack may also be empty).
                self.end_resolution();
            }
            Event::AttackReselected { attacker, defender, planeswalker, battle } => {
                let to = planeswalker.or(*battle).map_or_else(|| p(*defender), |id| self.name(id));
                self.emit(format!("  {} is now attacking {to}", self.name(*attacker)), out);
            }
            Event::AttackerDeclared { attacker, defender } => {
                self.attack_taps.retain(|o| o != attacker);
                let l = format!("  {} attacks {}", self.name(*attacker), p(*defender));
                self.emit(l, out);
            }
            Event::EnteredBlocking { blocker, attacker } => {
                let l = format!("  {} enters blocking {}", self.name(*blocker), self.name(*attacker));
                self.emit(l, out);
            }
            Event::BlockerDeclared { blocker, attacker } => {
                let l = format!("  {} blocks {}", self.name(*blocker), self.name(*attacker));
                self.emit(l, out);
            }
            // CR 701.54a, d.
            Event::Tempted { player, bearer, times } => {
                let choice = bearer.map_or_else(
                    || "no creature to choose".into(),
                    |id| format!("{} is the Ring-bearer", self.name(id)),
                );
                self.emit(format!("The Ring tempts {} ({times}), {choice}", p(*player)), out);
            }
            // CR 114.2.
            Event::EmblemCreated {
                player,
                card,
                abilities,
                ..
            } => {
                let def = self.catalog.get(*card);
                let texts: Vec<String> = abilities
                    .iter()
                    .map(|&index| {
                        let id = card_model::AbilityId::granted(*card, index);
                        let t = describe::ability_text(def, self.catalog.ability(id));
                        format!("\"{}\"", t.replace("this permanent", "this emblem"))
                    })
                    .collect();
                let l = format!(
                    "{} gets an emblem ({}) with {}",
                    p(*player),
                    def.name,
                    texts.join(" and ")
                );
                self.emit(l, out);
            }
            // CR 508.4: it attacks without having "attacked".
            Event::EnteredAttacking {
                attacker,
                defender,
                planeswalker,
            } => {
                let target = match planeswalker {
                    Some(pw) => self.name(*pw),
                    None => p(*defender),
                };
                let l = format!("  {} enters attacking {}", self.name(*attacker), target);
                self.emit(l, out);
            }
            Event::PhasedOut {
                objects,
                indirectly,
            } => {
                for id in objects {
                    let l = format!("  {} phases out", self.name(*id));
                    self.emit(l, out);
                }
                for id in indirectly {
                    let l = format!("  {} phases out with it", self.name(*id));
                    self.emit(l, out);
                }
            }
            Event::PhasedIn { objects } => {
                for id in objects {
                    let l = format!("  {} phases in", self.name(*id));
                    self.emit(l, out);
                }
            }
            Event::AttacksBattle { attacker, battle, protector, entered } => {
                let how = if *entered { "enters attacking" } else { "attacks" };
                self.emit(
                    format!("  {} {how} {} protected by {}",
                        self.name(*attacker), self.name(*battle), p(*protector)),
                    out,
                );
            }
            Event::AttacksPlaneswalker {
                attacker,
                planeswalker,
            } => {
                let l = format!(
                    "    ({} attacks {})",
                    self.name(*attacker),
                    self.name(*planeswalker)
                );
                self.emit(l, out);
            }
            Event::DamageDealt {
                source,
                target,
                amount,
                combat,
            } => {
                self.last_damage = Some((*source, *amount));
                match target {
                    // Held back: a `LifeChanged` right after says the rest.
                    DamageTarget::Player(q) => {
                        self.pend = Some(Pend::Damage {
                            source: *source,
                            target: *q,
                            amount: *amount,
                            combat: *combat,
                        })
                    }
                    DamageTarget::Object(o) => {
                        let l = self.damage_line(*source, &self.name(*o), *amount, *combat, "");
                        self.emit(l, out);
                    }
                }
            }
            Event::LifeChanged {
                player,
                delta,
                life,
            } => {
                let l = if *delta >= 0 {
                    let why = match last_damage {
                        Some((s, a)) if a as i32 == *delta => {
                            format!(" from {}'s damage", self.name(s))
                        }
                        _ => String::new(),
                    };
                    format!("  {} gains {delta} ({life}){why}", p(*player))
                } else {
                    format!("  {} loses {} ({life})", p(*player), -delta)
                };
                self.emit(l, out);
            }
            Event::Discarded { player, card } => {
                self.pend = Some(Pend::Discard {
                    player: *player,
                    card: *card,
                });
            }
            Event::Cycled { player, card } => {
                let l = format!("{} cycles {}", p(*player), self.name(*card));
                self.emit(l, out);
            }
            Event::AbilityActivated {
                player,
                ability,
                source,
                ..
            } => {
                let trig = self
                    .triggers
                    .iter()
                    .position(|(s, c, _)| s == source && c == player)
                    .map(|i| self.triggers.remove(i).2);
                let from_hand = std::mem::take(&mut self.from_hand);
                let src = match trig {
                    Some(card_model::AbilityId::SPEED_TRIGGER) => "speed".into(),
                    Some(card_model::AbilityId::RADIATION) => "radiation".into(),
                    _ => self.name(*source),
                };
                let l = match trig {
                    Some(id) => {
                        let n = format!("trigger of {src} [{}]", self.tag(id));
                        self.info.insert(
                            *ability,
                            Info {
                                name: n.clone(),
                                owner: None,
                                card: None,
                                face: 0,
                                creature: false,
                            },
                        );
                        format!("{} puts {n} on the stack", p(*player))
                    }
                    None => {
                        let n = format!("ability of {src}");
                        self.info.insert(
                            *ability,
                            Info {
                                name: n.clone(),
                                owner: None,
                                card: None,
                                face: 0,
                                creature: false,
                            },
                        );
                        let from = if from_hand { " from hand" } else { "" };
                        format!("{} activates {n}{from}", p(*player))
                    }
                };
                self.stack.push(*ability);
                self.just_announced = Some(*ability);
                self.emit(l, out);
            }
            Event::ModesChosen { modes, .. } => {
                self.keep_announced(announced);
                let l = format!("  choosing mode {modes:?}");
                self.emit(l, out);
            }
            Event::XChosen { x, .. } => {
                self.keep_announced(announced);
                let l = format!("  with X = {x}");
                self.emit(l, out);
            }
            Event::PhyrexianChosen { choices, .. } => {
                self.keep_announced(announced);
                let split = choices.iter().map(phyrexian_payment).collect::<Vec<_>>().join(", ");
                self.emit(format!("  announcing {split}"), out);
            }
            Event::LifeForColorChosen { color, payments, .. } => {
                self.keep_announced(announced);
                self.emit(format!("  announcing {}", life_for_color(*color, *payments)), out);
            }
            Event::AdditionalCostChosen { cost, .. } => {
                self.keep_announced(announced);
                self.emit(format!("  additional cost: {}", card_model::describe::payment_text(cost)), out);
            }
            Event::MonocoloredHybridChosen{cost,..}=>{
                self.keep_announced(announced);
                self.emit(format!("  announcing {} for the hybrid cost",cost.to_text()),out);
            }
            Event::HybridChosen { choices, .. } => {
                self.keep_announced(announced);
                let mana: String = choices.iter().flat_map(|c| c.units()).map(|m| m.symbol()).collect();
                self.emit(format!("  announcing {mana} for the hybrid cost"), out);
            }
            Event::DivisionChosen { targets, shares, .. } => {
                self.keep_announced(announced);
                let parts: Vec<_> = targets.iter().zip(shares).map(|(t, n)| {
                    let name = match t {
                        Target::Player(q) => p(*q),
                        Target::Object(o) => self.name(*o),
                    };
                    format!("{n} to {name}")
                }).collect();
                self.emit(format!("  assigning {}", parts.join(", ")), out);
            }
            Event::TargetsChosen { targets, .. } => {
                self.keep_announced(announced);
                let ts: Vec<String> = targets
                    .iter()
                    .map(|t| match t {
                        Target::Player(q) => p(*q),
                        Target::Object(o) => self.name(*o),
                    })
                    .collect();
                let l = if ts.is_empty() {
                    "  with no targets".to_string()
                } else {
                    format!("  targeting {}", ts.join(", "))
                };
                self.emit(l, out);
            }
            Event::Fizzled { object } => {
                self.stack.retain(|s| s != object);
                if self.resolving == Some(*object) {
                    self.resolving = None;
                }
                let l = format!(
                    "  {} fizzles: all its targets are illegal",
                    self.name(*object)
                );
                self.emit(l, out);
            }
            Event::Countered { object } => {
                self.stack.retain(|s| s != object);
                let l = format!("  {} is countered", self.name(*object));
                self.emit(l, out);
            }
            Event::AbilityRemoved { ability, .. } => {
                if self.resolving == Some(*ability) {
                    self.end_resolution();
                }
                if self.stack.contains(ability) {
                    self.stack.retain(|s| s != ability);
                    let n = self.name(*ability);
                    let l = if announced == Some(*ability) {
                        // CR 603.3c-d: a trigger with no legal mode or target.
                        format!("  {n} is removed from the stack: no legal target (CR 603.3d)")
                    } else {
                        format!("  {n} ceases to exist (its controller left the game)")
                    };
                    self.emit(l, out);
                }
            }
            Event::Sacrificed { player, object } => {
                let died = std::mem::take(&mut self.sacrificed_died);
                let note = match (died, self.info.get(object).is_some_and(|i| i.creature)) {
                    (true, true) => " (it dies)",
                    (true, false) => " (it is put into the graveyard)",
                    _ => "",
                };
                let l = format!("{} sacrifices {}{note}", p(*player), self.name(*object));
                self.emit(l, out);
            }
            Event::PlayerLeftGame { player } => {
                let l = format!("{} leaves the game", p(*player));
                self.emit(l, out);
            }
            Event::TokenCreated {
                object, controller, ..
            } => {
                let l = format!("{} creates {}", p(*controller), self.name(*object));
                self.emit(l, out);
            }
            Event::AdaptPermission{object,active}=>self.emit(format!("  {} {}",self.name(*object),if *active {"can ignore counters on its next adapt this turn"}else{"uses its adapt permission"}),out),
            Event::Suspected{object}=>self.emit(format!("  {} becomes suspected",self.name(*object)),out),
            Event::BecameSaddled{object}=>self.emit(format!("  {} becomes saddled",self.name(*object)),out),
            Event::BecameRenowned {object} => self.emit(format!("  {} becomes renowned",self.name(*object)),out),
            Event::BecameMonstrous {object,amount} => self.emit(format!("  {} becomes monstrous ({amount})",self.name(*object)),out),
            Event::CaseSolved {object} => self.emit(format!("  {} becomes solved",self.name(*object)),out),
            Event::ClassLevelChanged { object, level } => {
                self.emit(format!("  {} becomes level {level}", self.name(*object)), out);
            }
            Event::CountersPut { object, kind, n } => {
                let l = format!(
                    "  {} gets {n} {} counter(s)",
                    self.name(*object),
                    counter(*kind)
                );
                self.emit(l, out);
            }
            Event::CountersRemoved { object, kind, n } => {
                let l = format!(
                    "  {n} {} counter(s) removed from {}",
                    counter(*kind),
                    self.name(*object)
                );
                self.emit(l, out);
            }
            Event::Triggered {
                source,
                controller,
                ability,
            } => {
                self.triggers.push((*source, *controller, *ability));
                let l = match *ability {
                    card_model::AbilityId::SPEED_TRIGGER => format!("  {}'s speed ability triggers",p(*controller)),
                    card_model::AbilityId::RADIATION => format!("  {}'s radiation ability triggers",p(*controller)),
                    _ => format!("  {} triggers", self.name(*source)),
                };
                self.emit(l, out);
            }
            Event::DamagePrevented { target, amount } => {
                let t = match target {
                    DamageTarget::Player(q) => p(*q),
                    DamageTarget::Object(o) => self.name(*o),
                };
                let l = format!("  {amount} damage to {t} prevented");
                self.emit(l, out);
            }
            Event::TypeWordChanged { player, object, word } => {
                self.emit(
                    format!(
                        "  {} replaces {} with {} on {}",
                        p(*player), word.from.name(), word.to.name(), self.name(*object)
                    ),
                    out,
                );
            }
            Event::TextChanged { object } => {
                let l = format!("  {} gains a different text box", self.name(*object));
                self.emit(l, out);
            }
            Event::Replaced { source } => {
                let l = format!("  ({}'s replacement effect applies)", self.name(*source));
                self.emit(l, out);
            }
            Event::Attached { aura, to } => {
                let l = format!(
                    "  {} is now attached to {}",
                    self.name(*aura),
                    self.name(*to)
                );
                self.emit(l, out);
            }
            Event::AttachedToPlayer{aura,player}=>{
                let l=format!("  {} now enchants {}",self.name(*aura),p(*player));
                self.emit(l,out);
            }
            Event::Unattached { object } => {
                let l = format!("  {} becomes unattached", self.name(*object));
                self.emit(l, out);
            }
            Event::Paired{first,second}| Event::Unpaired{first,second}=>{
                let state=if matches!(e,Event::Paired{..}) {"are paired"}else{"are no longer paired"};
                let message=format!("  {} and {} {state}",self.name(*first),self.name(*second));
                self.emit(message,out);
            }
            Event::ControlChanged { object, controller } => {
                let l = format!(
                    "  {} gains control of {}",
                    p(*controller),
                    self.name(*object)
                );
                self.emit(l, out);
            }
            Event::BlockDeclarationIllegal { player } => {
                let l = format!(
                    "  {}'s block declaration was illegal and is undone",
                    p(*player)
                );
                self.emit(l, out);
            }
            Event::TargetsChanged { object } => {
                let l = format!("  {} has new targets", self.name(*object));
                self.emit(l, out);
            }
            Event::PaidToSave {
                player,
                at_stake,
                paid,
            } => {
                let l = format!(
                    "  {} {} to keep {} from being countered",
                    p(*player),
                    if *paid { "pays" } else { "doesn't pay" },
                    self.name(*at_stake)
                );
                self.emit(l, out);
            }
            Event::CopiedOnStack {
                copy, controller, ..
            } => {
                let l = format!(
                    "  {} puts a copy of {} on the stack",
                    p(*controller),
                    self.name(*copy)
                );
                self.emit(l, out);
            }
            Event::Regenerated { object } => {
                let l = format!("  {} regenerates", self.name(*object));
                self.emit(l, out);
            }
            Event::RemovedFromCombat { object } => {
                let l = format!("  {} is removed from combat", self.name(*object));
                self.emit(l, out);
            }
            // CR 707.4–707.5: what a permanent is now a copy of.
            Event::CopyEffectEnded { object } => {
                self.emit(format!("  The temporary copy effect on {} ends", self.name(*object)), out);
            }
            Event::BecameCopy { object, card } => {
                let l = format!(
                    "  {} becomes a copy of {}",
                    self.name(*object),
                    self.catalog.get(*card).name
                );
                self.emit(l, out);
            }
            Event::FaceDown {how:card_model::FaceDown::Exiled,..} => {
                self.emit("  exile a card face down".into(),out);
            }
            Event::FaceDown {how:card_model::FaceDown::Hideaway,..} => {
                self.emit("  hideaway exiles a card face down".into(),out);
            }
            Event::FaceDown {how:card_model::FaceDown::Foretell,..} => {
                self.emit("  foretell a card face down".into(),out);
            }
            Event::FaceDown { how:card_model::FaceDown::Horror, .. } => {
                self.emit("  face down as a 2/2 Horror creature".into(),out);
            }
            Event::FaceDown { how:card_model::FaceDown::Cyberman, .. } => {
                self.emit("  face down as a 2/2 Cyberman artifact creature".into(),out);
            }
            Event::FaceDown { how:card_model::FaceDown::Turned,.. } => {
                self.emit("  turn face down as a 2/2 creature".into(),out);
            }
            Event::FaceDown { how:card_model::FaceDown::Forest,.. } => {
                self.emit("  face down as a Forest".into(),out);
            }
            Event::FaceDown { how, .. } if how.can_show_creature() => {
                self.emit(format!("  {how:?} a card face down"), out);
            }
            Event::FaceDown { how, .. } => {
                self.emit(format!("  cast face down using {how:?}"), out);
            }
            Event::CopiedInExile { original, player, .. } => {
                self.emit(format!("  {} copies {} in exile", p(*player), self.name(*original)), out);
            }
            Event::Prepared {object,spell,..} => {
                self.emit(format!("  {} prepares {}",self.name(*object),self.name(*spell)),out);
            }
            Event::Harnessed {object} => {
                self.emit(format!("  {} becomes harnessed",self.name(*object)),out);
            }
            Event::Unprepared {object} => {
                self.emit(format!("  {} becomes unprepared",self.name(*object)),out);
            }
            Event::DoorLocked {player,object,door} => {
                self.emit(format!("  {} locks the {} door of {}", p(*player), door.label(), self.name(*object)),out);
            }
            Event::SearchBanIgnored {player,source,..}=>{
                self.emit(format!("  {} ignores the search restriction from {} until end of turn",p(*player),self.name(*source)),out);
            }
            Event::DoorUnlocked {player,object,door} => {
                self.emit(format!("  {} unlocks the {} door of {}", p(*player), door.label(), self.name(*object)),out);
            }
            Event::Plotted {object} => {
                self.emit(format!("  {} becomes plotted",self.name(*object)),out);
            }
            Event::ManifestPrevented { .. } => {
                self.emit("  face-down entry prevented".into(), out);
            }
            Event::ManifestedDread { player } => {
                self.emit(format!("  {} manifests dread", p(*player)), out);
            }
            Event::MorphSacrifice { object,cost } => {
                self.emit(format!("  {} shows a morph cost of {}",self.name(*object),card_model::describe::cost_text(cost)),out);
            }
            Event::TurnUpCost { object, cost } => {
                self.emit(format!("  {} shows a turn-up cost of {}", self.name(*object), cost.to_text()), out);
            }
            Event::RevealedComponent {object,card,owner} => {
                self.emit(format!("  {} reveals {} underneath {}",p(*owner),self.catalog.get(*card).name,self.name(*object)),out);
            }
            Event::TurnedFaceUp { object } => {
                self.emit(format!("  {} turns face up", self.name(*object)), out);
            }
            Event::LinkedChoice { player,source,value } => {
                let choice = match value {
                    engine_core::objects::LinkedValue::Permanent(id) | engine_core::objects::LinkedValue::CraftMaterial(id) => self.name(*id).to_string(),
                    engine_core::objects::LinkedValue::LifeTotal(total) => format!("{total} life"),
                    engine_core::objects::LinkedValue::EquipmentIdentity { name, kind } => format!("{} ({})", name.map_or("no name", |id| &self.catalog.get(id).name), kind.name()),
                    engine_core::objects::LinkedValue::Opponent(player) | engine_core::objects::LinkedValue::Player(player) => p(*player),
                };
                let verb = if matches!(value, engine_core::objects::LinkedValue::LifeTotal(_)) { "notes" } else { "chooses" };
                self.emit(format!("  {} {verb} {choice} for {}",p(*player),self.name(*source)),out);
            }
            Event::Transformed { object, face } => {
                let side = if *face == 0 { "front" } else { "back" };
                let l = format!("  {} transforms ({side} face up)", self.name(*object));
                self.emit(l, out);
            }
            // CR 614.12a: a choice made as a permanent enters is public.
            Event::Chose {
                player,
                object,
                chosen,
            } => {
                let value = match chosen {
                    card_model::Chosen::CreatureType(t) => t.name().to_string(),
                    card_model::Chosen::Number(n)=>n.to_string(),
                    card_model::Chosen::BasicLand(kind) => kind.name().to_owned(),
                    card_model::Chosen::Player(seat) => p(PlayerId(*seat)),
                    card_model::Chosen::TwoPlayers([a,b]) => format!("{} and {}", p(PlayerId(*a)),p(PlayerId(*b))),
                    card_model::Chosen::CardName { card, .. } => self.catalog.get(*card).name.clone(),
                    card_model::Chosen::Word(choice) => choice.word().text().to_owned(),
                    card_model::Chosen::KeywordPair(pair)=>describe::keyword_pair(*pair),
                    card_model::Chosen::CardType(kind) => format!("{kind:?}").to_lowercase(),
                    card_model::Chosen::NontraditionalType(kind) => format!("{kind:?}").to_lowercase(),
                    card_model::Chosen::Color(c) => format!("{c:?}").to_lowercase(),
                };
                let l = format!(
                    "  {} chooses {value} for {}",
                    p(*player),
                    self.name(*object)
                );
                self.emit(l, out);
            }
            Event::InstructionChosen {
                player,
                object,
                text,
                ..
            } => {
                let l = format!(
                    "  {} chooses for {}: {text}",
                    p(*player),
                    self.name(*object)
                );
                self.emit(l, out);
            }
            Event::Tapped { object, cause } => {
                if *cause == engine_core::events::TapCause::Attack {
                    self.attack_taps.push(*object);
                } else {
                    self.pend = Some(Pend::Tap(*object));
                }
            }
            Event::Untapped { object, cause } => {
                if *cause == engine_core::events::TapCause::UntapStep {
                    self.untapped.push(*object);
                } else {
                    let l = format!("  {} untaps", self.name(*object));
                    self.emit(l, out);
                }
            }
            Event::ManaAdded { player, mana, .. } | Event::ManaBundleAdded { player, mana, .. } => {
                let amount = match e {
                    Event::ManaBundleAdded { amount, .. } => *amount,
                    _ => 1,
                };
                let src = self.tap_src.take();
                // A second mana straight after the first is the same source's.
                if src.is_some() || !self.adds_open {
                    self.flush_adds(out);
                    self.adds_src = src;
                    self.adds_player = Some(*player);
                }
                self.adds.push((*mana, amount));
                self.adds_open = true;
                let pool = self.pool.entry(*player).or_default();
                *pool = pool.saturating_add(amount);
            }
            // Which mana was spent: in the event (D-090 part 2).
            Event::ManaPaid {
                player,
                amount,
                mana,
            } => {
                let total = self.pool.remove(player).unwrap_or_default();
                let syms: String = mana.iter().map(|m| m.symbol()).collect();
                let left = total.saturating_sub(*amount);
                let l = if left > 0 {
                    self.pool.insert(*player, left);
                    format!("  (paid {amount}: {syms}; {left} left floating)")
                } else {
                    format!("  (paid {amount} from the pool: {syms})")
                };
                self.emit(l, out);
            }
            Event::ManaConverted {player,mana,amount}=>{
                self.emit(format!("{} converts {amount} unspent mana to {}.",p(*player),mana.symbol()),out);
            }
            Event::ManaEmptied { player, .. } => {
                self.pool.remove(player);
            }
            // D-110: what the mana carries is said by its ability; the spending by `ManaPaid`.
            Event::ManaCarries { .. } => {}
            Event::CarriedManaSpent {
                mana,
                amount,
                ability,
                on,
                ..
            } => {
                let l = format!(
                    "  (spends {amount} {} made by {}{})",
                    mana.symbol(),
                    self.catalog.get(ability.card).name,
                    on.map_or(String::new(), |o| format!(", on {}", self.name(o)))
                );
                self.emit(l, out);
            }
            Event::SearchedLibrary { player } => {
                self.searching = Some((*player, false));
                let l = format!("  {} searches their library", p(*player));
                self.emit(l, out);
            }
            Event::Revealed { player, cards } => {
                if let [card] = cards.as_slice() {
                    self.pend = Some(Pend::Reveal {
                        player: *player,
                        card: *card,
                    });
                } else {
                    let names: Vec<String> = cards.iter().map(|c| self.name(*c)).collect();
                    let l = format!("  {} reveals {}", p(*player), names.join(", "));
                    self.emit(l, out);
                }
            }
            Event::SearchedLibraryOf { player, owner } => {
                let l = format!("  {} searches {}'s library", p(*player), p(*owner));
                self.emit(l, out);
            }
            // The reveal is over (CR 701.20a): nothing to say.
            Event::NoLongerRevealed { .. } => {}
            Event::LookedAtLibrary { player, count } => {
                let l = format!(
                    "  {} looks at the top {count} card(s) of their library",
                    p(*player)
                );
                self.emit(l, out);
            }
            Event::ExtraPhasesGranted { phase, count, followed_by_main } => {
                let unit = match phase {
                    card_model::AddedPhase::Beginning => "beginning phase",
                    card_model::AddedPhase::Combat => "combat phase",
                    card_model::AddedPhase::LandCombat => "combat phase for land creatures",
                    card_model::AddedPhase::Main => "main phase",
                    card_model::AddedPhase::Upkeep => "upkeep step",
                    card_model::AddedPhase::End => "end step",
                };
                let plural = if *count == 1 { "" } else { "s" };
                let then = if *followed_by_main { " followed by a main phase" } else { "" };
                self.emit(format!("  {count} additional {unit}{plural}{then} after this phase"), out);
            }
            Event::BattleProtected { battle, player } => {
                self.emit(format!("  {} protects {}", p(*player), self.name(*battle)), out);
            }
            Event::CombatControlScheduled{player,controller}=>{
                self.emit(format!("  {} will control {} during their next combat phase",p(*controller),p(*player)),out);
            }
            Event::CombatControlChanged{player,controller}=>{
                self.emit(format!("  {} now makes decisions for {}",p(controller.unwrap_or(*player)),p(*player)),out);
            }
            Event::TurnControlScheduled{player,controller,extra}=>{
                let after=if *extra {" followed by an extra turn"}else{""};
                self.emit(format!("  {} will control {} during their next turn{after}",p(*controller),p(*player)),out);
            }
            Event::TurnControlBegan{player,controller}=>{
                self.emit(format!("  {} controls {} this turn",p(*controller),p(*player)),out);
            }
            Event::ExtraTurnsGranted { player, count, skip_untap, lose_at_end } => {
                let turns = if *count == 1 { "an extra turn".to_string() } else { format!("{count} extra turns") };
                let rule = if *skip_untap {
                    " (skip the untap step)"
                } else if *lose_at_end {
                    " (lose at the beginning of its end step)"
                } else {
                    ""
                };
                self.emit(format!("  {} gets {turns} after this one{rule}", p(*player)), out);
            }
            Event::DieChosen { player, position, result } => {
                self.emit(format!("  {} chooses die {position} (result {result})", p(*player)), out);
            }
            Event::DieIgnored { player, position, face } => {
                self.emit(format!("  {} ignores die {position} (rolled {face})", p(*player)), out);
            }
            Event::DiceRolled { player, sides, natural, modifier } => {
                let faces = natural.iter().map(|n| {
                    if *modifier == 0 {
                        n.to_string()
                    } else {
                        let operator=if *modifier<0 {"-"}else{"+"};
                        format!("{n} {operator} {} = {}", modifier.unsigned_abs(), engine_core::events::die_result(*n,*modifier))
                    }
                }).collect::<Vec<_>>().join(", ");
                let count = natural.len();
                self.emit(format!("  {} rolls {count}d{sides} ({faces})", p(*player)), out);
            }
            Event::RandomPermanentChosen { player, nominees, selected } => {
                let names=nominees.iter().map(|&id|format!("{} (#{})",self.name(id),id.0)).collect::<Vec<_>>().join(", ");
                let result=selected.map_or_else(|| "None can be destroyed".to_string(),|id|format!("{} (#{}) is chosen at random",self.name(id),id.0));
                self.emit(format!("  {} chooses {names}. {result}",p(*player)),out);
            }
            Event::FriendsAndFoes {player,friends,foes}=>{
                let list=|players:&[PlayerId]|if players.is_empty(){"nobody".to_string()}else{players.iter().copied().map(p).collect::<Vec<_>>().join(", ")};
                self.emit(format!("  {} chooses {} as friends and {} as foes",p(*player),list(friends),list(foes)),out);
            }
            Event::CoinFlipped { player, heads, called_heads } => {
                let face = |h| if h { "heads" } else { "tails" };
                let result = match called_heads {
                    Some(called) => format!(
                        "calls {} and flips {} ({})",
                        face(*called),
                        face(*heads),
                        if called == heads { "win" } else { "loss" }
                    ),
                    None => format!("flips {}", face(*heads)),
                };
                self.emit(format!("  {} {result}", p(*player)), out);
            }
            Event::Discovered { player, amount } => {
                self.emit(format!("  {} discovers {amount}", p(*player)), out);
            }
            Event::Investigated { player, .. } => {
                self.emit(format!("  {} investigates", p(*player)), out);
            }
            Event::Scried {
                player,
                count,
                bottom,
            } => {
                let l = format!("  {} scries {count} ({bottom} to the bottom)", p(*player));
                self.emit(l, out);
            }
            Event::Surveilled {
                player,
                count,
                graveyard,
            } => {
                let l = format!(
                    "  {} surveils {count} ({graveyard} to the graveyard)",
                    p(*player)
                );
                self.emit(l, out);
            }
            Event::GraveyardOrdered{player,cards}=>{
                let names:Vec<_>=cards.iter().map(|id|self.name(*id)).collect();
                self.emit(format!("  {} orders their graveyard from bottom to top ({})",p(*player),names.join(", ")),out);
            }
            Event::LibraryArranged {
                player,
                top,
                bottom,
            } => {
                let l = format!(
                    "  {} puts {top} card(s) on top and {bottom} on the bottom of their library",
                    p(*player)
                );
                self.emit(l, out);
            }
            // Named only to the player who looked (the seat's stream hides them).
            Event::Foraged { player } => self.emit(format!("  {} forages",p(*player)),out),
            Event::RandomHandLook{player,owner,card}=>{
                let name=card.map_or("a random card",|id|self.catalog.get(id).name.as_str());
                self.emit(format!("  {} looks at {name} in {}'s hand",p(*player),p(*owner)),out);
            }
            Event::LookedAt { player, cards } => {
                let l = if cards.iter().all(|c| *c == HIDDEN) {
                    format!("  {} looks at {} card(s)", p(*player), cards.len())
                } else {
                    let names: Vec<String> = cards.iter().map(|c| self.name(*c)).collect();
                    format!("  {} looks at {}", p(*player), names.join(", "))
                };
                self.emit(l, out);
            }
            Event::TimeOfDayChanged { now, .. } => {
                self.emit(format!("  It becomes {}", if *now == engine_core::turn::TimeOfDay::Day {"day"}else{"night"}),out);
            }
            Event::GotEnduringStory { player } => {
                self.emit(format!("  {} gets an enduring story", p(*player)), out);
            }
            Event::GotCitysBlessing { player } => {
                self.emit(format!("  {} gets the city's blessing", p(*player)), out);
            }
            Event::SpeedIncreased{player,speed}=>self.emit(format!("  {} reaches speed {speed}",p(*player)),out),
            Event::TookInitiative{player}=>self.emit(format!("  {} takes the initiative",p(*player)),out),
            Event::EnteredDungeonRoom{player,room,..}=>self.emit(format!("  {} enters {} in {}",p(*player),room.name(),room.dungeon().name()),out),
            Event::EnteredUndercityRoom{player,room,..}=>self.emit(format!("  {} enters {}",p(*player),room.name()),out),
            Event::CompletedDungeon{player,..}=>self.emit(format!("  {} completes a dungeon",p(*player)),out),
            Event::BecameMonarch { player } => {
                self.emit(format!("  {} becomes the monarch", p(*player)), out);
            }
            Event::PlayerLost { player, reason } => {
                let l = format!("{} LOSES ({reason:?})", p(*player));
                self.emit(l, out);
            }
            Event::GameOver { winner } => {
                self.flush_pend(out);
                out.push(match winner {
                    Some(w) => format!("== game over: {} wins ==", p(*w)),
                    None => "== game over: draw ==".into(),
                });
            }
            Event::ObjectLeftGame { object } => {
                self.stack.retain(|s| s != object);
            }
            Event::EffectEndsAt{controller,until,..}=>{
                let line=match until {
                    card_model::EffectBoundary::YourNextTurn=>format!("  Lasts until {}'s next turn",p(*controller)),
                    card_model::EffectBoundary::EndOfCombat=>"  Lasts until end of combat".to_string(),
                    card_model::EffectBoundary::EndOfYourNextTurn=>format!("  Lasts until the end of {}'s next turn",p(*controller)),
                    card_model::EffectBoundary::WhileYouControlSource=>format!("  Lasts for as long as {} controls the source",p(*controller)),
                    card_model::EffectBoundary::WhileSourceOnBattlefield=>"  Lasts for as long as the source remains on the battlefield".to_string(),
                    card_model::EffectBoundary::WhileCounter(_)=>format!("  Lasts {}",until.text()),
                };
                self.emit(line,out);
            }
            // What the effect does, to what, for how long: all in the event (D-090 part 2).
            Event::ContinuousEffectBegan {
                effects,
                affected,
                abilities,
                about,
                until_end_of_turn,
                ..
            } => {
                let turn = if *until_end_of_turn {
                    " until end of turn"
                } else {
                    ""
                };
                if !effects.is_empty() {
                    let names: Vec<String> = affected.iter().map(|o| self.short(*o)).collect();
                    let what = describe::continuous_text(effects, names.len() != 1);
                    let who = if names.is_empty() {
                        "nothing".to_string()
                    } else {
                        names.join(", ")
                    };
                    let l = format!("  {who} {what}{turn}");
                    self.emit(l, out);
                }
                for a in abilities {
                    let def = self.catalog.get(a.card);
                    let text = describe::ability_text(def, self.catalog.ability(*a));
                    let text = match about {
                        Some(o) => text
                            .replace("That permanent", &self.short(*o))
                            .replace("that permanent", &self.short(*o)),
                        None => text,
                    };
                    let l = format!("  {}{turn}", text.trim_end_matches('.'));
                    self.emit(l, out);
                }
            }
            // CR 608.2 (said once it shows it didn't fizzle).
            Event::ResolutionBegan { object } => {
                self.resolving = Some(*object);
                self.announce = Some(*object);
            }
            Event::Connived { player, object, count } => {
                self.emit(format!("  {} connives {count} for {}", self.short(*object), p(*player)), out);
            }
            Event::Explored { player, object, land } => {
                let result = match land {
                    Some(true) => "a land card",
                    Some(false) => "a nonland card",
                    None => "no card revealed",
                };
                self.emit(format!("  {} explores for {} ({result})", self.short(*object), p(*player)), out);
            }
            Event::Amassed { player, subtype, count, army } => {
                let who = army.map_or_else(|| "no Army".to_string(), |id| self.short(id));
                let action = describe::amass_words(*subtype, *count);
                self.emit(format!("  {} amasses {action} ({who})", p(*player)), out);
            }
            Event::NumbersRevealed{choices,..} if choices.len()==1=>{
                let (player,n)=choices[0];
                self.emit(format!("  {} chooses {n}",p(player)),out);
            }
            Event::NumbersRevealed{choices,..}=>{
                let numbers=choices.iter().map(|&(player,n)|format!("{} chose {n}",p(player))).collect::<Vec<_>>().join(", ");
                self.emit(format!("  Players reveal their numbers. {numbers}"),out);
            }
            Event::CardNameChosen{player,name,..}=>self.emit(format!("  {} chooses the name {name}",p(*player)),out),
            Event::MayChosen { player, yes, .. } => {
                if !*yes {
                    let l = format!("  {} chooses not to", p(*player));
                    self.emit(l, out);
                }
            }
            Event::UnlessPaid { player, paid, .. } => {
                let l = if *paid {
                    format!("  {} pays", p(*player))
                } else {
                    format!("  {} doesn't pay", p(*player))
                };
                self.emit(l, out);
            }
            // CR 701.23a: what a search found — named to the searcher, counted to the rest.
            Event::SearchFound { player, cards } => {
                self.searching = None;
                let l = if cards.is_empty() {
                    format!("  {} finds nothing", p(*player))
                } else if cards.iter().all(|c| *c == HIDDEN) {
                    format!("  {} finds {} card(s)", p(*player), cards.len())
                } else {
                    let names: Vec<String> = cards.iter().map(|c| self.name(*c)).collect();
                    format!("  {} finds {}", p(*player), names.join(", "))
                };
                self.emit(l, out);
            }
            Event::TokensCapped {
                token,
                wanted,
                made,
                ..
            } => {
                let l = format!(
                    "  (only {made} of {wanted} {} tokens are made: the engine's limit)",
                    self.catalog.get(*token).name
                );
                self.emit(l, out);
            }
            // CR 508.1h.
            Event::Exerted { player, object } => {
                self.emit(format!("  {} exerts {}", p(*player), self.name(*object)), out);
            }
            Event::AttackManaCost {player,cost} => {
                self.emit(format!("  {} must pay {} to attack",p(*player),cost.to_text()),out);
            }
            Event::BlockCost { player, total } => {
                self.emit(format!("  {} must pay {{{total}}} to block", p(*player)), out);
            }
            Event::AttackCost { player, total } => {
                let l = format!("  {} pays {{{total}}} to attack", p(*player));
                self.emit(l, out);
            }
            // CR 701.15.
            Event::SpellXDoubled{spell,x}=>{
                let line=format!("  X doubles to {x} on {}",self.name(*spell));
                self.emit(line,out);
            }
            Event::Voted{player,votes}=>{
                let choices=votes.iter().map(|vote|vote.label(|id|self.name(id))).collect::<Vec<_>>().join(", ");
                self.emit(format!("  {} voted for {choices}",p(*player)),out);
            }
            Event::Mutated{object,spell,above}=>{
                let where_=if *above{"on top"}else{"underneath"};
                self.emit(format!("  {} mutates {where_} ({})",self.name(*spell),self.name(*object)),out);
            }
            Event::Melded {object,..}=>{
                let l=format!("  Meld into {}",self.name(*object));self.emit(l,out);
            }
            Event::MergedSeparated{new,to,..} | Event::MeldSeparated{new,to,..}=>{
                let l=format!("  {} also moves to {to:?}",self.name(*new));self.emit(l,out);
            }
            Event::BlockRequired { blocker,attacker,this_combat } => {
                let duration=if *this_combat {"this combat"} else {"this turn"};
                let l=format!("  {} blocks {} {duration} if able", self.name(*blocker),self.name(*attacker));
                self.emit(l,out);
            }
            Event::ClashPositionChosen { player, bottom } => {
                self.emit(format!("  {} chooses the {}", p(*player), if *bottom { "bottom" } else { "top" }), out);
            }
            Event::Clashed { player, opponent, winner } => {
                let result = winner.map_or_else(|| "no winner".into(), |id| format!("{} wins",p(id)));
                self.emit(format!("  {} clashes with {}, {}",p(*player),p(*opponent),result),out);
            }
            Event::RandomPlayerChosen { chooser, player } => {
                self.emit(format!("  {} chooses {} at random",p(*chooser),p(*player)),out);
            }
            Event::RandomDefenderChosen { object, player } => {
                let l=format!("  {} attacks {} this combat if able (chosen at random)",self.name(*object),p(*player));
                self.emit(l,out);
            }
            Event::AttackRequired { object, opponents } => {
                let who=opponents.iter().copied().map(p).collect::<Vec<_>>().join(" or ");
                let l=format!("  {} attacks {who} this turn if able",self.name(*object));
                self.emit(l,out);
            }
            Event::Goaded { object, by } => {
                let l = format!("  {} is goaded by {}", self.name(*object), p(*by));
                self.emit(l, out);
            }
            Event::GoadEnded { object, by } => {
                let l = format!("{} is no longer goaded by {}", self.name(*object), p(*by));
                self.emit(l, out);
            }
            // D-103.
            Event::MayPlay {
                player, cards, until, ..
            } => {
                let names: Vec<String> = cards.iter().map(|c| self.name(*c)).collect();
                let deadline;
                let until = match until {
                    engine_core::events::Until::NextEndStepOf(controller) => {
                        deadline = format!(" until {}'s next end step",p(*controller));
                        &deadline
                    }
                    engine_core::events::Until::EndOfTurn => " this turn",
                    engine_core::events::Until::YourNextEndStep => " until their next end step",
                    engine_core::events::Until::EndOfYourNextTurn => " until the end of their next turn",
                    engine_core::events::Until::NextLinkedExile => " until they exile another card with the same source",
                    engine_core::events::Until::WhileThere => "",
                    engine_core::events::Until::AfterThisTurn => " after this turn while it remains exiled",
                };
                let l = format!("  {} may play {}{until}", p(*player), names.join(", "));
                self.emit(l, out);
            }
            // D-103: the spell is cast by a resolving one's instructions.
            Event::CastWhileResolving { by, free, .. } => {
                let how = if *free {
                    ", without paying its mana cost"
                } else {
                    ""
                };
                let l = format!("  (cast as {} resolves{how})", self.name(*by));
                self.emit(l, out);
            }
            // D-106: a delayed triggered ability waits ("whenever … this turn").
            Event::DelayedCreated {
                controller,
                ability,
                ..
            } => {
                let l = format!("  {} gets \"{}\"", p(*controller), self.tag(*ability));
                self.emit(l, out);
            }
            // (Its end follows from its duration or its triggering.)
            Event::DelayedEnded { .. } => {}
            // CR 122.1c, d, h.
            Event::CounterInstead {
                object,
                kind,
                instead_of,
            } => {
                use engine_core::events::Instead;
                let what = match instead_of {
                    Instead::Destroyed => "being destroyed".to_string(),
                    Instead::Damage { source, amount } => {
                        format!("{amount} damage from {}", self.name(*source))
                    }
                    Instead::Untap(_) => "untapping".to_string(),
                    Instead::PutIntoGraveyard => "going to the graveyard".to_string(),
                };
                let l = format!(
                    "  {}: a {} counter instead of {what}",
                    self.name(*object),
                    counter(*kind)
                );
                self.emit(l, out);
            }
            Event::PlayerCountersPut { player, kind, n } => {
                let l = format!("  {} gets {n} {} counter(s)", p(*player), counter(*kind));
                self.emit(l, out);
            }
            Event::PlayerCountersRemoved { player, kind, n } => {
                let l = format!(
                    "  {n} {} counter(s) removed from {}",
                    counter(*kind),
                    p(*player)
                );
                self.emit(l, out);
            }
            // Deliberately silent: bookkeeping with no news for a reader.
            Event::PriorityPassed { .. }
            | Event::CeasedToExist { .. }
            | Event::DamageRemoved { .. }
            // (What a seat gets to see: names, kept by `track_names`.)
            | Event::Identified { .. } => {}
        }
    }

    /// Targets and modes chosen for an ability just put on the stack belong to it.
    fn keep_announced(&mut self, announced: Option<ObjectId>) {
        self.just_announced = announced;
    }

    /// The line for an object changing zones; `None` if the other events say it. A card the
    /// seat may not identify is [`HIDDEN`]: "a card" (CR 400.2).
    fn zone_line(
        &self,
        new: ObjectId,
        from: Zone,
        to: Zone,
        owner: Option<PlayerId>,
    ) -> Option<String> {
        let n = self.name(new);
        let zone = |z: Zone| match z {
            Zone::Library => "the library",
            Zone::Hand => "hand",
            Zone::Battlefield => "the battlefield",
            Zone::Graveyard => "the graveyard",
            Zone::Stack => "the stack",
            Zone::Exile => "exile",
            Zone::Command => "the command zone",
            Zone::PhasedOut => "phased out",
        };
        let who = owner.map_or("a player".to_string(), p);
        Some(match (from, to) {
            (_, Zone::Stack) | (Zone::Stack, Zone::Graveyard) => return None,
            (Zone::Library, Zone::Hand) | (Zone::Hand, Zone::Library) => {
                format!("  {who} puts {n} from {} into {}", zone(from), zone(to))
            }
            (Zone::Battlefield, Zone::Graveyard) => {
                if self.info.get(&new).is_some_and(|i| i.creature) {
                    format!("  {n} dies")
                } else {
                    format!("  {n} is put into the graveyard")
                }
            }
            (Zone::Stack, Zone::Battlefield) => format!("  {n} enters the battlefield"),
            (Zone::Battlefield, Zone::Exile) => format!("  {n} is exiled"),
            (Zone::Battlefield, Zone::Hand) => format!("  {n} is returned to hand"),
            (Zone::Battlefield, Zone::Library) => format!("  {n} is put into the library"),
            (_, Zone::Command) => format!("  {n} is put into the command zone"),
            (f, Zone::Battlefield) => format!("  {n} enters the battlefield from {}", zone(f)),
            (f, Zone::Graveyard) => format!("  {n} is put into the graveyard from {}", zone(f)),
            (f, Zone::Exile) => format!("  {n} is exiled from {}", zone(f)),
            (f, Zone::Hand) => format!("  {n} is returned to hand from {}", zone(f)),
            (f, Zone::Library) => format!("  {n} is put into the library from {}", zone(f)),
            // Phasing is no zone change (CR 702.26d): no event says this.
            (_, Zone::PhasedOut) => return None,
        })
    }
}

fn indent(l: &str) -> usize {
    l.len() - l.trim_start().len()
}

fn counter(k: card_model::CounterKind) -> String {
    card_model::describe::counter(k)
}

/// "P1 draws a card" -> "P1 draws 2 cards" -> "P1 draws 3 cards" ...
fn merge_count(prev: &str) -> String {
    let (who, what) = prev.split_once(" draws ").unwrap_or((prev, ""));
    let n = match what {
        "a card" => 1,
        w => w
            .split_whitespace()
            .next()
            .and_then(|n| n.parse().ok())
            .unwrap_or(1),
    };
    format!("{who} draws {} cards", n + 1)
}

fn obj(o: &ObjectView) -> String {
    let name = if o.doors.is_some() && o.name.is_empty() {
        "Room"
    } else {
        &o.name
    };
    let mut s = label(name, o.id);
    if let Some(doors) = o.doors {
        s.push_str(&format!(" ({})", doors.label()));
    }
    if let Some(player) = o.attached_player {
        s.push_str(&format!(" (enchants {})", p(player)));
    }
    if let Some(how) = o.face_down {
        s.push_str(&format!(" (face down, {how:?})"));
    }
    if let (Some(pw), Some(t)) = (o.power, o.toughness) {
        s.push_str(&format!(" {pw}/{t}"));
    }
    if let Some(n) = o.combat_damage_override {
        s.push_str(&format!(" (assigns {n} combat damage)"));
    }
    if o.damage_marked > 0 {
        s.push_str(&format!(" ({} dmg)", o.damage_marked));
    }
    if o.tapped {
        s.push_str(" [T]");
    }
    if o.harnessed {
        s.push_str(" (harnessed)");
    }
    for p in &o.exerted_by {
        s.push_str(&format!(" (exerted by P{})", p.0));
    }
    if o.summoning_sick && o.card_types.contains(&card_model::CardType::Creature) {
        s.push_str(" (sick)");
    }
    s
}

/// A compact board summary from the viewer's perspective.
pub fn board(v: &PlayerView) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "turn {} — {} active — {:?}\n",
        v.turn_number,
        p(v.active),
        v.step
    ));
    for pl in &v.players {
        let me = if v.seat == Seat::Player(pl.id) {
            " (you)"
        } else {
            ""
        };
        out.push_str(&format!(
            "  {}{me}{}{}{}: {} life, hand {}, library {}, graveyard {}\n",
            p(pl.id),
            if v.monarch == Some(pl.id) {
                " (monarch)"
            } else {
                ""
            },
            if pl.enduring_story {
                " (enduring story)"
            } else {
                ""
            },
            if pl.citys_blessing {
                " (city's blessing)"
            } else {
                ""
            },
            pl.life,
            pl.hand_size,
            pl.library_size,
            pl.graveyard.len()
        ));
        if pl.speed > 0 {
            out.push_str(&format!("    Speed {}\n", pl.speed));
        }
        for kind in &pl.next_flash {
            out.push_str(&format!(
                "    next {} spell this turn can be cast as though it had flash\n",
                kind.name()
            ));
        }
        if pl.next_cascades > 0 {
            out.push_str(&format!(
                "    next spell has cascade x{}\n",
                pl.next_cascades
            ));
        }
        for keyword in [card_model::Keyword::Convoke, card_model::Keyword::Improvise] {
            if pl.next_tap_payments.contains(&keyword) {
                out.push_str(&format!(
                    "    next spell has {}\n",
                    card_model::describe::keyword(keyword).to_lowercase()
                ));
            }
        }
        let perms: Vec<String> = v
            .battlefield
            .iter()
            .filter(|o| o.controller == pl.id)
            .map(obj)
            .collect();
        if !perms.is_empty() {
            out.push_str(&format!("    battlefield: {}\n", perms.join(", ")));
        }
        for o in v.phased_out.iter().filter(|o| o.controller == pl.id) {
            if let Some(link) = o.phased_until {
                let name = v
                    .battlefield
                    .iter()
                    .chain(&v.phased_out)
                    .find(|o| o.id == link.source)
                    .map_or("source", |o| o.name.as_str());
                let tap = if link.tap { " (returns tapped)" } else { "" };
                out.push_str(&format!(
                    "    {} phased out until {name} leaves{tap}\n",
                    o.name
                ));
            }
        }
    }
    if !v.stack.is_empty() {
        let stack: Vec<String> = v
            .stack
            .iter()
            .rev()
            .map(|s| {
                let mut line = stack_name(s);
                if let Some(defender) = s.ninjutsu_defender.or(s.sneak_defender) {
                    let kind = if s.sneak_defender.is_some() {
                        "sneak"
                    } else {
                        "ninjutsu"
                    };
                    let name = match defender {
                        DamageTarget::Player(q) => p(q),
                        DamageTarget::Object(id) => view_name(v, id),
                    };
                    line.push_str(&format!(" — {kind} against {name}"));
                }
                if !s.targets.is_empty() {
                    let mut ts: Vec<String> = s.targets.iter().map(|t| target_name(v, t)).collect();
                    for (name, &(mode, slot)) in ts.iter_mut().zip(&s.target_slots) {
                        let prefix = if s.modes.len() > 1 {
                            format!("mode {} ", usize::from(mode) + 1)
                        } else {
                            String::new()
                        };
                        *name = format!("{prefix}target {} ({name})", slot + 1);
                    }
                    line.push_str(&format!(" -> {}", ts.join(", ")));
                }
                line
            })
            .collect();
        out.push_str(&format!("  stack (top first): {}\n", stack.join(" | ")));
    }
    if let Some(controller) = v.turn_controller {
        out.push_str(&format!(
            "  {} controls {} this turn\n",
            p(controller),
            p(v.active)
        ));
        if let Some(cards) = v.players[v.active.index()].hand.as_deref() {
            let names: Vec<_> = cards.iter().map(obj).collect();
            out.push_str(&format!("  {}'s hand: {}\n", p(v.active), names.join(", ")));
        }
    }
    let hand: Vec<String> = v.hand.iter().map(obj).collect();
    out.push_str(&format!("  your hand: {}\n", hand.join(", ")));
    out
}

fn view_name(v: &PlayerView, id: ObjectId) -> String {
    if let Some(o) = v
        .hand
        .iter()
        .chain(&v.battlefield)
        .chain(v.players.iter().filter_map(|p| p.hand.as_ref()).flatten())
        .find(|o| o.id == id)
    {
        return obj(o);
    }
    if let Some(s) = v.stack.iter().find(|s| s.id == id) {
        return stack_name(s);
    }
    // Cards that aren't on the table: say where they are.
    for pl in &v.players {
        if let Some(o) = pl.graveyard.iter().find(|o| o.id == id) {
            return format!("{} (in {}'s graveyard)", o.name, p(pl.id));
        }
    }
    if let Some(o) = v.exile.iter().find(|o| o.id == id) {
        if o.face_down == Some(card_model::FaceDown::Exiled) {
            return format!("face-down card #{} (exiled)", o.id.0);
        }
        if o.face_down == Some(card_model::FaceDown::Hideaway) {
            return format!("hideaway card #{} (exiled)", o.id.0);
        }
        if o.face_down == Some(card_model::FaceDown::Foretell) {
            return format!("foretold card #{} (exiled)", o.id.0);
        }
        return format!("{} (exiled)", o.name);
    }
    if let Some(o) = v.command.iter().find(|o| o.id == id) {
        return format!("{} (command zone)", o.name);
    }
    if let Some(o) = v
        .players
        .iter()
        .filter_map(|p| p.library_top.as_ref())
        .find(|o| o.id == id)
    {
        return format!("{} (top of library)", o.name);
    }
    if let Some(o) = v.revealed.iter().find(|o| o.id == id) {
        return o.name.clone();
    }
    format!("#{}", id.0)
}

fn stack_name(s: &StackView) -> String {
    let name = label(&s.name, s.ability_of.unwrap_or(s.id));
    let mut line = match s.ability_of {
        Some(_) => format!("ability of {} ({})", name, p(s.controller)),
        None => format!("{} ({})", name, p(s.controller)),
    };
    if let Some(kind) = s.optional {
        line.push(' ');
        line.push_str(&kind.stack_label());
    }
    if !s.attackers.is_empty() {
        let group = s
            .attackers
            .iter()
            .map(|id| format!("#{}", id.0))
            .collect::<Vec<_>>()
            .join(", ");
        line.push_str(&format!(" for attackers {group}"));
    }
    for name in &s.spliced {
        line.push_str(&format!(" + {name}"));
    }
    line
}

fn target_name(v: &PlayerView, t: &Target) -> String {
    match t {
        Target::Player(q) => p(*q),
        Target::Object(id) => view_name(v, *id),
    }
}

fn life_for_color(color: card_model::Color, payments: u32) -> String {
    let symbol = ManaType::from_color(color).symbol();
    if payments == 0 {
        format!("decline the {symbol} reduction")
    } else {
        format!(
            "pay {} life to reduce the cost by up to {}",
            2 * payments,
            symbol.repeat(payments as usize)
        )
    }
}

fn phyrexian_payment(choice: &engine_core::mana::PhyrexianChoice) -> String {
    let symbol = ManaType::from_color(choice.color).symbol();
    let mana = symbol.repeat(choice.mana as usize);
    let cost = format!("{}/P}}", symbol.trim_end_matches('}'))
        .repeat((choice.mana + choice.life / 2) as usize);
    let payment = match (choice.mana, choice.life) {
        (_, 0) => mana,
        (0, life) => format!("{life} life"),
        (_, life) => format!("{mana} and {life} life"),
    };
    format!("{payment} for {cost}")
}

/// D-887. Surface an increase even for an intrinsic mana ability.
pub fn mana_activation(v: &PlayerView, source: ObjectId, label: String) -> String {
    let tax = v
        .acting_hand()
        .iter()
        .chain(&v.battlefield)
        .find(|o| o.id == source)
        .and_then(|o| o.mana_life_tax);
    match tax {
        Some(n) => format!("{label} (pay an additional {n} life)"),
        None => label,
    }
}

/// CR 508.1h, 509.1d. Show the whole price before a player commits
/// to an attack or block, including any answers already given.
pub fn planned_price(
    v: &PlayerView,
    choices: &std::collections::BTreeMap<ObjectId, OptionDesc>,
) -> Option<String> {
    let p = v.declaration_rules.as_ref()?;
    let mut generic = 0u32;
    let mut symbols = Vec::new();
    let mut previous = None;
    for (i, c) in p.rules.creatures.iter().enumerate() {
        if previous == Some(c.creature) {
            continue;
        }
        let picked = match p.answered.get(i) {
            Some(answer) => answer.and_then(|k| c.choices.get(k)),
            None => choices
                .get(&c.creature)
                .and_then(|o| c.choices.iter().find(|x| x.option == *o)),
        };
        if let Some(x) = picked {
            previous = Some(c.creature);
            generic = generic.saturating_add(x.cost);
            symbols.extend_from_slice(&x.phyrexian);
        }
    }
    (generic > 0 || !symbols.is_empty())
        .then(|| engine_core::declaration::attack_price(generic, &symbols).to_text())
}

/// D-899. Include the combined cost in a proposed declaration.
pub fn declaration_price(v: &PlayerView, o: &OptionDesc) -> String {
    for group in &v.proposed_attackers {
        if let Some(i) = group.options.iter().position(|opt| opt == o) {
            let cost = group.costs.get(i).copied().unwrap_or(0);
            let symbols = group
                .phyrexian
                .get(i)
                .map(Vec::as_slice)
                .unwrap_or_default();
            if cost > 0 || !symbols.is_empty() {
                return format!(
                    " for {}",
                    engine_core::declaration::attack_price(cost, symbols).to_text()
                );
            }
        }
    }
    let item = v.declaration_rules.as_ref().and_then(|p| {
        if let OptionDesc::Block { blocker, .. } = o
            && p.rules
                .creatures
                .iter()
                .zip(&p.answered)
                .any(|(c, a)| c.creature == *blocker && a.is_some())
        {
            return None;
        }
        p.rules
            .creatures
            .iter()
            .flat_map(|c| &c.choices)
            .find(|x| x.option == *o)
    });
    match item {
        Some(x) if x.taxed() => format!(
            " for {}",
            engine_core::declaration::attack_price(x.cost, &x.phyrexian).to_text()
        ),
        _ => String::new(),
    }
}

/// Describe one option using only what the viewer can see.
pub fn option_line(v: &PlayerView, o: &OptionDesc) -> String {
    if v.decision
        .as_ref()
        .is_some_and(|d| d.kind == engine_core::ChoiceKind::CraftMaterials)
        && let OptionDesc::Card { card } = o
    {
        let from = if v.battlefield.iter().any(|c| c.id == *card) {
            "battlefield"
        } else {
            "graveyard"
        };
        return format!("{} ({from})", view_name(v, *card));
    }
    if let Some(engine_core::ChoiceKind::DiscardOrLose { cards, life }) =
        v.decision.as_ref().map(|d| d.kind)
    {
        match o {
            OptionDesc::Accept if cards == 1 => return "Discard a card".into(),
            OptionDesc::Accept => return format!("Discard {cards} cards"),
            OptionDesc::Decline => return format!("Lose {life} life"),
            _ => {}
        }
    }
    if let Some(engine_core::ChoiceKind::PayOrLose { life, .. }) =
        v.decision.as_ref().map(|d| d.kind)
    {
        match o {
            OptionDesc::Decline => return format!("Lose {life} life"),
            OptionDesc::Card { card } => {
                let verb = if v.acting_hand().iter().any(|c| c.id == *card) {
                    "Discard"
                } else {
                    "Sacrifice"
                };
                return format!("{verb} {}", view_name(v, *card));
            }
            _ => {}
        }
    }
    match o {
        OptionDesc::Pass => "pass".into(),
        OptionDesc::PlayLand { card } => format!("play {}", view_name(v, *card)),
        OptionDesc::CastSpell { card } => format!("cast {}", view_name(v, *card)),
        OptionDesc::CastFaceDown { card, how } => {
            format!("cast {} face down for {{3}} ({how:?})", view_name(v, *card))
        }
        OptionDesc::MorphSacrifice { object, cost } => format!(
            "turn {} face up (Morph—{})",
            view_name(v, *object),
            card_model::describe::cost_text(cost)
        ),
        OptionDesc::TurnFaceUp { object, cost, kind } => format!(
            "turn {} face up for {} ({kind:?})",
            view_name(v, *object),
            cost.to_text()
        ),
        // The view names the face that is up; the option is about another one.
        OptionDesc::ExileChoiceLand { card, face, .. } => format!(
            "play {} (face {face}) as your one play from exile",
            view_name(v, *card)
        ),
        OptionDesc::PlayLandFace { card, face } => {
            format!("play {} with face {face} up", view_name(v, *card))
        }
        OptionDesc::CastFace { card, face } => {
            format!("cast {} with face {face} up", view_name(v, *card))
        }
        OptionDesc::RevealCompanion { name } => format!("reveal {name} as your companion"),
        OptionDesc::TakeCompanion { name } => format!("pay {{3}} to put {name} into your hand"),
        OptionDesc::Foretell { card } => format!("foretell {} for {{2}}", view_name(v, *card)),
        OptionDesc::IgnoreSearchBan { source, cost, .. } => format!(
            "pay {{{cost}}} to ignore the search restriction from {} until end of turn",
            view_name(v, *source)
        ),
        OptionDesc::UnlockDoor { object, door, cost } => {
            format!(
                "unlock the {} door of {} for {}",
                door.label(),
                view_name(v, *object),
                cost.to_text()
            )
        }
        OptionDesc::Plot { card, cost } => {
            format!("plot {} for {}", view_name(v, *card), cost.to_text())
        }
        OptionDesc::Suspend { card, .. } => format!("suspend {}", view_name(v, *card)),
        OptionDesc::GraveyardPlay {
            card,
            face,
            kind,
            source,
            alt,
            face_down,
            ..
        } => {
            let cost = alt.map_or_else(String::new, |a| format!(", alternative cost {}", a.index));
            let side = if face_down.is_some() {
                " face down".into()
            } else if *face == 0 {
                String::new()
            } else {
                format!(" (face {face})")
            };
            format!(
                "play {}{side} from the graveyard using {} ({kind:?}{cost})",
                view_name(v, *card),
                view_name(v, *source)
            )
        }
        OptionDesc::CastWithLifeAndDiscard { card, alt, .. } => {
            let cost = alt.map_or_else(String::new, |a| format!(", alternative cost {}", a.index));
            format!(
                "cast {} from your graveyard by paying life and discarding a card{cost}",
                view_name(v, *card)
            )
        }
        OptionDesc::CastRemovingCounters { card, alt, .. } => {
            let cost = alt.map_or_else(String::new, |a| format!(", alternative cost {}", a.index));
            format!(
                "cast {} from your graveyard by removing counters{cost}",
                view_name(v, *card)
            )
        }
        OptionDesc::CastJumpStart { card, face, alt } => {
            let cost = alt.map_or_else(String::new, |a| format!(", alternative cost {}", a.index));
            format!(
                "jump-start {} (face {face}{cost}) by discarding a card",
                view_name(v, *card)
            )
        }
        OptionDesc::CastRetrace { card, face, alt } => {
            let cost = alt.map_or_else(String::new, |a| format!(", alternative cost {}", a.index));
            format!(
                "retrace {} (face {face}{cost}) by discarding a land",
                view_name(v, *card)
            )
        }
        OptionDesc::LimitedCast {
            card,
            face,
            source,
            route,
            ..
        } => {
            use engine_core::decision::PriceRoute;
            let via = match route {
                PriceRoute::Zone { source, .. } => {
                    format!(" via {} #{}", view_name(v, *source), source.0)
                }
                PriceRoute::Normal => String::new(),
                PriceRoute::JumpStart => " with jump-start".into(),
                PriceRoute::Retrace => " with retrace".into(),
                PriceRoute::RemoveCounters { .. } => " by removing counters".into(),
                PriceRoute::LifeAndDiscard { .. } => " by paying life and discarding a card".into(),
                PriceRoute::Graveyard { source, kind, .. } => {
                    format!(" via {} #{} ({kind:?})", view_name(v, *source), source.0)
                }
            };
            format!(
                "cast {} (face {face}){via} using the price from {} #{}",
                view_name(v, *card),
                view_name(v, *source),
                source.0
            )
        }
        OptionDesc::ZoneCast {
            source,
            card,
            face,
            alt,
            face_down,
            ..
        } => {
            let how = if face_down.is_some() {
                " face down".into()
            } else if let Some(id) = alt {
                format!(" for alternative cost {}", id.index)
            } else {
                String::new()
            };
            format!(
                "cast {} (face {face}){how} using {} #{}",
                view_name(v, *card),
                view_name(v, *source),
                source.0
            )
        }
        OptionDesc::CastWith {
            card,
            face,
            ability,
        } if *ability == card_model::AbilityId::GRANTED_FORETELL => format!(
            "cast {} (face {face}) for its mana cost reduced by {{2}} with foretell",
            view_name(v, *card)
        ),
        OptionDesc::CastWith {
            card,
            face,
            ability,
        } if *ability == card_model::AbilityId::PLOTTED => format!(
            "cast plotted {} (face {face}) without paying its mana cost",
            view_name(v, *card)
        ),
        OptionDesc::CastWith {
            card,
            face,
            ability,
        } if *ability == card_model::AbilityId::AIRBEND => format!(
            "cast {} (face {face}) for {{2}} with airbend",
            view_name(v, *card)
        ),
        OptionDesc::CastWith {
            card,
            face,
            ability,
        } => format!(
            "cast {} (face {face}) for its alternative cost (ability {}{})",
            view_name(v, *card),
            ability.index,
            ability
                .gained_from
                .and_then(|id| v.battlefield.iter().find(|o| o.id.0 == id))
                .map(|o| format!(" from {} #{}", obj(o), o.id.0))
                .unwrap_or_default()
        ),
        OptionDesc::PayCost { cost } => card_model::describe::payment_text(cost),
        OptionDesc::DieResult { position, result } => format!("Die {position} (result {result})"),
        OptionDesc::IgnoreDie { position, face } => {
            format!("Ignore die {position} (rolled {face})")
        }
        OptionDesc::Heads => "Heads".into(),
        OptionDesc::Tails => "Tails".into(),
        OptionDesc::UseManaPool => "Pay with mana".into(),
        OptionDesc::KeepMana => "Leave in pool".into(),
        OptionDesc::PayBlackWithLife { symbols } => format!(
            "Pay {} life for {}",
            symbols * 2,
            "{B}".repeat(*symbols as usize)
        ),
        OptionDesc::FinishWithDelve => "finish paying with delve".into(),
        OptionDesc::Waterbend { source } => {
            format!("tap {} to waterbend {{1}}", view_name(v, *source))
        }
        OptionDesc::TapForGeneric { source, convoke } => {
            let method = if *convoke { "convoke" } else { "improvise" };
            format!("tap {} to {method} for {{1}}", view_name(v, *source))
        }
        OptionDesc::DamageDealer { label, .. } => label.clone(),
        OptionDesc::Vote { word } => word.label().into(),
        OptionDesc::CopyCandidate { object, name } => format!("{name} (#{})", object.0),
        OptionDesc::Conniver { creature, name } => format!("{name} (#{})", creature.0),
        OptionDesc::Harmonize {
            creature: Some(id),
            reduction,
        } => format!(
            "tap {} to reduce the harmonize cost by {{{reduction}}}",
            view_name(v, *id)
        ),
        OptionDesc::Harmonize { creature: None, .. } => "pay without tapping a creature".into(),
        OptionDesc::TapToPay { source, mana } => match mana {
            Some(m) => format!("tap {} to pay {m:?}", view_name(v, *source)),
            None => format!("tap {} to pay {{1}}", view_name(v, *source)),
        },
        OptionDesc::ExileForMana { source, mana, .. } => mana_activation(
            v,
            *source,
            format!(
                "exile {} from hand for {}",
                view_name(v, *source),
                mana.symbol()
            ),
        ),
        OptionDesc::TapForMana {
            source,
            mana,
            ability,
        } => mana_activation(
            v,
            *source,
            match ability {
                None => format!("tap {} for {mana:?}", view_name(v, *source)),
                Some(a) => format!(
                    "use {} for {mana:?} ({}ability {})",
                    view_name(v, *source),
                    if a.granted { "granted " } else { "" },
                    a.index
                ),
            },
        ),
        OptionDesc::FaceDownPile { count } => format!(
            "Face-down pile ({} {})",
            count,
            if *count == 1 { "card" } else { "cards" }
        ),
        OptionDesc::Pile { cards } => {
            if cards.is_empty() {
                "Empty pile".into()
            } else {
                cards
                    .iter()
                    .map(|&card| view_name(v, card))
                    .collect::<Vec<_>>()
                    .join(", ")
            }
        }
        OptionDesc::Player { player } => p(*player),
        OptionDesc::Keep => "keep".into(),
        OptionDesc::Mulligan => "mulligan".into(),
        OptionDesc::LibraryCard { card, to, reveal } => {
            use card_model::CardDest;
            let name = view_name(v, *card);
            match to {
                CardDest::Hand if *reveal => format!("Reveal {name} and put it into your hand"),
                CardDest::Hand => format!("Put {name} into your hand"),
                CardDest::Battlefield { tapped: true } => {
                    format!("Put {name} onto the battlefield tapped")
                }
                CardDest::Graveyard => format!("Put {name} into your graveyard"),
                CardDest::Stay => format!("Leave {name} on top"),
                _ => format!("{name} to {to:?}"),
            }
        }
        OptionDesc::Card { card }
            if v.decision.as_ref().is_some_and(|d| {
                matches!(
                    d.kind,
                    engine_core::ChoiceKind::OrderStackCopies
                        | engine_core::ChoiceKind::PayForStack { .. }
                )
            }) && v
                .stack
                .iter()
                .any(|s| s.id == *card && s.ability_of.is_some()) =>
        {
            format!("{} (stack #{})", view_name(v, *card), card.0)
        }
        OptionDesc::Card { card } => view_name(v, *card),
        OptionDesc::RevealLibraryTop => "the top card of your library".into(),
        OptionDesc::Attack { attacker, defender } => {
            format!(
                "attack {} with {}{}",
                p(*defender),
                view_name(v, *attacker),
                declaration_price(v, o)
            )
        }
        OptionDesc::AttackBattle {
            attacker,
            battle: planeswalker,
        }
        | OptionDesc::AttackPlaneswalker {
            attacker,
            planeswalker,
        } => format!(
            "attack {} with {}{}",
            view_name(v, *planeswalker),
            view_name(v, *attacker),
            declaration_price(v, o)
        ),
        OptionDesc::Block { blocker, attacker } => {
            format!(
                "block {} with {}{}",
                view_name(v, *attacker),
                view_name(v, *blocker),
                declaration_price(v, o)
            )
        }
        OptionDesc::DamageRecipient { object } => view_name(v, *object),
        OptionDesc::EnergyAlternative { source, ability } => format!(
            "reconfigure {} by paying energy (ability {})",
            view_name(v, *source),
            ability.index
        ),
        OptionDesc::TapAlternative { source, ability } => format!(
            "activate {} for the alternative cost (ability {})",
            view_name(v, *source),
            ability.index
        ),
        OptionDesc::EquipAlternative { source, ability } => format!(
            "equip {} for the alternative cost (ability {})",
            view_name(v, *source),
            ability.index
        ),
        OptionDesc::EquipForZero { source, ability } => format!(
            "equip {} for {{0}} (ability {})",
            view_name(v, *source),
            ability.index
        ),
        OptionDesc::ActivateAbility { source, ability } => {
            format!(
                "activate {} ({}ability {}{})",
                view_name(v, *source),
                if ability.granted { "granted " } else { "" },
                ability.index,
                ability
                    .gained_from
                    .and_then(|id| v.battlefield.iter().find(|o| o.id.0 == id))
                    .map(|o| format!(" from {} #{}", obj(o), o.id.0))
                    .unwrap_or_default()
            )
        }
        OptionDesc::Spree { modes, price } => format!("modes {modes:?} + {}", price.to_text()),
        OptionDesc::Escalate { modes, action } => format!(
            "modes {modes:?} — {}",
            action.description(modes.len().saturating_sub(1))
        ),
        OptionDesc::ModeGroup { modes } if modes.is_empty() => "choose no modes".into(),
        OptionDesc::ModeGroup { modes } => format!("modes {modes:?}"),
        OptionDesc::Mode { index } => format!("mode {index}"),
        OptionDesc::AnnounceX { value } => format!("X = {value}"),
        OptionDesc::RedirectSlot { slot, target } => {
            format!("change target {} ({})", slot + 1, target_name(v, target))
        }
        OptionDesc::Target { target } => format!("target {}", target_name(v, target)),
        OptionDesc::Mana { mana } => mana.symbol().into(),
        OptionDesc::MonocoloredHybrid { cost } => cost.to_text(),
        OptionDesc::HybridMana { choice } => choice.units().map(|m| m.symbol()).collect(),
        OptionDesc::LifeForColor { color, payments } => life_for_color(*color, *payments),
        OptionDesc::PhyrexianMana { choice } => phyrexian_payment(choice),
        OptionDesc::PoolMana {
            mana,
            ability,
            restricted,
            source,
            persistent,
            origin,
        } => {
            let from = match (origin.artifact, origin.creature, origin.treasure) {
                (true, true, true) => " from an artifact creature Treasure",
                (true, false, true) => " from an artifact Treasure",
                (true, true, false) => " from an artifact creature",
                (true, false, false) => " from an artifact",
                (false, true, true) => " from a creature Treasure",
                (false, false, true) => " from a Treasure",
                (false, true, false) => " from a creature",
                (false, false, false) => "",
            };
            let from = match (origin.snow, from) {
                (true, "") => " from a snow source".to_string(),
                (true, other) => format!("{other} (snow)"),
                (false, other) => other.to_string(),
            };
            let from = origin.source.map_or_else(
                || from.to_string(),
                |id| {
                    // A departed permanent keeps its old public ID.
                    // Never look for the card in its new zone.
                    let producer = match v.battlefield.iter().find(|o| o.id == id) {
                        Some(o) if !o.name.is_empty() => format!("{} #{}", obj(o), id.0),
                        _ => format!("#{}", id.0),
                    };
                    format!("{from} produced by {producer}")
                },
            );
            match ability {
                None => format!("{}{from} (plain)", mana.symbol()),
                Some(a) => format!(
                    "{}{from} carrying ability {}{}{}{}",
                    mana.symbol(),
                    a.index,
                    source.map_or(String::new(), |s| format!(" of {}", view_name(v, s))),
                    if *restricted { " (restricted)" } else { "" },
                    if *persistent {
                        " (kept until end of turn)"
                    } else {
                        ""
                    }
                ),
            }
        }
        OptionDesc::Dredge { card, n } => format!(
            "dredge {n} — mill {n} and return {} to hand instead of drawing",
            view_name(v, *card)
        ),
        OptionDesc::Instruction { text, .. } => text.clone(),
        OptionDesc::SearchZone { zone } => format!("{zone:?}"),
        OptionDesc::MoveTo { zone } => format!("{zone:?}"),
        OptionDesc::Replacement {
            source, ability, ..
        } => {
            format!(
                "apply {}'s replacement effect ({})",
                view_name(v, *source),
                ability.index
            )
        }
        OptionDesc::Shield { id } => match v.shields.iter().find(|s| s.id == *id) {
            Some(s) if s.reflection.is_some() => format!(
                "prevent the next damage from {} to {}",
                view_name(v, s.reflection.as_ref().unwrap().chosen),
                target_name(v, &s.target)
            ),
            Some(s) if !s.regenerate => format!(
                "shield #{id} on {} ({} remaining)",
                target_name(v, &s.target),
                s.remaining
            ),
            _ => format!("shield #{id}"),
        },
        OptionDesc::DamageSource {
            source,
            amount,
            replacement,
        } => {
            let hit = format!("{amount} damage from {}", view_name(v, *source));
            match replacement {
                Some(o) => format!("{} on {hit}", option_line(v, o)),
                None => hit,
            }
        }
        OptionDesc::CounterMove { from, to, kind } => {
            let origin = view_name(v, *from);
            let kind = counter(*kind);
            match to {
                Some(id) => format!(
                    "move {kind} counters from {origin} to {}",
                    view_name(v, *id)
                ),
                None => format!("leave {kind} counters on {origin}"),
            }
        }
        OptionDesc::AdjustCounter { object, kind, add } => {
            let name = view_name(v, *object);
            let kind = counter(*kind);
            if *add {
                format!("put another {kind} counter on {name}")
            } else {
                format!("remove one {kind} counter from {name}")
            }
        }
        OptionDesc::ExistingCounter { target, kind } => {
            format!("{} counter on {}", counter(*kind), target_name(v, target))
        }
        OptionDesc::UnusedShare => "leave undistributed".into(),
        OptionDesc::CounterShare { from, kind } => match kind {
            Some(k) => format!(
                "remove {} counters from {}",
                counter(*k),
                target_name(v, from)
            ),
            None => "leave unused".into(),
        },
        OptionDesc::ResolveAdventure { spell } => format!(
            "exile {} on an Adventure and allow later play",
            view_name(v, *spell)
        ),
        OptionDesc::ResolveOmen { spell } => {
            format!("shuffle {} into its owner's library", view_name(v, *spell))
        }
        OptionDesc::EntryBothCounters { object } => format!(
            "put an additional +1/+1 counter and loyalty counter on {} as it enters",
            view_name(v, *object)
        ),
        OptionDesc::EntryCounter { object, kind } => format!(
            "put an additional {} counter on {} as it enters",
            counter(*kind),
            view_name(v, *object)
        ),
        OptionDesc::CounterRule { object, kind } => {
            format!(
                "the {} counters on {}",
                counter(*kind),
                view_name(v, *object)
            )
        }
        OptionDesc::Lasting { id, index } => format!("lasting effect #{id} (part {index})"),
        OptionDesc::Protection { target } => {
            format!("the protection of {}", target_name(v, target))
        }
        OptionDesc::Accept => "yes".into(),
        OptionDesc::Decline => "no".into(),
        OptionDesc::Direction { right, from } => format!(
            "{} (take from P{})",
            if *right { "Right" } else { "Left" },
            from.0
        ),
        OptionDesc::Mutate { above } => if *above {
            "put on top"
        } else {
            "put underneath"
        }
        .into(),
        OptionDesc::InitiativeTrigger { player, transfer } => format!(
            "P{} {}",
            player.0,
            if *transfer {
                "takes the initiative"
            } else {
                "ventures into Undercity"
            }
        ),
        OptionDesc::SpeedTrigger => "Increase your speed by 1".into(),
        OptionDesc::MonarchTrigger { creature: None } => "The monarch draws a card".into(),
        OptionDesc::MonarchTrigger { creature: Some(id) } => format!(
            "The controller of {} becomes the monarch",
            view_name(v, *id)
        ),
        OptionDesc::Trigger {
            source,
            ability,
            attackers,
            observed,
        } => {
            let mut text = format!(
                "{}'s triggered ability ({})",
                view_name(v, *source),
                ability.index
            );
            if !attackers.is_empty() {
                let group = attackers
                    .iter()
                    .map(|id| format!("{} #{}", view_name(v, *id), id.0))
                    .collect::<Vec<_>>()
                    .join(", ");
                text.push_str(&format!(" for {group}"));
            }
            if let Some(id) = observed {
                text.push_str(&format!(
                    " for {} on the stack #{}",
                    view_name(v, *id),
                    id.0
                ));
            }
            text
        }
        OptionDesc::CreatureType { name } => name.name().into(),
        OptionDesc::CardName { name } => name.clone(),
        OptionDesc::NameSticker { id, word } => format!(
            "Sheet {}, slot {} · {word}",
            u16::from(id.sheet) + 1,
            u16::from(id.slot) + 1
        ),
        OptionDesc::Word(choice) => choice.word().text().to_owned(),
        OptionDesc::KeywordPair(pair) => describe::keyword_pair(*pair),
        OptionDesc::RevealMiracle {
            card,
            instance,
            price,
        } => format!(
            "Reveal {} for miracle #{} ({})",
            view_name(v, *card),
            instance + 1,
            price
                .as_ref()
                .map_or_else(|| "no mana cost".into(), card_model::ManaCost::to_text)
        ),
        OptionDesc::ChosenNumber { value } => value.to_string(),
        OptionDesc::BasicLand { kind } => kind.name().to_owned(),
        OptionDesc::CardType { kind } => format!("{kind:?}"),
        OptionDesc::NontraditionalType { kind } => format!("{kind:?}"),
        OptionDesc::Color { color } => format!("{color:?}").to_lowercase(),
    }
}

/// CR 101.4a–b. No hand-card names occur in this summary.
pub fn earlier_payments(v: &PlayerView) -> Vec<String> {
    use engine_core::view::PublicPayment;
    v.public_payments
        .iter()
        .map(|(p, action)| {
            let choice = match action {
                PublicPayment::LoseLife => "lose life".to_string(),
                PublicPayment::Discard => "discard a card".to_string(),
                PublicPayment::DiscardMany(n) => format!("discard {n} cards"),
                PublicPayment::Sacrifice(id) => {
                    format!("sacrifice {} #{}", view_name(v, *id), id.0)
                }
            };
            format!("P{} chose to {choice}", p.0)
        })
        .collect()
}

pub fn decision_prompt(v: &PlayerView, d: &PendingDecision) -> String {
    use engine_core::Primitive;
    let mut out = match d.kind {
        engine_core::ChoiceKind::ExileAgain { total, limit } => format!(
            "Exile the top card of your library? Total mana value {total}. Free casting requires {limit} or less."
        ),
        engine_core::ChoiceKind::PayToLookAgain => {
            "Pay life to put these cards on the bottom and look again?".into()
        }
        engine_core::ChoiceKind::OpeningHand => "Reveal a card or begin with one on the battlefield?".into(),
        engine_core::ChoiceKind::DiscardOnTop => {
            "Put this discarded card on top of your library?".into()
        }
        engine_core::ChoiceKind::ChooseCompanion => "Reveal your companion or decline".into(),
        engine_core::ChoiceKind::CraftMaterials => {
            "Exile craft materials you control or from your graveyard".into()
        }
        engine_core::ChoiceKind::OpeningExile => "Exile one card from your remaining hand".into(),
        engine_core::ChoiceKind::PairCreature { source } => {
            format!("Choose a creature to pair with {}", view_name(v, source))
        }
        engine_core::ChoiceKind::ChooseCounter => "Choose a counter".into(),
        engine_core::ChoiceKind::AdjustCounter => "Add or remove a counter".into(),
        engine_core::ChoiceKind::ChooseNameSticker{..} => "Choose a name sticker or decline".into(),
        engine_core::ChoiceKind::ChooseStickerPosition{..} => "Choose the new name".into(),
        engine_core::ChoiceKind::ChooseStickerComponent{..} => "Choose the component that keeps all name stickers".into(),
        engine_core::ChoiceKind::OrderMeld { zone, .. } => {
            if zone == engine_core::zones::Zone::Exile {
                "Order the components in exile, earliest first".into()
            } else {
                "Order the components, bottom first".into()
            }
        }
        engine_core::ChoiceKind::ChooseDestination { object } => {
            format!("Choose where to put {}", view_name(v, object))
        }
        engine_core::ChoiceKind::ChooseFighter { other } => {
            format!("Choose a creature to fight {}", view_name(v, other))
        }
        engine_core::ChoiceKind::PayLifeForTokens { paid } => {
            format!("You have paid {paid} life for tokens. Choose how much more to pay, or zero to pass this round.")
        }
        engine_core::ChoiceKind::JoinForces { paid } => {
            format!("Join forces. Pay any amount of mana ({paid} paid so far)")
        }
        engine_core::ChoiceKind::ChooseSweepNumber(_) => "Choose a number".into(),
        engine_core::ChoiceKind::ChooseFriends => "Choose any players as friends. The others are foes.".into(),
        engine_core::ChoiceKind::ChooseCoinCount => "How many coins do you want to flip?".into(),
        engine_core::ChoiceKind::ChooseLore { object } => format!(
            "How many lore counters do you want to put on {} #{}?",
            view_name(v, object),
            object.0
        ),
        engine_core::ChoiceKind::SecretNumber => "Secretly choose a number".into(),
        engine_core::ChoiceKind::ChooseCopyModel => "Choose which object to copy".into(),
        engine_core::ChoiceKind::KeepUntapped => "Choose which creature stays untapped".into(),
        engine_core::ChoiceKind::ReturnControlledCreature => "Choose a creature you control to return to its owner's hand".into(),
        engine_core::ChoiceKind::DragonForColor { color } => {
            format!("Choose a Dragon for {color:?}")
        }
        engine_core::ChoiceKind::TakeFromNeighbor => {
            "Choose the direction each player gains nonland permanents from".into()
        }
        engine_core::ChoiceKind::Mutate { .. } => {
            "Where do you want to place the mutating spell?".into()
        }
        engine_core::ChoiceKind::ChooseTokensInstead => {
            "Choose what to create instead, or keep the original tokens".into()
        }
        engine_core::ChoiceKind::SurveilExtra { additional } => format!(
            "Look at {} more {} while surveilling?",
            additional,
            if additional == 1 { "card" } else { "cards" }
        ),
        engine_core::ChoiceKind::ReplaceCreatureType { object, to } => {
            let name = v
                .battlefield
                .iter()
                .find(|o| o.id == object)
                .map_or("the creature", |o| o.name.as_str());
            format!("Which creature type on {name} becomes {}?", to.name())
        }
        engine_core::ChoiceKind::AsTransformsOpponent { source } => {
            let name = v
                .battlefield
                .iter()
                .find(|o| o.id == source)
                .map_or("the permanent", |o| o.name.as_str());
            format!("Choose an opponent as {name} transforms")
        }
        engine_core::ChoiceKind::ChooseExcludedCreature => {
            "Choose an opponent's creature to exclude from the effect".into()
        }
        engine_core::ChoiceKind::CopyOtherCreatureInstead => "Choose another creature to copy instead, or decline".into(),
        engine_core::ChoiceKind::CopyEnchantedInstead => {
            "Create copies of the enchanted permanent instead?".into()
        }
        engine_core::ChoiceKind::CopyEquippedInstead => {
            "Create copies of the equipped creature instead?".into()
        }
        engine_core::ChoiceKind::ChooseLibraryTops => {
            "Choose which go on top of your library. The rest go on the bottom.".into()
        }
        engine_core::ChoiceKind::ChooseToDestroy => "Choose up to one permanent to destroy".into(),
        engine_core::ChoiceKind::ChooseOneToDestroy => "Choose one permanent to destroy".into(),
        engine_core::ChoiceKind::NominateForDestruction{opponent} => format!("Choose one permanent controlled by {} for the random destruction.",p(opponent)),
        engine_core::ChoiceKind::ProcessLinkedCreature => "Put a creature card exiled with this permanent into its owner's graveyard to pay the cost".into(),
        engine_core::ChoiceKind::ChooseToExile => "Choose up to one permanent to exile".into(),
        engine_core::ChoiceKind::ChooseForCounters {
            kind: card_model::CounterKind::MinusOne,
            count,
        } if matches!(d.prim, Primitive::PickN { min: 1, .. }) => format!(
            "Blight {count} (put {count} -1/-1 counter{} on a creature you control)",
            if count == 1 { "" } else { "s" }
        ),
        engine_core::ChoiceKind::ChooseForCounters { kind, count } => {
            let recipients=match d.prim {
                Primitive::PickN{max,..} if max>1=>format!("each of up to {max} creatures"),
                _ if d.options.iter().all(|opt|matches!(opt,engine_core::OptionDesc::Card{card}
                    if v.battlefield.iter().any(|o|o.id==*card && o.controller==d.player)))=>"up to one creature you control".into(),
                _=>"up to one creature".into(),
            };
            format!("Put {count} {} counter{} on {recipients}",counter(kind),if count == 1 { "" } else { "s" })
        }
        engine_core::ChoiceKind::ChooseUntap => "Choose a permanent to untap".into(),
        engine_core::ChoiceKind::PayForStack { generic } => format!("Pay {{{generic}}} for each chosen spell or ability. The rest will be countered if possible."),
        engine_core::ChoiceKind::PayLifeToKeep { life } => format!("Pay {life} life for each chosen permanent. Sacrifice the rest."),
        engine_core::ChoiceKind::ChooseSurvivors => "Choose permanents to keep".into(),
        engine_core::ChoiceKind::KeepByPower { remaining } if remaining < 0 => format!(
            "Keep more creatures to reduce total power by at least {}",
            remaining.unsigned_abs()
        ),
        engine_core::ChoiceKind::KeepByPower { remaining } => {
            format!("Choose a creature to keep ({remaining} power left) or finish")
        }
        engine_core::ChoiceKind::ChooseTopDestination => "Choose a card and where to put it".into(),
        engine_core::ChoiceKind::ChooseGroupDestination=>"Choose where to put the selected cards".into(),
        engine_core::ChoiceKind::TakeRevealedType(kind) => {
            format!("Take up to one {} card", format!("{kind:?}").to_lowercase())
        }
        engine_core::ChoiceKind::KeepPermanent { controller, kind } => format!(
            "Choose which {} {} keeps",
            format!("{kind:?}").to_lowercase(),
            p(controller)
        ),
        engine_core::ChoiceKind::ExcludeFromCast => {
            "Choose a nonland card to exclude from casting".into()
        }
        engine_core::ChoiceKind::KeepExiled => {
            "Put this card into your hand or continue exiling?".into()
        }
        engine_core::ChoiceKind::UnattachEquipment { host: None } => {
            "Choose an equipped creature you control or decline".into()
        }
        engine_core::ChoiceKind::UnattachEquipment { host: Some(host) } => format!(
            "Choose an Equipment to unattach from {} or decline",
            view_name(v, host)
        ),
        engine_core::ChoiceKind::ChooseEquipmentHost => {
            "Choose a creature to equip or decline".into()
        }
        engine_core::ChoiceKind::ChooseEquipment { optional } => {
            if optional {
                "Choose an Equipment to attach or decline".into()
            } else {
                "Choose an Equipment to attach".into()
            }
        }
        engine_core::ChoiceKind::Behold(kind) => format!(
            "To behold {0}, choose a matching permanent you control or reveal a matching card from your hand. You may decline.",
            kind.name()
        ),
        engine_core::ChoiceKind::OfferLand => {
            "Put a land card from your hand onto the battlefield, or decline".into()
        }
        engine_core::ChoiceKind::DiscardOrSacrifice => {
            "Discard a card or sacrifice a permanent".into()
        }
        engine_core::ChoiceKind::ExileHandOrPermanent => {
            "Exile a card from your hand or a permanent you control".into()
        }
        engine_core::ChoiceKind::GiveControl { object } => {
            let mut prompt = format!(
                "Choose an opponent to gain control of {} (#{})",
                view_name(v, object),
                object.0
            );
            for &(id, player) in &v.public_transfers {
                prompt.push_str(&format!(
                    "\nP{} will gain control of {} (#{})",
                    player.0,
                    view_name(v, id),
                    id.0
                ));
            }
            prompt
        }
        engine_core::ChoiceKind::ChooseAttachmentHost { object } => format!(
            "Choose a creature to attach {} (#{}) to or decline",
            view_name(v, object),
            object.0
        ),
        engine_core::ChoiceKind::NextDamageTarget => "Choose the next target before exiling your top card".into(),
        engine_core::ChoiceKind::GiveLand { player } => {
            format!("Choose one land to enter tapped under {}'s control", p(player))
        }
        engine_core::ChoiceKind::ChoosePlayerAuras { player } => {
            format!("Choose any number of Auras to move to {}", p(player))
        }
        engine_core::ChoiceKind::ChooseAttachments { host } => format!(
            "Choose any number of attachments to move to {}",
            view_name(v, host)
        ),
        engine_core::ChoiceKind::OrderStackCopies => {
            "Order the copies on the stack (bottom copy first)".into()
        }
        engine_core::ChoiceKind::OrderCopies => {
            "Order spell copies by target (bottom copy first)".into()
        }
        engine_core::ChoiceKind::OrderAttachments => {
            "Order attachments by timestamp (earliest first)".into()
        }
        engine_core::ChoiceKind::ConniveOrder => "Choose the next creature to connive".into(),
        engine_core::ChoiceKind::SecretVote {optional} => if optional {
            "Cast an additional secret vote or decline".into()
        } else {
            "Cast your secret vote".into()
        },
        engine_core::ChoiceKind::Vote { optional } => {
            let mut lines = v
                .public_votes
                .iter()
                .map(|(player, choice)| {
                    format!(
                        "{} voted for {}",
                        p(*player),
                        choice.label(|id| view_name(v, id))
                    )
                })
                .collect::<Vec<_>>();
            lines.push(if optional {
                "Cast an additional vote or decline".into()
            } else {
                "Cast your vote".into()
            });
            lines.join(". ")
        }
        engine_core::ChoiceKind::ChooseDie => "Choose one die result".into(),
        engine_core::ChoiceKind::ContinueFlipping { wins, rewards } => {
            let noun=if wins==1 {"win"} else {"wins"};
            format!("{wins} {noun}. Flip again and risk losing all rewards? Decline to keep {} of {rewards}.",wins.min(rewards))
        }
        engine_core::ChoiceKind::DoubleStakes { next } => format!("Flip again for {next} life?"),
        engine_core::ChoiceKind::ChooseTails => {
            let mut lines=vec!["Choose which creatures keep tails. The other options keep heads.".to_string()];
            for &(id,heads) in &v.public_coin_faces {
                lines.push(format!("{} (#{}) keeps {}.", view_name(v,id), id.0, if heads { "heads" } else { "tails" }));
            }
            lines.join(" ")
        }
        engine_core::ChoiceKind::KeepCoin {
            called_heads,
            won_or_heads,
            lost_or_tails,
            remaining,
        } => {
            let mut prompt = if let Some(heads) = called_heads {
                let call = if heads { "heads" } else { "tails" };
                format!("You called {call}. Which result do you keep?")
            } else {
                "Which coin result do you keep?".to_string()
            };
            if won_or_heads + lost_or_tails + remaining > 1 {
                let (yes, no) = if called_heads.is_some() {
                    ("wins", "losses")
                } else {
                    ("heads", "tails")
                };
                prompt.push_str(&format!(
                    " ({yes} {won_or_heads}, {no} {lost_or_tails}, undecided {remaining})"
                ));
            }
            prompt
        }
        engine_core::ChoiceKind::IgnoreLowest => "Choose a die tied for lowest to ignore".into(),
        engine_core::ChoiceKind::ChooseVotedOwner { voter } => {
            format!("Choose a permanent owned by {}", p(voter))
        }
        engine_core::ChoiceKind::ChooseAttacker { creature } => {
            let name = view_name(v, creature);
            format!(
                "Should {name} #{} attack? The active player will choose the defender.",
                creature.0
            )
        }
        engine_core::ChoiceKind::AttackDestination { attacker } => {
            let group = v
                .proposed_attackers
                .iter()
                .map(|a| format!("{} #{}", view_name(v, a.creature), a.creature.0))
                .collect::<Vec<_>>()
                .join(", ");
            let mut text = format!("Attacking together — {group}.");
            if d.options.as_slice() == [OptionDesc::Decline] {
                text.push_str(" You cannot pay for this group. Request a new one.");
            } else {
                text.push_str(&format!(
                    " Choose who or what {} #{} attacks.",
                    view_name(v, attacker),
                    attacker.0
                ));
                if d.options.contains(&OptionDesc::Decline) {
                    text.push_str(" This group requires payment. You may decline the group before choosing defenders.");
                }
            }
            text
        }
        engine_core::ChoiceKind::AcceptBlockCost { generic } => {
            let blocks = v
                .proposed_blocks
                .iter()
                .map(|&(b, a)| format!("{} blocks {}", view_name(v, b), view_name(v, a)))
                .collect::<Vec<_>>()
                .join(", ");
            if d.options.contains(&OptionDesc::Accept) {
                format!("{blocks}. Pay {{{generic}}} for these blocks?")
            } else {
                format!("{blocks}. Cannot pay {{{generic}}}. Decline to request a new proposal")
            }
        }
        engine_core::ChoiceKind::DiscardOrLose { cards, life } => {
            let mut lines = earlier_payments(v);
            let n = if cards == 1 {
                "a card".to_string()
            } else {
                format!("{cards} cards")
            };
            lines.push(format!("Discard {n} or lose {life} life"));
            lines.join(". ")
        }
        engine_core::ChoiceKind::PayOrLose { life, remaining } => {
            let mut lines = earlier_payments(v);
            lines.push(format!("Lose {life} life, sacrifice a nonland permanent or discard a card ({remaining} remaining)"));
            lines.join(". ")
        }
        engine_core::ChoiceKind::PhaseOut => "Choose any number of permanents to phase out".into(),
        engine_core::ChoiceKind::Redirect { .. } => "Choose one target to change".into(),
        engine_core::ChoiceKind::MakeFaceUpPile
            if matches!(d.options.first(), Some(OptionDesc::Pile { .. })) => {
            "Choose one pile to turn face up".into()
        }
        engine_core::ChoiceKind::MakeFaceUpPile => {
            "Choose the cards to show. The rest form the face-down pile".into()
        }
        engine_core::ChoiceKind::ChoosePileForHand { recipient } => {
            format!("Choose a pile for {}'s hand", p(recipient))
        }
        engine_core::ChoiceKind::SeparatePiles => {
            "Choose cards for the first pile. The rest form the second pile".into()
        }
        engine_core::ChoiceKind::SeparatePermanents { .. } => {
            "Choose permanents for the first pile. The rest form the second pile".into()
        }
        engine_core::ChoiceKind::ChooseCounterPlacer => {
            "Choose a player to put two +1/+1 counters on a creature they control".into()
        }
        engine_core::ChoiceKind::Encode => {
            "Choose a creature to encode this card on, or decline".into()
        }
        engine_core::ChoiceKind::OpponentGainsLife { amount } => {
            format!("Choose an opponent to gain {amount} life as a casting cost.")
        }
        engine_core::ChoiceKind::ChooseCardDrawer => {
            "Choose a different player to draw a card".into()
        }
        engine_core::ChoiceKind::ChooseTokenCreator => {
            "Choose a third player to create two tokens".into()
        }
        engine_core::ChoiceKind::SeparateCreatures => {
            "Choose creatures for the first pile. The opponent will choose a pile".into()
        }
        engine_core::ChoiceKind::ChooseOpposingPile { player } => {
            format!("Choose the pile {} sacrifices", p(player))
        }
        engine_core::ChoiceKind::SacrificePile => "Choose a pile to sacrifice".into(),
        engine_core::ChoiceKind::TakePile => "Choose a pile for your hand".into(),
        engine_core::ChoiceKind::ChooseFound { to_hand: true } => {
            "Choose cards for the searcher's hand".into()
        }
        engine_core::ChoiceKind::ChooseFound { to_hand: false } => {
            "Choose cards for the searcher's graveyard".into()
        }
        engine_core::ChoiceKind::RevealHandOrTop => {
            "Choose a card to reveal from your hand or the top of your library".into()
        }
        engine_core::ChoiceKind::RevealForMana => "Choose cards to reveal for mana".into(),
        engine_core::ChoiceKind::RevealCost => {
            "Choose a card to reveal for the additional cost".into()
        }
        engine_core::ChoiceKind::Splice => "Choose the next card to splice, or finish".into(),
        engine_core::ChoiceKind::ControlledSearch { owner } => {
            format!("Choose what {} finds", p(owner))
        }
        engine_core::ChoiceKind::GrantSearch { card, .. } => {
            let label = v
                .revealed
                .iter()
                .find(|o| o.id == card)
                .map_or_else(|| view_name(v, card), obj);
            format!("Choose who may play {label}")
        }
        engine_core::ChoiceKind::SearchNamedCards { .. } =>
            "Exile matching cards from their graveyard, hand and library".into(),
        engine_core::ChoiceKind::ChooseCardName
        | engine_core::ChoiceKind::Choose {
            what: card_model::ChoiceOf::CardName { nonland: false },
            ..
        } => "Choose a card name".into(),
        engine_core::ChoiceKind::Choose {
            what: card_model::ChoiceOf::CardName { nonland: true },
            ..
        } => "Choose a nonland card name".into(),
        engine_core::ChoiceKind::CastForDiscard => "You may cast it by discarding a card".into(),
        engine_core::ChoiceKind::ChooseDamageSource => "Choose a source of damage".into(),
        engine_core::ChoiceKind::ChooseDamageRecipient { amount } => {
            if d.options.iter().filter(|o|matches!(o,OptionDesc::Player{..})).count() > 1 {
                format!("Choose a creature or player to receive {amount} damage")
            } else {
                format!("Choose the opponent or a planeswalker to receive {amount} damage")
            }
        }
        engine_core::ChoiceKind::RevealFirstDraw => {
            "Reveal the first card drawn for miracle?".into()
        }
        engine_core::ChoiceKind::ChooseRingBearer => {
            "Choose a creature you control as your Ring-bearer".into()
        }
        engine_core::ChoiceKind::ClashBottom { .. } =>
            "Put the card you revealed for the clash on the bottom of your library?".into(),
        engine_core::ChoiceKind::OrderSacrificeCosts =>
            "Order sacrifices from first to last".into(),
        engine_core::ChoiceKind::OrderGraveyard => {
            "Order cards for your graveyard, bottom first".into()
        }
        engine_core::ChoiceKind::DivideThree(places) => places.prompt().into(),
        engine_core::ChoiceKind::Gift(gift) => gift.prompt().into(),
        engine_core::ChoiceKind::ReturnSourceFirst => {
            "Return the source to hand before sacrificing the chosen permanent?".into()
        }
        engine_core::ChoiceKind::ManaDiscardFirst { before_tap: true } => {
            "Discard your hand before tapping the source?".into()
        }
        engine_core::ChoiceKind::ManaDiscardFirst { before_tap: false } => {
            "Discard your hand before sacrificing the source?".into()
        }
        engine_core::ChoiceKind::ManaCombination => "Choose the combination of mana to add".into(),
        engine_core::ChoiceKind::Hideaway => "Hideaway — exile one card face down".into(),
        engine_core::ChoiceKind::AssignSharedDamage { attacker, blocker } => format!(
            "Assign damage from {} to {} toward lethal for other trampling attackers. You may assign more later.",
            view_name(v, attacker),
            view_name(v, blocker)
        ),
        engine_core::ChoiceKind::Endure { object, count } => {
            let name = view_name(v, object);
            let plural = if count == 1 { "" } else { "s" };
            format!(
                "Put {count} +1/+1 counter{plural} on {name}? If you decline, create a {count}/{count} white Spirit creature token"
            )
        }
        engine_core::ChoiceKind::Fabricate { source, count } => {
            let name = v
                .battlefield
                .iter()
                .find(|o| o.id == source)
                .map_or("this permanent", |o| o.name.as_str());
            let plural = if count == 1 { "" } else { "s" };
            format!(
                "Put {count} +1/+1 counter{plural} on {name}? If you decline, create {count} Servo token{plural}"
            )
        }
        engine_core::ChoiceKind::Exert { attacker, .. } => {
            let name = v
                .battlefield
                .iter()
                .find(|o| o.id == attacker)
                .map_or("this attacker", |o| o.name.as_str());
            format!("Exert {name}? It won't untap during your next untap step")
        }
        engine_core::ChoiceKind::PayEcho { source } => match v
            .battlefield
            .iter()
            .find(|o| o.id == source && o.controller == d.player)
        {
            Some(o) => format!("Pay echo for {} or sacrifice it", o.name),
            None => "Pay echo or decline without sacrificing anything".to_string(),
        },
        _ => format!("{:?}", d.kind),
    };
    match &d.prim {
        Primitive::PickN { min, max } => {
            out.push_str(&format!(
                " — pick {min}..={max} (indices separated by spaces"
            ));
            if *min == 0 {
                out.push_str("; empty line = none");
            }
            out.push(')');
        }
        Primitive::PickNumber { min, max } => out.push_str(&format!(" — number {min}..={max}")),
        Primitive::Allocate { total, .. } => {
            out.push_str(&format!(" — split {total} among these (one number each)"))
        }
        Primitive::Order => out.push_str(" — order all (indices, first..last)"),
    }
    out.push('\n');
    for (i, o) in d.options.iter().enumerate() {
        out.push_str(&format!("  [{i}] {}\n", option_line(v, o)));
    }
    out
}
