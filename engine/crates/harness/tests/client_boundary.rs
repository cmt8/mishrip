//! Proof by wire (D-092): a client needs nothing but the catalog and the JSON text of its
//! view, its decision and its events. Whole games are played with every seat's agent (and a
//! narrator per seat) on the far side of a JSON boundary; each game ends in the same state as
//! the same seed played directly. What goes over the wire to a seat is checked against the
//! shared knowledge model (`tests/knowledge`): no id of a hidden card it may not know, and no
//! name that only such a card has (CR 400.2, 402.3, 701.20).

mod knowledge;

use engine_core::client::{EventView, Seat};
use engine_core::declaration::Answer;
use engine_core::events::Event;
use engine_core::{Agent, GameState, PendingDecision, PlayerId, PlayerView, Response};
use harness::text::Narrator;
use harness::{Agents, PlayOptions, Setup};
use knowledge::Model;
use std::collections::BTreeSet;

/// One seat's client: it has the catalog (shared, read-only) and reads only JSON.
struct Client {
    agent: Box<dyn Agent>,
    narrator: Narrator,
    lines: usize,
}

impl Client {
    fn events(&mut self, json: &str) {
        let events: Vec<Event> = serde_json::from_str(json).expect("events parse");
        self.lines += self.narrator.lines(&events).len();
    }

    fn decide(&mut self, view: &str, decision: &str) -> String {
        let view: PlayerView = serde_json::from_str(view).expect("view parses");
        let decision: PendingDecision = serde_json::from_str(decision).expect("decision parses");
        assert_eq!(view.decision.as_ref(), Some(&decision), "its own decision");
        let r = self.agent.decide(&view, &decision);
        serde_json::to_string(&r).unwrap()
    }
}

/// Collect possible card names. A visible object's keywords can have
/// the same spelling as a hidden card (e.g. lifelink, CR 702.15).
/// Exclude only typed keyword values at that position. Landwalk names
/// a basic land type there too (CR 702.14). A sacrifice on the stack
/// retains its basic land types as typed values (CR 205.3i).
fn strings(text: &str) -> BTreeSet<String> {
    fn walk(v: &serde_json::Value, field: &str, out: &mut BTreeSet<String>) {
        match v {
            serde_json::Value::String(s) => {
                if (field == "keywords"
                    && serde_json::from_value::<card_model::Keyword>(v.clone()).is_ok())
                    || (field == "land_types"
                        && serde_json::from_value::<card_model::BasicLandType>(v.clone()).is_ok())
                {
                    return;
                }
                out.insert(s.clone());
            }
            serde_json::Value::Array(a) => a.iter().for_each(|x| walk(x, field, out)),
            serde_json::Value::Object(o) => {
                // A snow landwalk keyword carries a BasicLandType one
                // level deeper. Check the entire tagged value so even
                // a malformed keyword still exposes its strings here.
                if field == "keywords"
                    && matches!(
                        serde_json::from_value::<card_model::Keyword>(v.clone()),
                        Ok(card_model::Keyword::Landwalk(_) | card_model::Keyword::LandwalkWith(_))
                    )
                {
                    return;
                }
                for (k, x) in o {
                    walk(x, k, out);
                }
            }
            _ => {}
        }
    }
    let mut view: serde_json::Value = serde_json::from_str(text).expect("json");
    // Only the two public discriminants of the pending decision can
    // stand for a unit ChoiceKind such as Sacrifice. Preserve every
    // payload, every name field, and unrecognized strings.
    for path in ["/decision/kind", "/waiting/1"] {
        if let Some(tag) = view.pointer_mut(path)
            && tag.is_string()
            && serde_json::from_value::<engine_core::ChoiceKind>(tag.clone()).is_ok()
        {
            *tag = serde_json::Value::Null;
        }
    }
    let mut out = BTreeSet::new();
    walk(&view, "", &mut out);
    out
}

#[test]
fn only_unit_choice_tags_at_the_protocol_positions_are_exempt() {
    let mut view = serde_json::json!({
        "decision": {"kind": engine_core::ChoiceKind::Sacrifice},
        "waiting": [1,engine_core::ChoiceKind::Sacrifice],
        "name":"Test Name"
    });
    assert_eq!(
        strings(&view.to_string()),
        BTreeSet::from(["Test Name".into()])
    );
    for path in ["/decision/kind", "/waiting/1"] {
        let mut invalid = view.clone();
        *invalid.pointer_mut(path).unwrap() = serde_json::json!("Test Unknown");
        assert!(strings(&invalid.to_string()).contains("Test Unknown"));
        *invalid.pointer_mut(path).unwrap() = serde_json::json!({"payload":"Sacrifice"});
        assert!(strings(&invalid.to_string()).contains("Sacrifice"));
    }
    view["hand"] = serde_json::json!([{"name":"Sacrifice"}]);
    assert!(strings(&view.to_string()).contains("Sacrifice"));
    view["hand"] = serde_json::json!([{"kind":"Sacrifice"}]);
    assert!(strings(&view.to_string()).contains("Sacrifice"));
}

#[test]
fn keyword_spelling_still_identifies_a_secret_card_outside_the_keyword_list() {
    let keyword = serde_json::to_value(card_model::Keyword::Lifelink).unwrap();
    let name = keyword.as_str().unwrap();
    let mut view = serde_json::json!({"hand": [{"keywords": [keyword, "Test Unexpected"]}]});
    let visible = strings(&view.to_string());
    assert!(!visible.contains(name));
    assert!(visible.contains("Test Unexpected"));
    view["stack"] = serde_json::json!([{"name": name}]);
    assert!(strings(&view.to_string()).contains(name));
}

#[test]
fn a_snow_landwalk_type_is_public_only_in_an_actual_landwalk_keyword() {
    let keyword = card_model::Keyword::LandwalkWith(card_model::LandwalkTest::Snow(Some(
        card_model::BasicLandType::Swamp,
    )));
    let mut view = serde_json::json!({"hand": [{"keywords": [keyword]}]});
    assert!(!strings(&view.to_string()).contains("Swamp"));
    view["hand"][0]["name"] = serde_json::json!("Swamp");
    assert!(strings(&view.to_string()).contains("Swamp"));
    assert!(strings(r#"{"other":[{"LandwalkWith":{"Snow":"Swamp"}}]}"#).contains("Swamp"));
    for malformed in [
        r#"{"keywords":[{"LandwalkWith":{"Snow":"Test Unexpected"}}]}"#,
        r#"{"keywords":[{"Landwalk":"Test Unexpected"}]}"#,
    ] {
        assert!(strings(malformed).contains("Test Unexpected"));
    }
}

#[test]
fn basic_land_types_in_a_sacrifice_are_distinct_from_names() {
    let mut sacrifice = serde_json::json!({"land_types": ["Forest", "Test Unexpected"]});
    let visible = strings(&sacrifice.to_string());
    assert!(!visible.contains("Forest"));
    assert!(visible.contains("Test Unexpected"));
    sacrifice["name"] = serde_json::json!("Forest");
    assert!(strings(&sacrifice.to_string()).contains("Forest"));
}

/// The names (every face's) of the cards `model`'s seat may not know that no object it may
/// know shares: a JSON string equal to one of them would leak that card.
fn secret_names(st: &GameState, model: &Model) -> BTreeSet<String> {
    let names = |id: engine_core::ObjectId| {
        let card = st.object(id).card;
        let def = st.catalog.get(card);
        let mut n = vec![def.name.clone()];
        n.extend(
            (1..=def.faces.len())
                .map(|f| st.catalog.get(st.catalog.face(card, f as u8)).name.clone()),
        );
        n
    };
    let unknown: BTreeSet<_> = model
        .unknown()
        .filter(|id| st.objects.contains_key(id))
        .collect();
    let mut known = BTreeSet::new();
    for &id in st.objects.keys().filter(|id| !unknown.contains(id)) {
        known.extend(names(id));
        // CR 707.2. A face-up copy keeps its public name even after the original
        // returns to a hidden zone. Derive it from the game, never the wire view.
        let object = st.object(id);
        if object.copy.is_some() && object.face_down.is_none() {
            let face = engine_core::copy::values(st, id).card;
            known.insert(st.catalog.get(face).name.clone());
        }
    }
    // Commanders are public wherever they are (CR 903.3).
    for c in st.commander_cards.values() {
        known.insert(st.catalog.get(*c).name.clone());
    }
    unknown
        .into_iter()
        .flat_map(names)
        .filter(|n| !known.contains(n))
        .collect()
}

/// The names in `view` (a player's) of cards its seat may not know.
fn leaks(st: &GameState, model: &Model, view: &PlayerView) -> Vec<String> {
    let me = view.viewer().expect("a player's view");
    // (Its decision may show it hidden cards — a scry, a search — before any event has:
    // that is what the decision is about, CR 701.20e, 701.23a.)
    let mut rest = view.clone();
    rest.decision = None;
    rest.revealed.clear();
    // CR 201.4, 607.2d. A public choice of name can coincide with a
    // secret card. Exempt only its linked prohibition for the affected
    // player. The same name in any other field remains a potential leak.
    if !model.named.is_empty() {
        use card_model::PlayerRule::ChosenNameBan;
        let active = engine_core::players::in_force(st);
        for pl in &mut rest.players {
            for rule in &mut pl.rules {
                let ChosenNameBan {
                    action,
                    name: Some(name),
                } = rule
                else {
                    continue;
                };
                if active.iter().any(|r| {
                    r.about(pl.id)
                        && matches!(r.rule,ChosenNameBan{action:a,..} if a==action)
                        && model.named.get(&r.source).is_some_and(|&(source, card)| {
                            r.printed == Some(source) && st.catalog.get(card).name == *name
                        })
                }) {
                    name.clear();
                }
            }
        }
    }
    // (Nor a top card a rule lets the seat see, CR 401.5 — `check_view` checks the rule.)
    for pl in &mut rest.players {
        use card_model::PlayerRule::{LookAtTopCard, TopCardRevealed};
        // CR 724.4. During a controlled search the decision maker
        // can see the searcher's hand. Check both the slot and the
        // exact name against the host. An invented name, another
        // zone, or the same view after the search is still checked.
        if let Some(d) = &st.pending
            && (d.player == me || st.turn.deciding_for == Some(me))
            && matches!(d.kind, engine_core::ChoiceKind::ControlledSearch{owner}
                |engine_core::ChoiceKind::GrantSearch{owner,..} if owner==pl.id)
            && let Some(hand) = &mut pl.hand
        {
            for (o, &id) in hand.iter_mut().zip(&st.zones.hands[pl.id.index()]) {
                if o.id == id && o.name == engine_core::layers::chars(st, id).name {
                    o.name.clear();
                }
            }
        }
        if pl.rules.contains(&TopCardRevealed)
            || ((pl.id == me || (st.turn.controller == Some(me) && st.turn.active == pl.id))
                && pl.rules.contains(&LookAtTopCard))
        {
            pl.library_top = None;
        }
    }
    // An ability on the stack is named by its source (CR 113.7a: it exists on its own, and
    // was announced, 602.2a / 603.3): that name is not a leak when the seat knew the source
    // object — it was public as the ability was put on the stack, and has left since (to a
    // library, say: a new object, CR 400.7, so its old id is no hidden card). An ability of
    // a source the seat doesn't know is checked like everything else.
    for s in &mut rest.stack {
        if s.ability_of.is_some_and(|src| model.knows(src)) {
            s.name.clear();
        }
        // CR 608.2h. A public sacrifice payment records the permanent's
        // old characteristics even if its card later reaches a library.
        // Exempt only the exact payment on the corresponding stack item.
        if !s.sacrifices.is_empty()
            && st
                .stack_object(s.id)
                .is_some_and(|so| so.sacrifices == s.sacrifices)
        {
            for paid in &mut s.sacrifices {
                paid.name.clear();
            }
        }
    }
    // CR 205.3m. Public damage history contains typed creature
    // subtypes, including words that are also card names. Exclude this
    // record only if the entire history agrees with the rules state.
    if rest.combat_damage_types_this_turn == st.combat_damage_types_this_turn {
        rest.combat_damage_types_this_turn = Default::default();
    }
    let secret = secret_names(st, model);
    // CR 205.3. A subtype can also be the name of a hidden card.
    // Exclude only the correct subtype list of an identifiable visible
    // object. A different list or the same word in a name still counts.
    for object in rest
        .hand
        .iter_mut()
        .chain(&mut rest.battlefield)
        .chain(&mut rest.phased_out)
        .chain(&mut rest.exile)
        .chain(&mut rest.command)
        .chain(rest.players.iter_mut().flat_map(|p| &mut p.graveyard))
    {
        // CR 205.3i, 607.2d. A Gate's actual land-type choice
        // is public even when a card with that name is hidden.
        // Never exempt the spelling alone or a fabricated choice.
        if !object.chosen.is_empty()
            && model.knows(object.id)
            && st
                .objects
                .get(&object.id)
                .is_some_and(|o| o.chosen == object.chosen)
        {
            object
                .chosen
                .retain(|choice| !matches!(choice, card_model::Chosen::BasicLand(_)));
        }
        if object.subtypes.iter().any(|word| secret.contains(word))
            && model.knows(object.id)
            && object.subtypes == engine_core::layers::chars(st, object.id).subtypes
        {
            object.subtypes.clear();
        }
    }
    strings(&serde_json::to_string(&rest).unwrap())
        .into_iter()
        .filter(|s| secret.contains(s))
        .collect()
}

/// Play `setup`/`seed` with each seat's agent behind the wire. Returns the final state hash,
/// the number of decisions and how many log lines the narrators wrote.
fn over_the_wire(setup: Setup, seed: u64, agents: Agents) -> (u64, usize, usize) {
    let mut st = setup.game(seed);
    let catalog = st.catalog.clone();
    let n = st.num_players() as u8;
    let seats: Vec<Seat> = (0..n).map(|p| Seat::Player(PlayerId(p))).collect();
    // Host side: the seat's event redaction, and (for the test) what the seat may know.
    let mut redact: Vec<EventView> = seats.iter().map(|s| EventView::new(&st, *s)).collect();
    let mut models: Vec<Model> = seats.iter().map(|s| Model::new(&st, *s)).collect();
    // Client side: built from the catalog and the JSON of the seat's first view.
    let mut clients: Vec<Client> = (0..n)
        .map(|p| {
            let json = serde_json::to_string(&engine_core::player_view(&st, PlayerId(p))).unwrap();
            let view: PlayerView = serde_json::from_str(&json).unwrap();
            Client {
                agent: agents.make(seed, p, &catalog),
                narrator: Narrator::new(catalog.clone(), &view),
                lines: 0,
            }
        })
        .collect();
    let mut out = engine_core::start(&mut st);
    let mut decisions = 0;
    loop {
        for (i, client) in clients.iter_mut().enumerate() {
            let mut told = Vec::new();
            for e in &out.truth {
                let t = redact[i].redact(std::slice::from_ref(e));
                models[i].check(e, &t);
                told.extend(t);
            }
            let json = serde_json::to_string(&told).unwrap();
            let back: Vec<Event> = serde_json::from_str(&json).unwrap();
            assert_eq!(back, told, "events round-trip");
            client.events(&json);
        }
        let Some(d) = out.next.clone() else { break };
        let p = d.player.index();
        let view = engine_core::player_view(&st, d.player);
        let view_json = serde_json::to_string(&view).unwrap();
        let decision_json = serde_json::to_string(&d).unwrap();
        // What crossed the wire: as the seat's model allows (ids), and no secret name.
        let wired: PlayerView = serde_json::from_str(&view_json).unwrap();
        assert_eq!(wired, view, "the view round-trips");
        models[p].check_view(&st, &wired);
        if let Some(s) = leaks(&st, &models[p], &wired).first() {
            panic!("seat {p} is sent the name {s:?} of a card it may not know: {view_json}");
        }
        let answer = clients[p].decide(&view_json, &decision_json);
        let r: Response = serde_json::from_str(&answer).expect("response parses");
        out = engine_core::step(&mut st, r).expect("a legal response");
        decisions += 1;
        assert!(decisions < harness::MAX_DECISIONS, "stuck");
    }
    let lines = clients.iter().map(|c| c.lines).sum();
    (st.state_hash(), decisions, lines)
}

fn same_as_direct(setup: &str, seeds: std::ops::RangeInclusive<u64>, agents: Agents) {
    let setup = Setup::parse(setup).expect("setup");
    for seed in seeds {
        let direct = harness::play_random(
            seed,
            PlayOptions {
                setup,
                agents,
                ..Default::default()
            },
        )
        .expect("a direct game");
        let (hash, decisions, lines) = over_the_wire(setup, seed, agents);
        assert_eq!(
            decisions,
            direct.responses.len(),
            "{} seed {seed}",
            setup.label()
        );
        assert_eq!(hash, direct.state_hash, "{} seed {seed}", setup.label());
        assert!(direct.result.is_some() && lines > 0);
    }
}

// D-092: the test decks of M2, played by random agents.
#[test]
fn m2_games_over_the_wire() {
    same_as_direct("m2-4p", 1..=2, Agents::Random);
}

// D-092: Commander, the heuristic agent at seat 0 (it reads more of the view).
#[test]
fn commander_games_over_the_wire() {
    same_as_direct("cmd-4p", 1..=2, Agents::HeuristicVsRandom);
}

// D-092: random decks of every compiled card (searches, reveals, digging, copies, emblems).
#[test]
fn forge_games_over_the_wire() {
    same_as_direct("forge-4p", 1..=3, Agents::Random);
}

/// What a `Planner` plans for one creature: who, the options previewed, and its pick.
type Planned = (
    engine_core::ObjectId,
    Vec<engine_core::OptionDesc>,
    Option<engine_core::OptionDesc>,
);

/// A client that declares attacks and blocks as a whole (D-093): at the first question of a
/// declaration it plans every creature from `PlayerView::declaration` alone, then answers
/// each later question from the plan — checking that it is the creature and the options the
/// preview said. Everything else is a random agent's. JSON only, as above.
struct Planner {
    me: PlayerId,
    inner: ai::RandomAgent,
    salt: u64,
    plan: std::collections::VecDeque<Planned>,
    /// Declarations planned: (attack or block, creatures in the plan).
    planned: Vec<(engine_core::ChoiceKind, usize)>,
    restarts: usize,
    /// Declarations planned in which some creature had a duty (D-094).
    with_duties: usize,
}

fn subject(d: &PendingDecision) -> Option<engine_core::ObjectId> {
    use engine_core::OptionDesc as O;
    d.options.iter().find_map(|o| match o {
        O::Attack { attacker, .. }
        | O::AttackPlaneswalker { attacker, .. }
        | O::AttackBattle { attacker, .. } => Some(*attacker),
        O::Block { blocker, .. } => Some(*blocker),
        _ => None,
    })
}

impl Planner {
    fn events(&mut self, json: &str) {
        let events: Vec<Event> = serde_json::from_str(json).expect("events parse");
        for e in events {
            // D-094: every answer offered leads to a legal declaration — none is undone.
            if matches!(e, Event::BlockDeclarationIllegal { player } if player == self.me) {
                self.restarts += 1;
            }
        }
    }

    fn decide(&mut self, view: &str, decision: &str) -> String {
        use engine_core::ChoiceKind as K;
        let v: PlayerView = serde_json::from_str(view).expect("view parses");
        let d: PendingDecision = serde_json::from_str(decision).expect("decision parses");
        let r = if matches!(d.kind, K::DeclareAttackers | K::DeclareBlockers) {
            if self.plan.is_empty() {
                // D-094: plan the whole declaration from the rules in the view — a random
                // legal one, choosing each creature's answer among those that keep it legal.
                let p = v
                    .declaration_rules
                    .clone()
                    .expect("the rules of the declaration");
                let mut plan = p.answered.clone();
                for i in p.answered.len()..p.rules.creatures.len() {
                    let c = &p.rules.creatures[i];
                    let legal = p.rules.legal_next(&plan).expect("next declaration slot");
                    let mut answers: Vec<Answer> = (0..c.choices.len())
                        .filter(|&k| legal.choices[k])
                        .map(Some)
                        .collect();
                    // Only "no" possible: the engine won't ask it.
                    let asked = !answers.is_empty();
                    if legal.none {
                        answers.push(None);
                    }
                    let mut h = self.salt ^ u64::from(c.creature.0);
                    let pick = answers
                        [(engine_core::rng::splitmix64(&mut h) % answers.len() as u64) as usize];
                    plan.push(pick);
                    if asked {
                        let previewed = v
                            .declaration
                            .iter()
                            .find(|a| a.creature == c.creature)
                            .map(|a| a.options.clone())
                            .expect("previewed");
                        let option = pick.map(|k| c.choices[k].option.clone());
                        self.plan.push_back((c.creature, previewed, option));
                    }
                }
                if p.rules
                    .creatures
                    .iter()
                    .any(|c| !c.duties.is_empty() || c.alone)
                    || p.rules
                        .attackers
                        .iter()
                        .any(|a| a.menace || a.must_be_blocked > 0)
                {
                    self.with_duties += 1;
                }
                assert_eq!(p.rules.judge(&plan), Ok(()), "the plan is legal");
                self.planned.push((d.kind, self.plan.len()));
                engine_core::rng::splitmix64(&mut self.salt);
            }
            let (creature, previewed, pick) = self.plan.pop_front().expect("planned");
            assert_eq!(subject(&d), Some(creature), "asked in the order previewed");
            assert!(
                d.options.iter().all(|o| previewed.contains(o)),
                "with the options previewed, or fewer"
            );
            assert_eq!(
                v.declaration.first().map(|a| a.creature),
                Some(creature),
                "each later question previews what is left"
            );
            let index = pick.map(|o| {
                d.options
                    .iter()
                    .position(|x| *x == o)
                    .expect("the planned answer is offered")
            });
            Response::Pick(index.into_iter().collect())
        } else {
            assert!(
                self.plan.is_empty(),
                "a declaration ends when its plan does"
            );
            self.inner.decide(&v, &d)
        };
        serde_json::to_string(&r).unwrap()
    }
}

/// What planning clients did over some games.
#[derive(Default, Debug)]
struct Planned2 {
    /// Attacks and blocks of two or more creatures planned.
    attacks: usize,
    blocks: usize,
    /// Declarations in which some creature had a requirement or restriction (D-094).
    with_duties: usize,
    /// Block declarations undone (none since D-094).
    restarts: usize,
    /// Declarations whose cost to attack was determined and paid (D-099).
    paid: usize,
}

/// One game from `st` with planning clients at every seat (at most `max` decisions).
fn plan_game(mut st: GameState, seed: u64, max: usize, out_stats: &mut Planned2) {
    let n = st.num_players() as u8;
    let mut redact: Vec<EventView> = (0..n)
        .map(|p| EventView::new(&st, Seat::Player(PlayerId(p))))
        .collect();
    let mut clients: Vec<Planner> = (0..n)
        .map(|p| Planner {
            me: PlayerId(p),
            inner: ai::RandomAgent::new(seed * 7 + u64::from(p)),
            salt: seed * 1_000 + u64::from(p),
            plan: Default::default(),
            planned: Vec::new(),
            restarts: 0,
            with_duties: 0,
        })
        .collect();
    let mut out = engine_core::start(&mut st);
    let mut decisions = 0;
    loop {
        out_stats.paid += out
            .truth
            .iter()
            .filter(|e| matches!(e, Event::AttackCost { .. }))
            .count();
        for (i, c) in clients.iter_mut().enumerate() {
            let told = redact[i].redact(&out.truth);
            c.events(&serde_json::to_string(&told).unwrap());
        }
        let Some(d) = out.next.clone() else { break };
        if decisions >= max {
            break;
        }
        let view = serde_json::to_string(&engine_core::player_view(&st, d.player)).unwrap();
        let decision = serde_json::to_string(&d).unwrap();
        let answer = clients[d.player.index()].decide(&view, &decision);
        let r: Response = serde_json::from_str(&answer).unwrap();
        out = engine_core::step(&mut st, r).expect("the plan is accepted");
        decisions += 1;
        assert!(decisions < harness::MAX_DECISIONS, "stuck");
    }
    for c in &clients {
        out_stats.restarts += c.restarts;
        out_stats.with_duties += c.with_duties;
        for &(kind, len) in &c.planned {
            if len >= 2 {
                match kind {
                    engine_core::ChoiceKind::DeclareAttackers => out_stats.attacks += 1,
                    _ => out_stats.blocks += 1,
                }
            }
        }
    }
}

fn plan_games(setup: &str, seeds: std::ops::RangeInclusive<u64>, stats: &mut Planned2) {
    let setup = Setup::parse(setup).expect("setup");
    for seed in seeds {
        plan_game(setup.game(seed), seed, usize::MAX, stats);
    }
}

// D-093, D-094, CR 508.1, 509.1: a client plans a whole attack and a whole block from the
// first question of each declaration alone (the view's rules and preview), and the engine
// then asks exactly those creatures, in that order, with the options previewed or fewer, and
// accepts the plan creature by creature. No declaration is ever undone.
#[test]
fn whole_declarations_planned_from_the_first_question() {
    let mut s = Planned2::default();
    plan_games("m2-4p", 1..=3, &mut s);
    plan_games("cmd-4p", 1..=3, &mut s);
    plan_games("forge-4p", 1..=2, &mut s);
    assert!(s.attacks > 0 && s.blocks > 0, "{s:?}");
    assert_eq!(s.restarts, 0, "{s:?}");
    println!("{s:?}");
}

/// Each player's creatures for `planned_with_requirements`: every kind of requirement and
/// restriction built (D-094).
const DUTY_CARDS: &[&str] = &[
    "Name:Test Wire Berserker\nManaCost:1 R\nTypes:Creature Berserker\nPT:2/2\n\
    S:Mode$ MustAttack | ValidCreature$ Card.Self | Description$ CARDNAME attacks each combat if able.\n\
    Oracle:This creature attacks each combat if able.",
    "Name:Test Wire Companion\nManaCost:1 W\nTypes:Creature Hyena\nPT:3/2\n\
    K:CARDNAME can't attack alone.\nOracle:This creature can't attack alone.",
    "Name:Test Wire Sentry\nManaCost:1 W\nTypes:Creature Soldier\nPT:1/3\n\
    S:Mode$ MustBlock | ValidCreature$ Card.Self | Description$ CARDNAME blocks each combat if able.\n\
    Oracle:This creature blocks each combat if able.",
    "Name:Test Wire Brute\nManaCost:2 B\nTypes:Creature Ogre\nPT:3/3\nK:Menace\nOracle:Menace",
    "Name:Test Wire Lure\nManaCost:2 G\nTypes:Creature Beast\nPT:2/2\n\
    K:All creatures able to block CARDNAME do so.\nOracle:All creatures able to block this creature do so.",
    "Name:Test Wire Decoy\nManaCost:2 G\nTypes:Creature Beast\nPT:2/2\n\
    K:CARDNAME must be blocked if able.\nOracle:This creature must be blocked if able.",
    "Name:Test Wire Bear\nManaCost:1 G\nTypes:Creature Bear\nPT:2/2\nOracle:",
];

// D-094: clients that plan from the view alone get legal declarations accepted in games full
// of requirements and restrictions — must attack, goad (by each other player), can't attack
// alone, must block, menace, lure, must be blocked.
#[test]
fn planned_with_requirements() {
    let names: Vec<String> = DUTY_CARDS
        .iter()
        .map(|c| {
            c.lines()
                .next()
                .unwrap()
                .trim_start_matches("Name:")
                .to_string()
        })
        .collect();
    let mut stats = Planned2::default();
    for seed in 1..=6u64 {
        let cat = harness::forge_test_catalog(DUTY_CARDS, &[]);
        let mut sc =
            engine_core::testing::Scenario::new(engine_core::GameConfig::commander(4), cat, seed);
        let mut goad = Vec::new();
        for p in 0..4u8 {
            let p = PlayerId(p);
            sc.library(p, "Forest", 30);
            for name in &names {
                let id = sc.card(p, engine_core::zones::Zone::Battlefield, name);
                if name.contains("Bear") {
                    goad.push((id, PlayerId((p.0 + 1 + (seed as u8 % 3)) % 4)));
                }
            }
        }
        sc.turn(
            PlayerId((seed % 4) as u8),
            engine_core::turn::Step::PrecombatMain,
        );
        let mut st = sc.build();
        for (id, by) in goad {
            st.objects.get_mut(&id).unwrap().goaded = vec![by];
        }
        plan_game(st, seed, 3_000, &mut stats);
    }
    assert_eq!(stats.restarts, 0);
    assert!(stats.with_duties > 10, "{stats:?}");
    assert!(stats.attacks > 0 && stats.blocks > 0, "{stats:?}");
    println!("{stats:?}");
}

const TAX_WALL: &str = "Name:Test Wire Tax Wall\nManaCost:2 W\nTypes:Enchantment\n\
    S:Mode$ CantAttackUnless | ValidCard$ Creature | Target$ You,Planeswalker.YouCtrl | Cost$ 2 | Description$ Creatures can't attack you or planeswalkers you control unless their controller pays {2} for each of those creatures.\n\
    Oracle:Creatures can't attack you or planeswalkers you control unless their controller pays {2} for each of those creatures.";

const WIRE_ELF: &str = "Name:Test Wire Elf\nManaCost:G\nTypes:Creature Elf Druid\nPT:1/1\n\
    A:AB$ Mana | Cost$ T | Produced$ G | SpellDescription$ Add {G}.\nOracle:{T}: Add {G}.";

// D-099, CR 508.1h–j: clients that plan from the view alone (each choice's cost and the
// budget are in `declaration_rules`) attack into taxed defenders; their plans are accepted,
// the total is determined and paid through the ordinary payment, and nothing is undone.
#[test]
fn planned_into_taxed_defenders() {
    let mut cards: Vec<&str> = DUTY_CARDS.to_vec();
    cards.push(TAX_WALL);
    cards.push(WIRE_ELF);
    let names: Vec<String> = DUTY_CARDS
        .iter()
        .map(|c| {
            c.lines()
                .next()
                .unwrap()
                .trim_start_matches("Name:")
                .to_string()
        })
        .collect();
    let mut stats = Planned2::default();
    for seed in 1..=6u64 {
        let cat = harness::forge_test_catalog(&cards, &[]);
        let mut sc =
            engine_core::testing::Scenario::new(engine_core::GameConfig::commander(4), cat, seed);
        for p in 0..4u8 {
            let p = PlayerId(p);
            sc.library(p, "Forest", 30);
            sc.cards(p, engine_core::zones::Zone::Battlefield, &["Mountain"; 2]);
            // Mana creatures that may attack, or stay home and pay (CR 508.1f).
            sc.cards(
                p,
                engine_core::zones::Zone::Battlefield,
                &["Test Wire Elf", "Test Wire Elf"],
            );
            if p.0 % 2 == 1 {
                sc.card(
                    p,
                    engine_core::zones::Zone::Battlefield,
                    "Test Wire Tax Wall",
                );
            }
            for name in &names {
                sc.card(p, engine_core::zones::Zone::Battlefield, name);
            }
        }
        sc.turn(
            PlayerId((seed % 4) as u8),
            engine_core::turn::Step::PrecombatMain,
        );
        plan_game(sc.build(), seed, 3_000, &mut stats);
    }
    assert_eq!(stats.restarts, 0);
    assert!(stats.paid > 3, "{stats:?}");
    println!("{stats:?}");
}

#[test]
fn a_controlled_search_only_authorizes_the_actual_hand_while_the_search_is_pending() {
    use engine_core::zones::Zone;
    let me = PlayerId(0);
    let owner = PlayerId(1);
    let other = PlayerId(2);
    let catalog = harness::forge_test_catalog(
        &[
            "Name:Test Visible For Now\nManaCost:0\nTypes:Artifact\nOracle:",
            "Name:Test Still Secret\nManaCost:0\nTypes:Artifact\nOracle:",
        ],
        &[],
    );
    let mut sc =
        engine_core::testing::Scenario::new(engine_core::GameConfig::free_for_all(3), catalog, 481);
    sc.card(owner, Zone::Hand, "Test Visible For Now");
    sc.card(other, Zone::Library, "Test Still Secret");
    let mut st = sc.build();
    let model = Model::new(&st, Seat::Player(me));
    st.pending = Some(PendingDecision {
        player: me,
        kind: engine_core::ChoiceKind::ControlledSearch { owner },
        prim: engine_core::Primitive::PickN { min: 0, max: 0 },
        options: vec![],
    });
    let view = engine_core::player_view(&st, me);
    assert_eq!(
        view.players[owner.index()].hand.as_ref().unwrap()[0].name,
        "Test Visible For Now"
    );
    assert!(leaks(&st, &model, &view).is_empty());
    let mut fake = view.clone();
    fake.players[owner.index()].hand.as_mut().unwrap()[0].name = "Test Still Secret".into();
    assert_eq!(leaks(&st, &model, &fake), ["Test Still Secret"]);
    st.pending.as_mut().unwrap().player = other;
    assert_eq!(leaks(&st, &model, &view), ["Test Visible For Now"]);
    st.pending = None;
    assert_eq!(leaks(&st, &model, &view), ["Test Visible For Now"]);
}

#[test]
fn a_public_sacrifice_snapshot_survives_the_cards_return_to_a_library() {
    use engine_core::{GameConfig, player_view, testing::Scenario, turn::Step, zones::Zone};
    let owl = "Name:Test Tithe Owl\nManaCost:0\nTypes:Creature Bird\nPT:1/2\nA:AB$ GainLife | Cost$ Sac<1/CARDNAME> | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
    let wind = "Name:Test Late Breeze\nManaCost:0\nTypes:Instant\nA:SP$ ChangeZone | Origin$ Graveyard | Destination$ Library | LibraryPosition$ 0 | ValidTgts$ Card.YouOwn | SpellDescription$ Text.\nOracle:Text.";
    let bloom = "Name:Test Hidden Bloom\nManaCost:0\nTypes:Artifact\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        harness::forge_test_catalog(&[owl, wind, bloom], &[]),
        92,
    );
    let (me, other) = (PlayerId(0), PlayerId(1));
    sc.turn(me, Step::PrecombatMain);
    sc.card(me, Zone::Battlefield, "Test Tithe Owl");
    sc.card(me, Zone::Hand, "Test Late Breeze");
    sc.card(me, Zone::Library, "Test Hidden Bloom");
    let mut s = harness::script::Script::new(sc.build());
    s.activate("Test Tithe Owl").pay();
    let dead = s.find(me, Zone::Graveyard, "Test Tithe Owl").unwrap();
    s.cast("Test Late Breeze").target_object(dead).pass_all();
    let model = Model::new(&s.st, Seat::Player(other));
    let hidden = secret_names(&s.st, &model);
    assert!(hidden.contains("Test Tithe Owl") && hidden.contains("Test Hidden Bloom"));
    let mut view = player_view(&s.st, other);
    assert_eq!(view.stack[0].sacrifices[0].name, "Test Tithe Owl");
    assert!(leaks(&s.st, &model, &view).is_empty());
    view.stack[0].sacrifices[0].name = "Test Hidden Bloom".into();
    assert_eq!(leaks(&s.st, &model, &view), ["Test Hidden Bloom"]);
    view.stack[0].sacrifices[0].name = "Test Tithe Owl".into();
    view.stack[0].id = engine_core::ObjectId(u32::MAX);
    assert!(leaks(&s.st, &model, &view).contains(&"Test Tithe Owl".to_owned()));
}

#[test]
fn a_public_land_type_choice_does_not_authorize_the_name_or_another_choice() {
    use card_model::{BasicLandType, Chosen};
    use engine_core::zones::Zone;
    let mut setup = engine_core::testing::Scenario::new(
        engine_core::GameConfig::free_for_all(2),
        harness::forge_test_catalog(&[], &[]),
        92,
    );
    let me = PlayerId(0);
    let id = setup.card(me, Zone::Battlefield, "Forest");
    setup
        .st
        .objects
        .get_mut(&id)
        .unwrap()
        .chosen
        .push(Chosen::BasicLand(BasicLandType::Island));
    setup.cards(PlayerId(1), Zone::Library, &["Island", "Swamp"]);
    let st = setup.build();
    let model = Model::new(&st, Seat::Player(me));
    let mut view = engine_core::player_view(&st, me);
    assert!(leaks(&st, &model, &view).is_empty());
    view.battlefield[0].name = "Island".into();
    assert_eq!(leaks(&st, &model, &view), ["Island"]);
    view.battlefield[0].name = "Forest".into();
    view.battlefield[0].chosen[0] = Chosen::BasicLand(BasicLandType::Swamp);
    assert_eq!(leaks(&st, &model, &view), ["Swamp"]);
}

#[test]
fn a_public_damage_type_is_exempt_only_in_the_matching_history() {
    let secret = "Aurochs";
    let catalog = harness::forge_test_catalog(
        &["Name:Aurochs\nManaCost:0\nTypes:Artifact\nOracle:Text."],
        &[],
    );
    let mut setup =
        engine_core::testing::Scenario::new(engine_core::GameConfig::free_for_all(2), catalog, 92);
    let player = PlayerId(0);
    setup.card(player, engine_core::zones::Zone::Hand, "Forest");
    setup.card(PlayerId(1), engine_core::zones::Zone::Library, secret);
    let mut st = setup.build();
    let model = Model::new(&st, Seat::Player(player));
    let mut view = engine_core::player_view(&st, player);
    view.combat_damage_types_this_turn =
        serde_json::from_value(serde_json::json!({"all":false,"kinds":[secret]})).unwrap();
    assert_eq!(leaks(&st, &model, &view), [secret]);
    st.combat_damage_types_this_turn = view.combat_damage_types_this_turn.clone();
    assert!(leaks(&st, &model, &view).is_empty());
    view.hand[0].subtypes.push(secret.into());
    assert_eq!(leaks(&st, &model, &view), [secret]);
}

#[test]
fn an_invented_subtype_on_a_known_card_can_still_leak_a_name() {
    let secret = "Test Hidden Bloom";
    let catalog = harness::forge_test_catalog(
        &["Name:Test Hidden Bloom\nManaCost:0\nTypes:Artifact\nOracle:Text."],
        &[],
    );
    let mut setup =
        engine_core::testing::Scenario::new(engine_core::GameConfig::free_for_all(2), catalog, 92);
    let player = PlayerId(0);
    setup.card(player, engine_core::zones::Zone::Hand, "Forest");
    setup.card(PlayerId(1), engine_core::zones::Zone::Library, secret);
    let st = setup.build();
    let model = Model::new(&st, Seat::Player(player));
    let mut view = engine_core::player_view(&st, player);
    assert!(leaks(&st, &model, &view).is_empty());
    view.hand[0].subtypes.push(secret.into());
    assert_eq!(leaks(&st, &model, &view), [secret]);
}

// The leak check bites (D-092, after D-096's two narrowings): a view that leaks the top
// card of another player's library is caught; so is an ability on the stack whose source
// is a card the seat may not know (a library card); and "Plains" outside a landwalk keyword
// is still a name.
#[test]
fn the_leak_check_still_bites() {
    let setup = Setup::parse("forge-4p").expect("setup");
    let mut st = setup.game(2);
    engine_core::start(&mut st);
    let me = PlayerId(0);
    let model = Model::new(&st, Seat::Player(me));
    let view = engine_core::player_view(&st, me);
    assert!(leaks(&st, &model, &view).is_empty(), "a fair view");
    // Every other library's top card put in the view.
    let everyone = engine_core::view::seat_view(&st, Seat::Everyone);
    let mut bad = view.clone();
    for (i, pl) in bad.players.iter_mut().enumerate().skip(1) {
        pl.library_top = everyone.players[i]
            .library
            .as_ref()
            .and_then(|l| l.last().cloned());
    }
    assert!(!leaks(&st, &model, &bad).is_empty(), "library tops leak");
    // An ability on the stack whose source is a card in another player's library.
    let secret = secret_names(&st, &model);
    let theirs = *st.zones.libraries[1]
        .iter()
        .find(|id| secret.contains(&st.catalog.get(st.object(**id).card).name))
        .expect("a library card only it has");
    let card = st.object(theirs).card;
    let name = st.catalog.get(card).name.clone();
    let mut bad = view.clone();
    bad.stack.push(engine_core::view::StackView {
        phyrexian_life: 0,
        spliced: Vec::new(),
        spent_to_cast: Default::default(),
        face_down: None,
        underneath: None,
        optional: None,
        sacrifices: Vec::new(),
        convokers: Vec::new(),
        ninjutsu_defender: None,
        sneak_defender: None,
        id: engine_core::ObjectId(u32::MAX),
        controller: PlayerId(1),
        ability_of: Some(theirs),
        name: name.clone(),
        card,
        ability: None,
        modes: Vec::new(),
        x: 0,
        targets: Vec::new(),
        target_slots: Vec::new(),
        shares: Vec::new(),
        face: 0,
        about: None,
        attackers: Vec::new(),
        uncounterable: false,
    });
    assert!(
        leaks(&st, &model, &bad).contains(&name),
        "the source's name {name} is caught"
    );
    // A public copy can carry that exact name without revealing the original.
    // Its id and unrelated names in the library must stay hidden.
    let other = secret.iter().find(|s| *s != &name).unwrap().clone();
    let copy = st.zones.libraries[0]
        .iter()
        .position(|id| st.catalog.get(st.object(*id).card).name != other)
        .unwrap();
    let copy = st.zones.libraries[0].remove(copy);
    let values = engine_core::copy::values(&st, theirs);
    let obj = st.objects.get_mut(&copy).unwrap();
    obj.zone = engine_core::zones::Zone::Battlefield;
    obj.copy = Some(Box::new(values));
    st.zones.battlefield.push(copy);
    let model = Model::new(&st, Seat::Player(me));
    assert!(!model.knows(theirs));
    let hidden = secret_names(&st, &model);
    assert!(!hidden.contains(&name));
    assert!(hidden.contains(&other));
    // "Plains" as a plain string is a name (when a Plains is a secret card).
    let plain = strings(r#"{"name":"Plains","keywords":[{"Landwalk":"Plains"}]}"#);
    assert!(plain.contains("Plains"));
    let kw = strings(r#"{"keywords":[{"Landwalk":"Plains"}]}"#);
    assert!(!kw.contains("Plains"));
}

#[test]
fn an_announced_name_only_authorizes_the_matching_public_rule() {
    use card_model::PlayerRule::ChosenNameBan;
    use engine_core::{GameConfig, OptionDesc, testing::Scenario, turn::Step, zones::Zone::*};
    use harness::{forge_test_catalog, script::Script};
    let lock="Name:Test Name Gate
ManaCost:0
Types:Creature Wall
PT:0/4
K:ETBReplacement:Other:NameIt
SVar:NameIt:DB$ NameCard | Defined$ You | ValidCards$ Card.nonLand | ValidDescription$ nonland | SpellDescription$ Text.
S:Mode$ CantBeActivated | ValidCard$ Card.NamedCard | Description$ Text.
Oracle:As this creature enters, choose a nonland card name. Activated abilities of sources with the chosen name can't be activated.";
    let bell = "Name:Test Private Chime\nManaCost:2\nTypes:Artifact\nOracle:";
    let horn = "Name:Test Other Chime\nManaCost:3\nTypes:Artifact\nOracle:";
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[lock, bell, horn], &[]),
        1788,
    );
    let (a, b, c) = (PlayerId(0), PlayerId(1), PlayerId(2));
    sc.turn(a, Step::PrecombatMain);
    for p in [a, b, c] {
        sc.library(p, "Forest", 8);
    }
    sc.card(a, Hand, "Test Name Gate");
    sc.cards(c, Library, &["Test Private Chime", "Test Other Chime"]);
    let mut model = Model::new(&sc.st, Seat::Player(b));
    let mut events = EventView::new(&sc.st, Seat::Player(b));
    let mut s = Script::new(sc.build());
    s.cast("Test Name Gate").pay().pass_all().pick(
        "name",
        |_, o| matches!(o,OptionDesc::CardName{name} if name=="Test Private Chime"),
    );
    let view = engine_core::player_view(&s.st, b);
    for event in &s.events {
        let told = events.redact(std::slice::from_ref(event));
        model.check(event, &told);
    }
    assert!(secret_names(&s.st, &model).contains("Test Private Chime"));
    assert!(leaks(&s.st, &model, &view).is_empty());
    let mut wrong = view.clone();
    let rule = wrong.players[0]
        .rules
        .iter_mut()
        .find(|r| matches!(r, ChosenNameBan { .. }))
        .unwrap();
    let ChosenNameBan { name, .. } = rule else {
        unreachable!()
    };
    *name = Some("Test Other Chime".into());
    assert_eq!(leaks(&s.st, &model, &wrong), ["Test Other Chime"]);
    let mut elsewhere = view.clone();
    elsewhere.battlefield[0].name = "Test Private Chime".into();
    assert_eq!(leaks(&s.st, &model, &elsewhere), ["Test Private Chime"]);
    model.named.clear();
    assert_eq!(leaks(&s.st, &model, &view), ["Test Private Chime"]);
}
