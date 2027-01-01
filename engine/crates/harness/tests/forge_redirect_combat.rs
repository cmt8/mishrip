//! D-1569. See docs/rules-notes/d1569-redirect-combat.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Primitive, Response, player_view,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Canyon Feint";
const FEINT: &str = "Name:Test Canyon Feint\nManaCost:0\nTypes:Instant\n\
A:SP$ RemoveFromCombat | Defined$ Valid Creature.attacking | ActivationPhases$ Declare Blockers | OpponentTurn$ True | RememberRemovedFromCombat$ True | SubAbility$ Stand | SpellDescription$ Text.\n\
SVar:Stand:DB$ Untap | Defined$ Remembered | SubAbility$ Again\n\
SVar:Again:DB$ AddPhase | ExtraPhase$ Combat | AfterPhase$ EndCombat | SubAbility$ Begin\n\
SVar:Begin:DB$ DelayedTrigger | Mode$ Phase | Phase$ BeginCombat | Execute$ Restrict | Static$ True\n\
SVar:Restrict:DB$ Effect | RememberObjects$ Remembered | StaticAbilities$ Limit,Compel | SubAbility$ Done | Duration$ UntilEndOfCombat\n\
SVar:Done:DB$ Cleanup | ClearRemembered$ True\n\
SVar:Limit:Mode$ CantAttack | ValidCard$ Creature.IsRemembered | Target$ You,Planeswalker.YouCtrl | Description$ Text.\n\
SVar:Compel:Mode$ MustAttack | ValidCreature$ Creature.IsRemembered\nOracle:Text.";
const FOX: &str = "Name:Test Canyon Fox\nManaCost:1\nTypes:Creature Fox\nPT:2/2\nOracle:";
const WALKER: &str = "Name:Test Canyon Sage\nManaCost:4\nTypes:Legendary Planeswalker Ajani\nLoyalty:5\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const SIEGE: &str = "Name:Test Canyon Siege\nManaCost:3\nTypes:Battle Siege\nDefense:3\nAlternateMode:DoubleFaced\nOracle:Text.\n\nALTERNATE\n\nName:Test Canyon Warden\nManaCost:no cost\nColors:blue\nTypes:Creature Giant\nPT:4/4\nOracle:";
const TAX: &str = "Name:Test Canyon Toll\nManaCost:2\nTypes:Enchantment\nS:Mode$ CantAttackUnless | ValidCard$ Creature | Target$ You | Cost$ 2 | Description$ Text.\nOracle:Text.";
fn scene(players: u8) -> (Scenario, ObjectId) {
    let mut sc = Scenario::new(
        GameConfig::commander(players),
        forge_test_catalog(&[FEINT, FOX, WALKER, SIEGE, TAX], &[]),
        1569,
    );
    sc.turn(A, Step::BeginningOfCombat);
    for p in 0..players {
        sc.library(PlayerId(p), "Forest", 5);
    }
    let fox = sc.card(A, Battlefield, "Test Canyon Fox");
    sc.cards(B, Hand, &[NAME, NAME]);
    sc.card(A, Hand, NAME);
    (sc, fox)
}
fn attack(id: ObjectId, defender: PlayerId) -> OptionDesc {
    OptionDesc::Attack {
        attacker: id,
        defender,
    }
}
fn start(s: &mut Script, id: ObjectId) {
    let text = rules_text(s.st.card_def(s.find(B, Hand, NAME).unwrap())).join(" ");
    assert!(
        text.contains("declare blockers")
            && text.contains("opponent's turn")
            && text.contains("attacks that combat if able"),
        "{text}"
    );
    s.pass();
    assert!(!s.can_cast(NAME));
    s.pass().pass_all();
    s.pick("attack B", |_, o| *o == attack(id, B));
}
fn redirect(s: &mut Script) {
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::DeclareBlockers);
    assert!(!s.can_cast(NAME));
    s.pass();
    assert!(s.can_cast(NAME));
    s.cast(NAME).pass_all();
    assert!(s.st.combat.as_ref().unwrap().attackers.is_empty());
}
fn next_combat(s: &mut Script) {
    for _ in 0..8 {
        if s.st.turn.step == Step::BeginningOfCombat {
            return;
        }
        s.pass_all();
    }
    panic!("missed the next combat");
}

#[test]
fn the_same_group_must_attack_elsewhere_and_other_creatures_can_still_attack_you() {
    let (mut sc, id) = scene(3);
    let other = sc.card(A, Battlefield, "Test Canyon Fox");
    let pw = sc.card(B, Battlefield, "Test Canyon Sage");
    sc.counters(pw, CounterKind::LOYALTY, 5);
    let mut s = Script::new(sc.build());
    start(&mut s, id);
    s.respond(Response::Pick(vec![]));
    assert!(s.st.object(id).tapped);
    redirect(&mut s);
    let v = player_view(&s.st, B);
    assert_eq!(
        v.phases.pending[0].redirected.as_ref().unwrap().attackers,
        [id]
    );
    assert!(!s.st.object(id).tapped);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        next_combat(g);
        assert!(g.st.stack.is_empty());
        assert_eq!(g.st.player(B).life, 40);
        g.pass_all();
        assert_eq!(g.kind(), ChoiceKind::DeclareAttackers);
        assert_eq!(g.decision().prim, Primitive::PickN { min: 1, max: 1 });
        assert_eq!(g.options(), [attack(id, C)]);
        g.respond(Response::Pick(vec![0]));
        assert_eq!(g.decision().prim, Primitive::PickN { min: 0, max: 1 });
        assert!(g.options().contains(&attack(other, B)));
        assert!(g.options().contains(&OptionDesc::AttackPlaneswalker {
            attacker: other,
            planeswalker: pw
        }));
        g.respond(Response::Pick(vec![]));
        for _ in 0..8 {
            if g.st.turn.step == Step::PostcombatMain {
                break;
            }
            g.pass_all();
        }
        assert_eq!(g.st.turn.step, Step::PostcombatMain);
        assert_eq!(g.st.player(C).life, 38);
        assert!(g.st.turn.phases.redirected.is_none());
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn a_newer_grant_cannot_consume_an_earlier_ones_restrictions() {
    let (sc, id) = scene(3);
    let mut s = Script::new(sc.build());
    start(&mut s, id);
    redirect(&mut s);
    s.pass().cast(NAME).pass_all();
    assert_eq!(s.st.turn.phases.pending.len(), 2);
    next_combat(&mut s);
    s.pass_all();
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
    assert!(s.options().contains(&attack(id, B)));
    s.respond(Response::Pick(vec![]));
    next_combat(&mut s);
    s.pass_all();
    assert_eq!(s.options(), [attack(id, C)]);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
}

#[test]
fn a_battle_protected_by_the_caster_is_a_distinct_destination() {
    let (mut sc, id) = scene(2);
    let battle = sc.card(A, Battlefield, "Test Canyon Siege");
    sc.counters(battle, CounterKind::DEFENSE, 3);
    let mut s = Script::new(sc.build());
    if matches!(s.kind(), ChoiceKind::ChooseProtector { .. }) {
        s.pick("B protects", |_, o| *o == OptionDesc::Player { player: B });
    }
    start(&mut s, id);
    redirect(&mut s);
    next_combat(&mut s);
    s.pass_all();
    assert_eq!(
        s.options(),
        [OptionDesc::AttackBattle {
            attacker: id,
            battle
        }]
    );
    assert_eq!(s.decision().prim, Primitive::PickN { min: 1, max: 1 });
}

#[test]
fn a_tax_is_still_optional_when_the_only_destination_has_a_cost() {
    let (mut sc, id) = scene(3);
    sc.card(C, Battlefield, "Test Canyon Toll");
    sc.cards(A, Battlefield, &["Forest", "Forest"]);
    let mut s = Script::new(sc.build());
    start(&mut s, id);
    redirect(&mut s);
    next_combat(&mut s);
    s.pass_all();
    assert_eq!(s.options(), [attack(id, C)]);
    assert_eq!(s.decision().prim, Primitive::PickN { min: 0, max: 1 });
}

#[test]
fn reject_partial_restrictions_wrong_windows_or_a_real_delayed_trigger() {
    for bad in [
        FEINT.replace("Declare Blockers", "Declare Attackers"),
        FEINT.replace("You,Planeswalker.YouCtrl", "You"),
        FEINT.replace("Static$ True", "Static$ False"),
        FEINT.replace("UntilEndOfCombat", "UntilEndOfTurn"),
        FEINT.replace("Creature.IsRemembered", "Creature"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
