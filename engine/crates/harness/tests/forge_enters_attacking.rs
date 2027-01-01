//! D-107 part 1: tokens put onto the battlefield attacking (Forge `TokenAttacking$ True`,
//! CR 508.4). Invented cards in Forge's script format, compiled the way real ones are, then
//! played. Rules text: docs/rules-notes/d107-enters-attacking.md.

use engine_core::events::Event;
use engine_core::testing::Scenario;
use engine_core::turn::Step;
use engine_core::zones::Zone;
use engine_core::{
    ChoiceKind, GameConfig, GameState, ObjectId, OptionDesc, PlayerId, Primitive, Response,
};
use harness::script::Script;
use harness::{forge_test_blockers, forge_test_catalog};

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const P2: PlayerId = PlayerId(2);
const P3: PlayerId = PlayerId(3);

const TOKENS: [(&str, &str); 2] = [
    (
        "w_1_1_test_soldier",
        "Name:Test Soldier Token\nManaCost:no cost\nColors:white\nTypes:Creature Soldier\nPT:1/1\nOracle:Text.",
    ),
    (
        "w_1_4_test_wall",
        "Name:Test Wall Token\nManaCost:no cost\nColors:white\nTypes:Creature Wall\nPT:1/4\nK:Defender\nOracle:Defender",
    ),
];

const WALKER: &str = "Name:Test Sage Walker\nManaCost:2 W\nTypes:Legendary Planeswalker Ajani\nLoyalty:3\n\
    A:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 2 | SpellDescription$ You gain 2 life.\n\
    Oracle:[+1]: You gain 2 life.";

fn card(name: &str, cost: &str, types: &str, body: &str) -> String {
    format!("Name:{name}\nManaCost:{cost}\nTypes:{types}\n{body}\nOracle:Text.")
}

fn hero() -> String {
    card("Test Vanguard", "1 R", "Creature Human", "PT:2/2")
}

fn wall() -> String {
    card("Test Wall", "1 W", "Creature Wall", "PT:0/4\nK:Defender")
}

/// "Create a 1/1 white Soldier creature token that's tapped and attacking."
fn rally() -> String {
    card(
        "Test Rally",
        "R",
        "Instant",
        "A:SP$ Token | TokenScript$ w_1_1_test_soldier | TokenTapped$ True | TokenAttacking$ True | SpellDescription$ Text.",
    )
}

/// "Create a 1/1 white Soldier creature token that's attacking" (not tapped).
fn rush() -> String {
    card(
        "Test Rush",
        "R",
        "Instant",
        "A:SP$ Token | TokenScript$ w_1_1_test_soldier | TokenAttacking$ True | SpellDescription$ Text.",
    )
}

/// "Whenever a creature you control attacks, you gain 1 life."
fn drum() -> String {
    card(
        "Test War Drum",
        "2",
        "Artifact",
        "T:Mode$ Attacks | ValidCard$ Creature.YouCtrl | TriggerZones$ Battlefield | Execute$ TrigGain | TriggerDescription$ Text.\n\
         SVar:TrigGain:DB$ GainLife | LifeAmount$ 1",
    )
}

fn season() -> String {
    card(
        "Test Token Season",
        "2 G",
        "Enchantment",
        "R:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Card.YouCtrl | ReplaceWith$ Repl | Description$ Text.\n\
         SVar:Repl:DB$ ReplaceToken | Type$ Amount",
    )
}

fn scenario(players: u8, cards: &[String]) -> Scenario {
    let mut all: Vec<&str> = cards.iter().map(String::as_str).collect();
    all.push(WALKER);
    let mut sc = Scenario::new(
        GameConfig::commander(players),
        forge_test_catalog(&all, &TOKENS),
        43,
    );
    for p in 0..players {
        sc.library(PlayerId(p), "Forest", 20);
    }
    sc.cards(P0, Zone::Battlefield, &["Mountain"; 4]);
    sc
}

/// Pass priority, and answer anything else with the least it allows, until `done`.
fn drive_until(s: &mut Script, done: impl Fn(&Script) -> bool) {
    for _ in 0..5_000 {
        if s.next.is_none() || done(s) {
            return;
        }
        if s.kind() == ChoiceKind::Priority {
            s.pass();
            continue;
        }
        let r = match &s.decision().prim {
            Primitive::PickN { min, .. } => Response::Pick((0..*min).collect()),
            Primitive::PickNumber { min, .. } => Response::Number(*min),
            Primitive::Allocate { per_min, .. } => Response::Allocate(per_min.clone()),
            Primitive::Order => Response::Order((0..s.options().len()).collect()),
        };
        s.respond(r);
    }
    panic!("never got there");
}

fn settle(s: &mut Script) {
    for _ in 0..20 {
        s.pass_all();
        while matches!(s.decision().prim, Primitive::Order) {
            let n = s.options().len();
            s.respond(Response::Order((0..n).collect()));
        }
        if s.st.stack.is_empty() || matches!(s.kind(), ChoiceKind::ChooseDefender { .. }) {
            return;
        }
    }
}

fn with_loyalty(sc: Scenario, walkers: &[ObjectId]) -> GameState {
    let mut st = sc.build();
    for id in walkers {
        st.objects
            .get_mut(id)
            .unwrap()
            .counters
            .insert(card_model::CounterKind::LOYALTY, 3);
    }
    st
}

/// The attack with `hero` declared against `defender`, then to the priority P0 gets in the
/// declare attackers step.
fn declare(s: &mut Script, defender: PlayerId) {
    drive_until(s, |s| s.kind() == ChoiceKind::DeclareAttackers);
    s.pick(
        "attack",
        |_, o| matches!(o, OptionDesc::Attack { defender: d, .. } if *d == defender),
    );
    drive_until(s, |s| {
        s.kind() == ChoiceKind::Priority && s.st.turn.step == Step::DeclareAttackers
    });
}

fn token_ids(s: &Script) -> Vec<ObjectId> {
    s.st.zones
        .battlefield
        .iter()
        .copied()
        .filter(|&id| s.name(id) == "Test Soldier Token")
        .collect()
}

fn attacking(s: &Script) -> Vec<ObjectId> {
    s.st.combat
        .as_ref()
        .map(|c| c.attackers.iter().map(|a| a.attacker).collect())
        .unwrap_or_default()
}

// CR 508.4, 508.4d (2026-11-06): the token is put onto the battlefield tapped and attacking:
// an attacking creature that was never declared, unblocked until a blocker is declared. The
// blocker can block it (D-094's declaration sees it as an attacker).
#[test]
fn a_token_that_enters_tapped_and_attacking_can_be_blocked() {
    let mut sc = scenario(2, &[hero(), wall(), rally()]);
    sc.card(P0, Zone::Battlefield, "Test Vanguard");
    let wall = sc.card(P1, Zone::Battlefield, "Test Wall");
    sc.card(P0, Zone::Hand, "Test Rally");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    declare(&mut s, P1);
    s.cast("Test Rally").pay();
    settle(&mut s);
    let tokens = token_ids(&s);
    assert_eq!(tokens.len(), 1);
    let token = tokens[0];
    assert!(s.st.object(token).tapped, "it entered tapped");
    assert!(attacking(&s).contains(&token), "and attacking");
    assert!(
        !engine_core::layers::chars(&s.st, token)
            .declarations
            .attacked
    );
    assert_eq!(
        s.count(
            |e| matches!(e, Event::EnteredAttacking { attacker, defender, planeswalker: None }
            if *attacker == token && *defender == P1)
        ),
        1
    );
    assert_eq!(
        s.count(|e| matches!(e, Event::AttackerDeclared { attacker, .. } if *attacker == token)),
        0,
        "it was never declared as an attacker"
    );
    // The blocker can block it.
    drive_until(&mut s, |s| {
        s.kind() == ChoiceKind::DeclareBlockers
            && s.options().iter().any(
                |o| matches!(o, OptionDesc::Block { blocker, attacker } if *blocker == wall && *attacker == token),
            )
    });
    s.pick(
        "block the token",
        |_, o| matches!(o, OptionDesc::Block { attacker, .. } if *attacker == token),
    );
    let before = s.st.players[1].life;
    drive_until(&mut s, |s| s.st.turn.step == Step::EndOfCombat);
    // The Vanguard is unblocked; the token was blocked by the Wall.
    assert_eq!(
        s.st.players[1].life,
        before - 2,
        "only the Vanguard's damage"
    );
}

// CR 508.4: "for the purposes of trigger events and effects, they never 'attacked'".
#[test]
fn whenever_a_creature_attacks_does_not_trigger_for_it() {
    let mut sc = scenario(2, &[hero(), rally(), drum()]);
    sc.cards(P0, Zone::Battlefield, &["Test Vanguard", "Test War Drum"]);
    sc.card(P0, Zone::Hand, "Test Rally");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    let before = s.st.players[0].life;
    declare(&mut s, P1);
    // The Vanguard's declaration triggered the Drum once; resolve it.
    settle(&mut s);
    assert_eq!(s.st.players[0].life, before + 1);
    s.cast("Test Rally").pay();
    settle(&mut s);
    assert_eq!(token_ids(&s).len(), 1);
    assert_eq!(s.st.players[0].life, before + 1, "nothing for the token");
}

// CR 508.4: the creature's controller chooses which defending player or planeswalker it
// attacks; every legal one is offered, in a four-player game.
#[test]
fn the_controller_chooses_what_it_attacks_in_a_four_player_game() {
    let mut sc = scenario(4, &[hero(), rally()]);
    sc.card(P0, Zone::Battlefield, "Test Vanguard");
    let walker = sc.card(P2, Zone::Battlefield, "Test Sage Walker");
    sc.card(P0, Zone::Hand, "Test Rally");
    sc.turn(P0, Step::PrecombatMain);
    let st = with_loyalty(sc, &[walker]);
    let mut s = Script::new(st);
    declare(&mut s, P1);
    s.cast("Test Rally").pay();
    s.pass_all();
    assert!(
        matches!(s.kind(), ChoiceKind::ChooseDefender { .. }),
        "{:?}",
        s.decision()
    );
    assert_eq!(s.who(), P0);
    let options = s.options().to_vec();
    for p in [P1, P2, P3] {
        assert!(
            options
                .iter()
                .any(|o| matches!(o, OptionDesc::Attack { defender, .. } if *defender == p)),
            "{p:?}"
        );
    }
    assert!(
        options
            .iter()
            .any(|o| matches!(o, OptionDesc::AttackPlaneswalker { planeswalker, .. } if *planeswalker == walker)),
        "the planeswalker too"
    );
    assert!(
        !options
            .iter()
            .any(|o| matches!(o, OptionDesc::Attack { defender, .. } if *defender == P0)),
        "not yourself"
    );
    s.pick("the planeswalker", |_, o| {
        matches!(o, OptionDesc::AttackPlaneswalker { .. })
    });
    settle(&mut s);
    let token = token_ids(&s)[0];
    let info =
        s.st.combat
            .as_ref()
            .unwrap()
            .attackers
            .iter()
            .find(|a| a.attacker == token)
            .unwrap();
    assert_eq!(info.defender, P2);
    assert_eq!(info.planeswalker, Some(walker));
    assert!(!info.blocked);
}

// CR 508.4: outside combat there is nothing to attack: the token just enters (tapped, if
// it says so).
#[test]
fn outside_combat_it_just_enters() {
    let mut sc = scenario(2, &[rally(), rush()]);
    sc.cards(P0, Zone::Hand, &["Test Rally", "Test Rush"]);
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    s.cast("Test Rally").pay();
    settle(&mut s);
    s.cast("Test Rush").pay();
    settle(&mut s);
    let tokens = token_ids(&s);
    assert_eq!(tokens.len(), 2);
    assert!(s.st.combat.is_none());
    let tapped: Vec<bool> = tokens.iter().map(|&t| s.st.object(t).tapped).collect();
    assert_eq!(tapped, [true, false], "tapped only if the card says tapped");
    assert_eq!(s.count(|e| matches!(e, Event::EnteredAttacking { .. })), 0);
}

// CR 614.1a, 111.2: a doubler doubles the tokens; both enter attacking.
#[test]
fn a_doubler_doubles_them_attacking() {
    let mut sc = scenario(2, &[hero(), rush(), season()]);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Test Vanguard", "Test Token Season"],
    );
    sc.card(P0, Zone::Hand, "Test Rush");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    declare(&mut s, P1);
    s.cast("Test Rush").pay();
    settle(&mut s);
    let tokens = token_ids(&s);
    assert_eq!(tokens.len(), 2);
    for t in &tokens {
        assert!(attacking(&s).contains(t), "{t:?} attacks");
    }
}

// The text reads like the printed card.
#[test]
fn the_text_of_a_tapped_and_attacking_token() {
    let cat = forge_test_catalog(&[&rally(), &rush()], &TOKENS);
    for (name, expect) in [
        ("Test Rally", "that's tapped and attacking"),
        ("Test Rush", "that's attacking"),
    ] {
        let id = cat.find(name).unwrap();
        let text =
            card_model::describe::rules_text_in(cat.get(id), &|k| cat.find(k).map(|t| cat.get(t)))
                .join(" ");
        assert!(text.contains(expect), "{text}");
    }
}

// A defender named by the script is not built.
#[test]
fn a_named_defender_stays_blocked() {
    let c = card(
        "Test Named",
        "R",
        "Instant",
        "A:SP$ Token | TokenScript$ w_1_1_test_soldier | TokenAttacking$ TriggeredDefender | SpellDescription$ Text.",
    );
    let b = forge_test_blockers(&c);
    assert!(b.iter().any(|b| b.contains("TokenAttacking")), "{b:?}");
}

/// P1's own "create a token that's attacking" (the same card, in an opponent's hand).
fn rush_for(name: &str) -> String {
    card(
        name,
        "R",
        "Instant",
        "A:SP$ Token | TokenScript$ w_1_1_test_soldier | TokenAttacking$ True | SpellDescription$ Text.",
    )
}

// CR 506.3b (2026-11-06): "If an effect would put a creature onto the battlefield attacking
// under the control of any player except an attacking player, that creature does enter the
// battlefield, but it's never considered to be an attacking creature."
#[test]
fn a_token_under_a_defending_players_control_is_never_attacking() {
    let mut sc = scenario(2, &[hero(), rush_for("Test Opposing Rush")]);
    sc.card(P0, Zone::Battlefield, "Test Vanguard");
    sc.cards(P1, Zone::Battlefield, &["Mountain"; 2]);
    sc.card(P1, Zone::Hand, "Test Opposing Rush");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    declare(&mut s, P1);
    s.pass();
    assert_eq!(s.who(), P1);
    s.cast("Test Opposing Rush").pay();
    settle(&mut s);
    let tokens = token_ids(&s);
    assert_eq!(tokens.len(), 1, "it does enter");
    assert_eq!(chars_controller(&s, tokens[0]), P1);
    assert!(
        !attacking(&s).contains(&tokens[0]),
        "never an attacking creature"
    );
    assert_eq!(s.count(|e| matches!(e, Event::EnteredAttacking { .. })), 0);
}

fn chars_controller(s: &Script, id: ObjectId) -> PlayerId {
    engine_core::layers::chars(&s.st, id).controller
}

// CR 506.3d, 508.4d (2026-11-06): "If an effect puts a creature onto the battlefield
// attacking during the declare blockers step, combat damage step, or end of combat step,
// that creature enters the battlefield unblocked." Here, in the declare blockers step, with
// a blocker that is already blocking another attacker: the new one is unblocked and deals
// its combat damage to the player it attacks. (Entering after combat damage, deals none:
// not reachable with these cards: the instant needs priority after the damage step, at
// which point only the end of combat remains; it enters there, and is removed with combat.)
#[test]
fn a_token_that_enters_after_blockers_are_declared_is_unblocked() {
    let mut sc = scenario(2, &[hero(), wall(), rush()]);
    let vanguard = sc.card(P0, Zone::Battlefield, "Test Vanguard");
    sc.card(P1, Zone::Battlefield, "Test Wall");
    sc.card(P0, Zone::Hand, "Test Rush");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    declare(&mut s, P1);
    drive_until(&mut s, |s| s.kind() == ChoiceKind::DeclareBlockers);
    s.pick(
        "block the Vanguard",
        |_, o| matches!(o, OptionDesc::Block { attacker, .. } if *attacker == vanguard),
    );
    drive_until(&mut s, |s| {
        s.kind() == ChoiceKind::Priority && s.st.turn.step == Step::DeclareBlockers
    });
    let before = s.st.players[1].life;
    s.cast("Test Rush").pay();
    settle(&mut s);
    let token = token_ids(&s)[0];
    let info =
        s.st.combat
            .as_ref()
            .unwrap()
            .attackers
            .iter()
            .find(|a| a.attacker == token)
            .unwrap();
    assert!(!info.blocked && info.blockers.is_empty(), "unblocked");
    drive_until(&mut s, |s| s.st.turn.step == Step::EndOfCombat);
    assert_eq!(
        s.st.players[1].life,
        before - 1,
        "the token's 1 damage; the Vanguard was blocked"
    );
}

/// "Creatures can't attack you unless their controller pays {2} for each creature they
/// control that's attacking you."
fn tax() -> String {
    card(
        "Test Tax Wall",
        "2 W",
        "Enchantment",
        "S:Mode$ CantAttackUnless | ValidCard$ Creature | Target$ You | Cost$ 2 | Description$ Text.",
    )
}

/// "Create a 1/4 white Wall creature token with defender that's tapped and attacking."
fn wall_rush() -> String {
    card(
        "Test Wall Rush",
        "R",
        "Instant",
        "A:SP$ Token | TokenScript$ w_1_4_test_wall | TokenTapped$ True | TokenAttacking$ True | SpellDescription$ Text.",
    )
}

// The choice of defender is a suspension like any other (D-002): the game saved and loaded
// there, or cloned, goes on identically; an answer that isn't offered is rejected before
// any mutation (invariant 12).
#[test]
fn saved_and_loaded_while_choosing_what_it_attacks() {
    let mut sc = scenario(4, &[hero(), rally()]);
    sc.card(P0, Zone::Battlefield, "Test Vanguard");
    sc.card(P0, Zone::Hand, "Test Rally");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    declare(&mut s, P1);
    s.cast("Test Rally").pay();
    s.pass_all();
    assert!(matches!(s.kind(), ChoiceKind::ChooseDefender { .. }));
    let json = harness::save_json(&s.st);
    let loaded = harness::load_json(&json).expect("load");
    assert_eq!(loaded.state_hash(), s.st.state_hash());
    assert_eq!(harness::save_json(&loaded), json);
    // Not an option: rejected, nothing changed.
    let mut c = loaded.clone();
    let before = c.state_hash();
    let n = s.options().len();
    assert!(engine_core::step(&mut c, Response::Pick(vec![n])).is_err());
    assert!(engine_core::step(&mut c, Response::Pick(vec![])).is_err());
    assert_eq!(c.state_hash(), before);
    // The same answer in the original, the loaded game and a clone: the same game.
    let answer = Response::Pick(vec![2]);
    let mut games = [s.st.clone(), loaded, c];
    let mut hashes = Vec::new();
    for g in &mut games {
        let out = engine_core::step(g, answer.clone()).expect("offered");
        let mut events = out.truth;
        // On to the next suspension, passing: the token is attacking P3.
        for _ in 0..50 {
            if g.pending
                .as_ref()
                .is_none_or(|d| d.kind != ChoiceKind::Priority)
                || g.stack.is_empty()
            {
                break;
            }
            events.extend(engine_core::step(g, Response::Pick(vec![0])).unwrap().truth);
        }
        hashes.push((g.state_hash(), format!("{events:?}")));
    }
    assert!(hashes.iter().all(|h| *h == hashes[0]));
    assert!(
        games[0]
            .combat
            .as_ref()
            .unwrap()
            .attackers
            .iter()
            .any(|a| a.defender == P3),
        "the third option: P3"
    );
}

// CR 508.4c (2026-11-06): "A creature that's put onto the battlefield attacking ... isn't
// affected by requirements or restrictions that apply to the declaration of attackers": a
// creature with defender attacks, and the cost to attack a player (CR 508.1d, 508.1h) is not
// paid. CR 508.8: with no creature declared but one put onto the battlefield attacking, the
// declare blockers and combat damage steps are not skipped.
#[test]
fn no_restriction_or_cost_of_the_declaration_applies() {
    let mut sc = scenario(2, &[tax(), rally(), wall_rush()]);
    sc.card(P1, Zone::Battlefield, "Test Tax Wall");
    sc.cards(P0, Zone::Hand, &["Test Rally", "Test Wall Rush"]);
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    // P0 has no creature: nothing is declared.
    drive_until(&mut s, |s| {
        s.kind() == ChoiceKind::Priority && s.st.turn.step == Step::DeclareAttackers
    });
    assert!(attacking(&s).is_empty());
    s.cast("Test Rally").pay();
    settle(&mut s);
    s.cast("Test Wall Rush").pay();
    settle(&mut s);
    let wall =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .find(|&id| s.name(id) == "Test Wall Token")
            .expect("the wall token");
    let soldier = token_ids(&s)[0];
    assert!(attacking(&s).contains(&wall), "defender doesn't stop it");
    assert!(attacking(&s).contains(&soldier));
    assert_eq!(s.count(|e| matches!(e, Event::AttackCost { .. })), 0);
    // Two of P0's four Mountains paid for the spells; nothing else was spent.
    let untapped =
        s.st.zones
            .battlefield
            .iter()
            .filter(|&&id| s.name(id) == "Mountain" && !s.st.object(id).tapped)
            .count();
    assert_eq!(untapped, 2);
    let before = s.st.players[1].life;
    drive_until(&mut s, |s| s.st.turn.step == Step::EndOfCombat);
    assert_eq!(s.st.players[1].life, before - 2, "1 + 1 combat damage");
}

// CR 508.4a, 506.3c (2026-11-06), 802.2: every opponent still in the game is a defending
// player; one who has left is not offered.
#[test]
fn a_player_who_left_is_not_offered() {
    let mut sc = scenario(4, &[hero(), rally()]);
    sc.card(P0, Zone::Battlefield, "Test Vanguard");
    sc.card(P0, Zone::Hand, "Test Rally");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    declare(&mut s, P1);
    // P2 loses and leaves the game (CR 800.4a).
    engine_core::actions::execute(
        &mut s.st,
        engine_core::actions::GameAction::LoseGame {
            player: P2,
            reason: engine_core::events::LossReason::ZeroLife,
        },
    );
    engine_core::actions::execute(
        &mut s.st,
        engine_core::actions::GameAction::LeaveGame { player: P2 },
    );
    s.cast("Test Rally").pay();
    s.pass_all();
    assert!(matches!(s.kind(), ChoiceKind::ChooseDefender { .. }));
    let defenders: Vec<PlayerId> = s
        .options()
        .iter()
        .map(|o| match o {
            OptionDesc::Attack { defender, .. } => *defender,
            o => panic!("{o:?}"),
        })
        .collect();
    assert_eq!(defenders, [P1, P3]);
}

// CR 508.4 (2026-11-06), 506.2: the beginning of combat step is part of the combat phase, so
// a creature put onto the battlefield attacking then is attacking; the declaration that
// follows adds to it and doesn't ask about it.
#[test]
fn in_the_beginning_of_combat_step_it_is_attacking() {
    let mut sc = scenario(2, &[hero(), rush()]);
    let vanguard = sc.card(P0, Zone::Battlefield, "Test Vanguard");
    sc.card(P0, Zone::Hand, "Test Rush");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    drive_until(&mut s, |s| {
        s.kind() == ChoiceKind::Priority && s.st.turn.step == Step::BeginningOfCombat
    });
    s.cast("Test Rush").pay();
    settle(&mut s);
    let token = token_ids(&s)[0];
    assert!(attacking(&s).contains(&token));
    // Declaring attackers: only the Vanguard is asked about.
    drive_until(&mut s, |s| s.kind() == ChoiceKind::DeclareAttackers);
    assert!(s.options().iter().all(|o| match o {
        OptionDesc::Attack { attacker, .. } => *attacker == vanguard,
        _ => true,
    }));
    s.pick(
        "attack",
        |_, o| matches!(o, OptionDesc::Attack { defender, .. } if *defender == P1),
    );
    drive_until(&mut s, |s| {
        s.kind() == ChoiceKind::Priority && s.st.turn.step == Step::DeclareAttackers
    });
    let mut both = attacking(&s);
    both.sort();
    let mut want = vec![vanguard, token];
    want.sort();
    assert_eq!(both, want, "both attack, each once");
    let before = s.st.players[1].life;
    drive_until(&mut s, |s| s.st.turn.step == Step::EndOfCombat);
    assert_eq!(s.st.players[1].life, before - 3);
}

/// "Create a token that's a copy of target creature, except it's tapped and attacking."
fn mirror_charge() -> String {
    card(
        "Test Mirror Charge",
        "R",
        "Instant",
        "A:SP$ CopyPermanent | ValidTgts$ Creature | TgtPrompt$ Select target creature | TokenTapped$ True | TokenAttacking$ True | SpellDescription$ Text.",
    )
}

// CR 508.4, 707.2 (2026-11-06), 614.1a: a token copy put onto the battlefield tapped and
// attacking; a token doubler doubles it, and both copies enter tapped and attacking.
#[test]
fn a_token_copy_enters_attacking_and_its_doubles_too() {
    let mut sc = scenario(2, &[hero(), mirror_charge(), season()]);
    let vanguard = sc.card(P0, Zone::Battlefield, "Test Vanguard");
    sc.card(P0, Zone::Battlefield, "Test Token Season");
    sc.card(P0, Zone::Hand, "Test Mirror Charge");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    declare(&mut s, P1);
    s.cast("Test Mirror Charge").target_object(vanguard).pay();
    settle(&mut s);
    let copies: Vec<ObjectId> =
        s.st.zones
            .battlefield
            .iter()
            .copied()
            .filter(|&id| id != vanguard && s.name(id) == "Test Vanguard")
            .collect();
    assert_eq!(copies.len(), 2, "doubled");
    for c in &copies {
        assert!(s.st.object(*c).tapped);
        assert!(attacking(&s).contains(c));
    }
    assert_eq!(s.count(|e| matches!(e, Event::EnteredAttacking { .. })), 2);
    assert_eq!(
        s.count(|e| matches!(e, Event::AttackerDeclared { .. })),
        1,
        "only the Vanguard was declared"
    );
}

// What each seat is told (D-090): `EnteredAttacking` is public, with the same objects, and
// while the controller chooses, every seat's view says who decides and what kind of decision.
#[test]
fn every_seat_is_told_what_entered_attacking() {
    use engine_core::client::{EventView, Seat};
    let mut sc = scenario(4, &[hero(), rally()]);
    sc.card(P0, Zone::Battlefield, "Test Vanguard");
    sc.card(P0, Zone::Hand, "Test Rally");
    sc.turn(P0, Step::PrecombatMain);
    let start = sc.build();
    let mut s = Script::new(start.clone());
    declare(&mut s, P1);
    s.cast("Test Rally").pay();
    s.pass_all();
    let ChoiceKind::ChooseDefender { attacker } = s.kind() else {
        panic!("{:?}", s.decision())
    };
    for seat in [P1, P2] {
        let v = engine_core::view::player_view(&s.st, seat);
        assert_eq!(
            v.waiting,
            Some((P0, ChoiceKind::ChooseDefender { attacker }))
        );
    }
    s.pick(
        "P3",
        |_, o| matches!(o, OptionDesc::Attack { defender, .. } if *defender == P3),
    );
    settle(&mut s);
    for seat in [Seat::Player(P1), Seat::Player(P3), Seat::Spectator] {
        let theirs = EventView::new(&start, seat).redact(&s.events);
        assert!(
            theirs.iter().any(|e| matches!(
                e,
                Event::EnteredAttacking { attacker: a, defender, planeswalker: None }
                    if *a == attacker && *defender == P3
            )),
            "{seat:?}"
        );
    }
}

/// "This turn, whenever a creature you control attacks, you gain 1 life; whenever one
/// becomes tapped, you gain 10 life; whenever one enters, draw a card" (D-106 delayed
/// abilities with a duration, CR 603.7b).
fn vigil() -> String {
    card(
        "Test Battle Vigil",
        "R",
        "Sorcery",
        "A:SP$ Effect | Triggers$ TrigAttack,TrigTap,TrigEnter | SpellDescription$ Text.\n\
         SVar:TrigAttack:Mode$ Attacks | ValidCard$ Creature.YouCtrl | TriggerZones$ Command | Execute$ TrigGain | TriggerDescription$ Text.\n\
         SVar:TrigGain:DB$ GainLife | Defined$ You | LifeAmount$ 1\n\
         SVar:TrigTap:Mode$ Taps | ValidCard$ Creature.YouCtrl | TriggerZones$ Command | Execute$ TrigGainTen | TriggerDescription$ Text.\n\
         SVar:TrigGainTen:DB$ GainLife | Defined$ You | LifeAmount$ 10\n\
         SVar:TrigEnter:Mode$ ChangesZone | Destination$ Battlefield | ValidCard$ Creature.YouCtrl | TriggerZones$ Command | Execute$ TrigDraw | TriggerDescription$ Text.\n\
         SVar:TrigDraw:DB$ Draw | Defined$ You | NumCards$ 1",
    )
}

// CR 508.4: a creature put onto the battlefield attacking "never 'attacked'" for trigger
// events — a delayed "whenever a creature you control attacks this turn" ability (D-106)
// doesn't trigger for it either; CR 110.5b / 603.2e: it entered tapped, it didn't become
// tapped; but it did enter (603.6a): the "enters" one triggers.
#[test]
fn a_delayed_attacks_ability_does_not_trigger_for_it() {
    let mut sc = scenario(2, &[hero(), rally(), vigil()]);
    sc.card(P0, Zone::Battlefield, "Test Vanguard");
    sc.cards(P0, Zone::Hand, &["Test Rally", "Test Battle Vigil"]);
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    let before = s.st.players[0].life;
    s.cast("Test Battle Vigil").pay();
    settle(&mut s);
    assert_eq!(engine_core::player_view(&s.st, P1).delayed.len(), 3);
    declare(&mut s, P1);
    settle(&mut s);
    assert_eq!(
        s.st.players[0].life,
        before + 11,
        "the Vanguard attacked and became tapped"
    );
    let hand = s.st.zones.list(Zone::Hand, P0).len();
    s.cast("Test Rally").pay();
    settle(&mut s);
    assert_eq!(token_ids(&s).len(), 1);
    assert_eq!(
        s.st.players[0].life,
        before + 11,
        "nothing for the token's attack or tap"
    );
    assert_eq!(
        s.st.zones.list(Zone::Hand, P0).len(),
        hand,
        "it entered: one card drawn (the Rally left the hand)"
    );
}

// D-224. See docs/rules-notes/d224-token-instructions.md.
fn other_tokens(substitute: bool, key: &str) -> String {
    let effect = if substitute {
        "ReplaceToken"
    } else {
        "AddToken | Amount$ 1"
    };
    season().replace(
        "Type$ Amount",
        &format!("Type$ {effect} | TokenScript$ {key}"),
    )
}

#[test]
fn additional_and_substituted_creatures_also_enter_tapped_and_attacking() {
    for replace in [false, true] {
        let effect = other_tokens(replace, "w_1_4_test_wall");
        let mut sc = scenario(2, &[hero(), rally(), effect]);
        sc.card(P0, Zone::Battlefield, "Test Vanguard");
        sc.card(P0, Zone::Battlefield, "Test Token Season");
        sc.card(P0, Zone::Hand, "Test Rally");
        sc.turn(P0, Step::PrecombatMain);
        let mut s = Script::new(sc.build());
        declare(&mut s, P1);
        s.cast("Test Rally").pay();
        settle(&mut s);
        let wall = s.find(P0, Zone::Battlefield, "Test Wall Token").unwrap();
        assert!(s.st.object(wall).tapped);
        assert!(attacking(&s).contains(&wall));
        assert_eq!(
            s.count(|e| matches!(e, Event::EnteredAttacking { .. })),
            if replace { 1 } else { 2 }
        );
    }
}

#[test]
fn other_tokens_share_the_copys_instructions_but_keep_their_own_characteristics() {
    use card_model::Keyword;
    use engine_core::layers::chars;
    for replace in [false, true] {
        let spell = mirror_charge().replace(
            "TokenTapped$ True",
            "AddKeywords$ Flying | PumpKeywords$ Haste | TokenTapped$ True",
        );
        let effect = other_tokens(replace, "w_1_4_test_wall");
        let mut sc = scenario(2, &[hero(), spell, effect]);
        let vanguard = sc.card(P0, Zone::Battlefield, "Test Vanguard");
        sc.card(P0, Zone::Battlefield, "Test Token Season");
        sc.card(P0, Zone::Hand, "Test Mirror Charge");
        sc.turn(P0, Step::PrecombatMain);
        let mut s = Script::new(sc.build());
        declare(&mut s, P1);
        s.cast("Test Mirror Charge").target_object(vanguard).pay();
        settle(&mut s);
        let wall = s.find(P0, Zone::Battlefield, "Test Wall Token").unwrap();
        assert!(s.st.object(wall).tapped);
        assert!(attacking(&s).contains(&wall));
        assert!(s.st.object(wall).copy.is_none());
        assert!(!chars(&s.st, wall).has(Keyword::Flying));
        assert!(chars(&s.st, wall).has(Keyword::Haste));
        assert_eq!(
            s.count(|e| matches!(e, Event::BecameCopy { .. })),
            usize::from(!replace)
        );
        if !replace {
            let copied =
                s.st.zones
                    .battlefield
                    .iter()
                    .copied()
                    .find(|&id| s.st.object(id).copy.is_some())
                    .unwrap();
            assert!(chars(&s.st, copied).has(Keyword::Flying));
            assert!(chars(&s.st, copied).has(Keyword::Haste));
        }
    }
}

#[test]
fn adding_the_copied_template_does_not_merge_it_with_the_copy() {
    use card_model::Keyword;
    use engine_core::layers::chars;
    let spell = mirror_charge().replace(
        "TokenTapped$ True",
        "AddKeywords$ Flying | TokenTapped$ True",
    );
    let effect = other_tokens(false, "w_1_1_test_soldier");
    let mut sc = scenario(2, &[hero(), spell, effect, rally()]);
    sc.card(P0, Zone::Battlefield, "Test Vanguard");
    sc.cards(P0, Zone::Hand, &["Test Mirror Charge", "Test Rally"]);
    sc.card(P0, Zone::Hand, "Test Token Season");
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Forest", "Mountain", "Mountain", "Island"],
    );
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    s.cast("Test Rally").pay();
    settle(&mut s);
    let original = s.find(P0, Zone::Battlefield, "Test Soldier Token").unwrap();
    s.cast("Test Token Season").pay();
    settle(&mut s);
    declare(&mut s, P1);
    s.cast("Test Mirror Charge").target_object(original).pay();
    settle(&mut s);
    let soldiers: Vec<_> = attacking(&s)
        .into_iter()
        .filter(|&id| s.name(id) == "Test Soldier Token")
        .collect();
    assert_eq!(soldiers.len(), 2);
    assert_eq!(
        soldiers
            .iter()
            .filter(|&&id| chars(&s.st, id).has(Keyword::Flying))
            .count(),
        1
    );
}

// D-228. Printed and granted Myriad instances, CR 702.116.
fn knight() -> String {
    card(
        "Test Myriad Knight",
        "2 R",
        "Creature Knight",
        "PT:2/2\nK:Myriad",
    )
}

#[test]
fn myriad_makes_an_independent_choice_for_each_other_opponent_and_one_delayed_exile() {
    let mut sc = scenario(4, &[knight()]);
    let knight = sc.card(P0, Zone::Battlefield, "Test Myriad Knight");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    declare(&mut s, P1);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::Myriad);
    assert_eq!(
        s.options(),
        [
            OptionDesc::Player { player: P2 },
            OptionDesc::Player { player: P3 }
        ]
    );
    let mut loaded = harness::load_json(&harness::save_json(&s.st)).unwrap();
    let before = loaded.state_hash();
    assert!(engine_core::step(&mut loaded, Response::Pick(vec![0, 0])).is_err());
    assert!(engine_core::step(&mut loaded, Response::Pick(vec![2])).is_err());
    assert_eq!(loaded.state_hash(), before);
    let answer = Response::Pick(vec![1]);
    engine_core::step(&mut loaded, answer.clone()).unwrap();
    s.respond(answer);
    assert_eq!(loaded.state_hash(), s.st.state_hash());
    assert!(s.st.stack.is_empty(), "the copy never triggers Myriad");
    let attacks = &s.st.combat.as_ref().unwrap().attackers;
    assert_eq!(attacks.len(), 2);
    assert_eq!(attacks[1].defender, P3);
    let token = attacks[1].attacker;
    assert_eq!(s.name(token), s.name(knight));
    assert!(s.st.object(token).tapped);
    assert_eq!(s.st.delayed.len(), 1);
    assert_eq!(s.st.delayed[0].objects, [token]);
    let before = s.st.player(P3).life;
    drive_until(&mut s, |s| s.st.turn.step == Step::PostcombatMain);
    assert_eq!(s.st.player(P3).life, before - 2);
    assert!(!s.st.objects.contains_key(&token));
    assert!(s.st.zones.battlefield.contains(&knight));
    assert!(s.st.delayed.is_empty());
}

#[test]
fn myriad_uses_the_departed_attackers_copiable_values() {
    let bounce = card(
        "Test Retreat",
        "0",
        "Instant",
        "A:SP$ ChangeZone | ValidTgts$ Creature | Origin$ Battlefield | Destination$ Hand | SpellDescription$ Text.",
    );
    let mut sc = scenario(3, &[knight(), bounce]);
    let old = sc.card(P0, Zone::Battlefield, "Test Myriad Knight");
    sc.counters(old, card_model::CounterKind::PlusOne, 4);
    sc.card(P0, Zone::Hand, "Test Retreat");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    declare(&mut s, P1);
    s.cast("Test Retreat").target_object(old).pass_all();
    assert!(!s.st.objects.contains_key(&old));
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::Myriad);
    s.respond(Response::Pick(vec![0]));
    let copy = attacking(&s)[0];
    assert_eq!(s.name(copy), "Test Myriad Knight");
    assert_eq!(engine_core::layers::chars(&s.st, copy).power, Some(2));
    assert!(s.st.object(copy).counters.is_empty());
    drive_until(&mut s, |s| s.st.turn.step == Step::PostcombatMain);
    assert!(!s.st.objects.contains_key(&copy));
    assert!(s.find(P0, Zone::Hand, "Test Myriad Knight").is_some());
}

#[test]
fn doubled_myriad_copies_choose_separately_and_never_attack_the_wrong_walker() {
    let mut sc = scenario(4, &[knight(), season()]);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Test Myriad Knight", "Test Token Season"],
    );
    let attacked = sc.card(P1, Zone::Battlefield, "Test Sage Walker");
    let other = sc.card(P2, Zone::Battlefield, "Test Sage Walker");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(with_loyalty(sc, &[attacked, other]));
    drive_until(&mut s, |s| s.kind() == ChoiceKind::DeclareAttackers);
    s.pick("attack the first walker", |_,o|matches!(o, OptionDesc::AttackPlaneswalker {planeswalker,..} if *planeswalker==attacked));
    drive_until(&mut s, |s| s.kind() == ChoiceKind::Myriad);
    assert_eq!(
        s.options(),
        [
            OptionDesc::Player { player: P2 },
            OptionDesc::Player { player: P3 }
        ]
    );
    s.respond(Response::Pick(vec![0, 1]));
    for i in 0..2 {
        assert!(matches!(s.kind(), ChoiceKind::ChooseDefender { .. }));
        assert_eq!(s.options().len(), 2);
        assert!(s.options().iter().all(|o| match *o {
            OptionDesc::Attack { defender, .. } => defender == P2,
            OptionDesc::AttackPlaneswalker { planeswalker, .. } => planeswalker == other,
            _ => false,
        }));
        s.respond(Response::Pick(vec![i]));
    }
    let attacks = &s.st.combat.as_ref().unwrap().attackers;
    assert_eq!(attacks.len(), 5);
    assert_eq!(attacks.iter().filter(|a| a.defender == P3).count(), 2);
    assert_eq!(
        attacks
            .iter()
            .filter(|a| a.planeswalker == Some(other))
            .count(),
        1
    );
    assert_eq!(s.st.delayed.len(), 1);
    assert_eq!(s.st.delayed[0].objects.len(), 4);
}

#[test]
fn myriad_adds_one_extra_token_to_the_whole_batch() {
    let extra = other_tokens(false, "w_1_1_test_soldier");
    let mut sc = scenario(4, &[knight(), extra]);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Test Myriad Knight", "Test Token Season"],
    );
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    declare(&mut s, P1);
    s.pass_all().respond(Response::Pick(vec![0, 1]));
    assert!(matches!(s.kind(), ChoiceKind::ChooseDefender { .. }));
    let soldier = token_ids(&s)[0];
    assert_eq!(
        s.options(),
        [
            OptionDesc::Attack {
                attacker: soldier,
                defender: P2
            },
            OptionDesc::Attack {
                attacker: soldier,
                defender: P3
            }
        ]
    );
    s.respond(Response::Pick(vec![1]));
    assert_eq!(token_ids(&s).len(), 1);
    assert_eq!(attacking(&s).len(), 4);
    assert_eq!(s.st.delayed[0].objects.len(), 3);
    drive_until(&mut s, |s| s.st.turn.step == Step::PostcombatMain);
    assert!(!s.st.objects.contains_key(&soldier));
}

#[test]
fn a_granted_instance_and_a_printed_instance_trigger_separately() {
    let gift = card(
        "Test Banner",
        "1",
        "Enchantment",
        "S:Mode$ Continuous | Affected$ Creature.YouCtrl | AddKeyword$ Myriad | Description$ Text.",
    );
    let mut sc = scenario(3, &[knight(), gift]);
    sc.cards(
        P0,
        Zone::Battlefield,
        &["Test Myriad Knight", "Test Banner"],
    );
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    declare(&mut s, P1);
    assert_eq!(s.st.stack.len(), 2);
    for _ in 0..2 {
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::Myriad);
        s.respond(Response::Pick(vec![0]));
    }
    assert_eq!(attacking(&s).len(), 3);
    assert_eq!(s.st.delayed.len(), 2);
    drive_until(&mut s, |s| s.st.turn.step == Step::PostcombatMain);
    assert_eq!(
        s.st.zones
            .battlefield
            .iter()
            .filter(|&&id| s.name(id) == "Test Myriad Knight")
            .count(),
        1
    );
}

#[test]
fn no_myriad_copy_when_declined_or_only_one_opponent_remains() {
    for players in [2, 3] {
        let mut sc = scenario(players, &[knight()]);
        sc.card(P0, Zone::Battlefield, "Test Myriad Knight");
        sc.turn(P0, Step::PrecombatMain);
        let mut s = Script::new(sc.build());
        declare(&mut s, P1);
        s.pass_all();
        if players == 3 {
            assert_eq!(s.kind(), ChoiceKind::Myriad);
            s.respond(Response::Pick(vec![]));
        }
        assert_eq!(attacking(&s).len(), 1);
        assert!(s.st.delayed.is_empty());
    }
}

#[test]
fn no_inferred_amount_or_condition_for_a_myriad_keyword() {
    for k in ["Myriad:3", "Myriad:Optional"] {
        let bad = knight().replace("K:Myriad", &format!("K:{k}"));
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn exception_myriad_is_copied_but_temporary_myriad_is_not() {
    let clone = card(
        "Test Flood Knight",
        "0",
        "Creature Knight",
        "PT:0/0\nK:ETBReplacement:Copy:Become:Optional\nSVar:Become:DB$ Clone | Choices$ Creature | AddKeywords$ Myriad & Haste | AddTypes$ Artifact | NonLegendary$ True",
    );
    let spell = card(
        "Test Rallying Horn",
        "0",
        "Sorcery",
        "A:SP$ GainControl | ValidTgts$ Creature | LoseControl$ EOT | Untap$ True | AddKWs$ Haste & Myriad | SpellDescription$ Text.",
    );
    for permanent in [false, true] {
        let mut sc = scenario(3, &[hero(), clone.clone(), spell.clone()]);
        let hero = sc.card(P1, Zone::Battlefield, "Test Vanguard");
        let name = if permanent {
            "Test Flood Knight"
        } else {
            "Test Rallying Horn"
        };
        sc.card(P0, Zone::Hand, name);
        sc.turn(P0, Step::PrecombatMain);
        let mut s = Script::new(sc.build());
        s.cast(name);
        if permanent {
            s.pass_all()
                .pick("copy", |_, o| *o == OptionDesc::Card { card: hero });
        } else {
            s.target_object(hero).pass_all();
        }
        declare(&mut s, P1);
        s.pass_all();
        assert_eq!(s.kind(), ChoiceKind::Myriad);
        s.respond(Response::Pick(vec![0]));
        let token = attacking(&s)[1];
        let c = engine_core::layers::chars(&s.st, token);
        assert_eq!(c.is(card_model::CardType::Artifact), permanent);
        assert_eq!(c.has(card_model::Keyword::Haste), permanent);
        assert_eq!(!c.abilities.is_empty(), permanent);
        assert_eq!(c.power, Some(2));
    }
}

#[test]
fn an_unambiguous_player_damage_trigger_retains_its_scope() {
    for recipient in ["a player", "an opponent"] {
        let script = format!(
            "Name:Test Signal\nManaCost:2 U\nTypes:Creature Snake\nPT:2/3\nK:Myriad\n\
            T:Mode$ DamageDone | ValidSource$ Card.Self | ValidTarget$ Player.Opponent | CombatDamage$ True | Execute$ Look | TriggerDescription$ Whenever CARDNAME deals combat damage to {recipient}, draw a card.\n\
            SVar:Look:DB$ Draw\nOracle:Myriad\\nWhenever this creature deals combat damage to {recipient}, draw a card."
        );
        let cat = forge_test_catalog(&[&script], &TOKENS);
        let text =
            card_model::describe::rules_text_in(cat.get(cat.find("Test Signal").unwrap()), &|_| {
                None
            })
            .join(" ");
        assert!(
            text.contains(&format!("deals combat damage to {recipient},")),
            "{text}"
        );
    }
}
// D-1681. The defending player belongs to each attacker.
fn scout() -> String {
    card(
        "Test Dune Scout",
        "3 W",
        "Creature Scout",
        "PT:1/2\nK:Myriad\n\
        S:Mode$ Continuous | AffectedDefined$ Self | Affected$ Creature.attacking | AddPower$ Amount | Description$ Text.\n\
        SVar:Amount:Count$Valid Land.DefenderCtrl",
    )
}

#[test]
fn each_copy_sees_its_own_defender_and_recounts_live_lands() {
    use engine_core::layers::chars;
    let quake = card(
        "Test Sinkhole",
        "R",
        "Instant",
        "A:SP$ Destroy | ValidTgts$ Land | SpellDescription$ Destroy target land.",
    );
    let mut sc = scenario(3, &[scout(), quake]);
    let scout = sc.card(P0, Zone::Battlefield, "Test Dune Scout");
    sc.card(P0, Zone::Hand, "Test Sinkhole");
    sc.card(P1, Zone::Battlefield, "Forest");
    sc.cards(P2, Zone::Battlefield, &["Forest"; 2]);
    let land = sc.card(P2, Zone::Battlefield, "Forest");
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(sc.build());
    assert_eq!(chars(&s.st, scout).power, Some(1));
    declare(&mut s, P1);
    assert_eq!(chars(&s.st, scout).power, Some(2));
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::Myriad);
    s.respond(Response::Pick(vec![0]));
    let copy = attacking(&s)[1];
    assert_eq!(chars(&s.st, copy).power, Some(4));
    s.cast("Test Sinkhole").target_object(land).pay();
    settle(&mut s);
    assert_eq!(chars(&s.st, copy).power, Some(3));
    assert_eq!(chars(&s.st, scout).power, Some(2));
    drive_until(&mut s, |s| s.st.turn.step == Step::PostcombatMain);
    assert_eq!(s.st.player(P1).life, 38);
    assert_eq!(s.st.player(P2).life, 37);
    assert_eq!(chars(&s.st, scout).power, Some(1));
}

#[test]
fn attacking_a_walker_uses_its_controller() {
    let mut sc = scenario(3, &[scout()]);
    let scout = sc.card(P0, Zone::Battlefield, "Test Dune Scout");
    let walker = sc.card(P1, Zone::Battlefield, "Test Sage Walker");
    sc.cards(P1, Zone::Battlefield, &["Forest"; 2]);
    sc.turn(P0, Step::PrecombatMain);
    let mut s = Script::new(with_loyalty(sc, &[walker]));
    drive_until(&mut s, |s| s.kind() == ChoiceKind::DeclareAttackers);
    s.pick("attack the walker",|_,o|matches!(o,OptionDesc::AttackPlaneswalker{planeswalker,..} if *planeswalker == walker));
    drive_until(&mut s, |s| s.kind() == ChoiceKind::Myriad);
    assert_eq!(engine_core::layers::chars(&s.st, scout).power, Some(3));
}

#[test]
fn defender_count_needs_the_source_attacking() {
    let cat = forge_test_catalog(&[&scout()], &TOKENS);
    let text =
        card_model::describe::rules_text(cat.get(cat.find("Test Dune Scout").unwrap())).join(" ");
    assert!(
        text.contains("attacking")
            && text.contains("+1/+0 for each land defending player controls"),
        "{text}"
    );
    for bad in [
        scout().replace("Creature.attacking", "Creature"),
        scout().replace("AffectedDefined$ Self | ", ""),
        scout().replace("Land.DefenderCtrl", "Land.DefenderCtrl+Snow"),
        scout().replace("DefenderCtrl", "DefenderCtrlForRemembered"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
