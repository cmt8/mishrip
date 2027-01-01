//! D-2450. CR 115.1c–d, 405.2, 601.2c, 603.2c, 603.2e and 707.10.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, testing::Scenario, turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const GUARD: &str = "Trial Scribe";
const WATCH: &str = "Name:Trial Scribe
ManaCost:1
Types:Creature Wizard
PT:1/4
T:Mode$ BecomesTarget | ValidSource$ Ability.YouCtrl | ValidTarget$ Player,Permanent | ActivationLimit$ 1 | TriggerZones$ Battlefield | Execute$ Look | TriggerDescription$ Text.
SVar:Look:DB$ Draw
Oracle:Track each target of an ability you control.";
const BELL: &str = "Name:Trial Bell\nManaCost:1\nTypes:Artifact\nA:AB$ DealDamage | Cost$ T | NumDmg$ 1 | ValidTgts$ Any | SpellDescription$ Text.\nOracle:Text.";
const PAIR: &str = "Name:Trial Pair\nManaCost:1\nTypes:Artifact
A:AB$ DealDamage | Cost$ T | NumDmg$ 1 | ValidTgts$ Any | SubAbility$ Again | SpellDescription$ Text.
SVar:Again:DB$ DealDamage | NumDmg$ 1 | ValidTgts$ Any
Oracle:Text.";
const ENTER: &str = "Name:Trial Spark\nManaCost:0\nTypes:Artifact
T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Look | TriggerDescription$ Text.
SVar:Look:DB$ DealDamage | NumDmg$ 1 | ValidTgts$ Any
Oracle:Text.";
const STOP: &str = "Name:Trial Hush\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Activated | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const HIT: &str = "Name:Trial Bolt\nManaCost:0\nTypes:Instant\nA:SP$ DealDamage | NumDmg$ 1 | ValidTgts$ Any | SpellDescription$ Text.\nOracle:Text.";
const LOCK: &str = "Name:Trial Lock\nManaCost:1\nTypes:Artifact\nA:AB$ Counter | Cost$ T | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const EXILE: &str = "Name:Trial Vacuum\nManaCost:1\nTypes:Artifact\nA:AB$ ChangeZone | Cost$ T | Origin$ Graveyard | Destination$ Exile | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
const COPY: &str = "Name:Trial Lens\nManaCost:1\nTypes:Artifact
T:Mode$ AbilityCast | ValidActivatingPlayer$ You | ValidSA$ SpellAbility.!ManaAbility | TriggerZones$ Battlefield | Execute$ Echo | OptionalDecider$ You | TriggerDescription$ Text.
SVar:Echo:AB$ CopySpellAbility | Cost$ 1 | Defined$ TriggeredSpellAbility | MayChooseTarget$ True
Oracle:Whenever you activate an ability, if it isn't a mana ability, you may pay {1}. If you do, copy that ability. You may choose new targets for the copy.";
fn base(watch: &str) -> Scenario {
    assert_eq!(forge_test_blockers(watch), Vec::<String>::new());
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[watch, BELL, PAIR, ENTER, STOP, HIT, LOCK, EXILE, COPY],
            &[],
        ),
        2450,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 10);
    }
    sc
}
fn scene(watch: &str) -> Scenario {
    let mut sc = base(watch);
    sc.card(A, Battlefield, GUARD);
    sc
}
#[test]
fn activated_ability_targeting_the_other_player_draws_first_even_if_countered() {
    let mut sc = scene(WATCH);
    sc.cards(A, Battlefield, &["Trial Bell", "Trial Pair"]);
    sc.card(A, Hand, "Trial Hush");
    let mut s = Script::new(sc.build());
    let id = s.find(A, Battlefield, GUARD).unwrap();
    let desc = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        desc.contains("player or permanent")
            && desc.contains("ability you control")
            && desc.contains("only once each turn"),
        "{desc}"
    );
    s.activate("Trial Bell").target_player(B).pay();
    assert_eq!(s.st.stack.len(), 2);
    let ability = s.st.stack[0].id;
    let mut copy = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut copy] {
        g.cast("Trial Hush")
            .target_object(ability)
            .pass_all()
            .pass_all();
        assert!(g.st.stack.is_empty());
        assert_eq!(g.st.player(A).drawn_this_turn, 1);
        assert_eq!(g.st.player(B).life, 40);
        g.activate("Trial Pair")
            .target_object(id)
            .target_player(A)
            .pay()
            .pass_all();
        assert_eq!(g.st.object(id).damage_marked, 1);
        assert_eq!(g.st.player(A).drawn_this_turn, 1);
    }
    assert_eq!(copy.st.state_hash(), s.st.state_hash());
}
#[test]
fn triggered_ability_targeting_an_opposing_permanent_draws_before_damage() {
    let mut sc = scene(WATCH);
    sc.card(A, Hand, "Trial Spark");
    let other = sc.card(B, Battlefield, GUARD);
    let mut s = Script::new(sc.build());
    s.cast("Trial Spark").pass_all().target_object(other);
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all();
    assert_eq!(s.st.player(A).drawn_this_turn, 1);
    assert_eq!(s.st.player(B).drawn_this_turn, 0);
    assert_eq!(s.st.object(other).damage_marked, 0);
    s.pass_all();
    assert_eq!(s.st.object(other).damage_marked, 1);
}
#[test]
fn spells_opposing_abilities_and_abilities_targeting_only_cards_or_spells_leave_the_limit_unused() {
    let mut sc = scene(WATCH);
    sc.cards(
        A,
        Battlefield,
        &["Trial Lock", "Trial Vacuum", "Trial Pair"],
    );
    sc.card(B, Battlefield, "Trial Bell");
    sc.card(A, Hand, "Trial Bolt");
    let mut s = Script::new(sc.build());
    s.cast("Trial Bolt").target_player(B);
    let spell = s.st.stack[0].id;
    s.activate("Trial Lock")
        .target_object(spell)
        .pay()
        .pass_all();
    let card = s.find(A, Graveyard, "Trial Bolt").unwrap();
    s.activate("Trial Vacuum")
        .target_object(card)
        .pay()
        .pass_all();
    s.pass()
        .activate("Trial Bell")
        .target_player(A)
        .pay()
        .pass_all();
    assert!(s.st.stack.is_empty());
    assert_eq!(s.st.player(A).drawn_this_turn, 0);
    let id = s.find(A, Battlefield, GUARD).unwrap();
    s.activate("Trial Pair")
        .target_object(id)
        .target_player(A)
        .pay();
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    assert_eq!(s.st.player(A).drawn_this_turn, 1);
}
#[test]
fn without_the_limit_count_each_player_and_permanent_only_once_per_ability() {
    let repeated = WATCH.replace("ActivationLimit$ 1 | ", "");
    for same in [true, false] {
        for player in [true, false] {
            let mut sc = scene(&repeated);
            sc.card(A, Battlefield, "Trial Pair");
            let mut s = Script::new(sc.build());
            let id = s.find(A, Battlefield, GUARD).unwrap();
            s.activate("Trial Pair");
            if player {
                s.target_player(A);
            } else {
                s.target_object(id);
            }
            if player == same {
                s.target_player(A);
            } else {
                s.target_object(id);
            }
            s.pay();
            if !same {
                assert_eq!(s.kind(), ChoiceKind::OrderTriggers);
                s.respond(Response::Order(vec![0, 1])).pass_all();
            }
            s.pass_all().pass_all();
            assert_eq!(s.st.player(A).drawn_this_turn, if same { 1 } else { 2 });
        }
    }
}
#[test]
fn unknown_player_and_ability_filters_remain_blocked() {
    for bad in [
        WATCH.replace("YouCtrl", "OppCtrl"),
        WATCH.replace("Player,Permanent", "Player,Creature"),
        WATCH.replace("ActivationLimit$ 1", "ActivationLimit$ 2"),
        WATCH.replace("ActivationLimit$ 1", "FirstTime$ True"),
        WATCH.replace("Ability.YouCtrl", "Activated.YouCtrl"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn an_ability_copy_has_its_own_targets_even_when_the_original_ability_was_earlier() {
    let flash = WATCH
        .replace("ManaCost:1", "ManaCost:0")
        .replace("PT:1/4", "PT:1/4\nK:Flash");
    let mut sc = base(&flash);
    sc.cards(A, Battlefield, &["Trial Bell", "Trial Lens", "Island"]);
    sc.card(A, Hand, GUARD);
    let mut s = Script::new(sc.build());
    s.activate("Trial Bell").target_player(B).pay();
    s.cast(GUARD).pass_all().pass_all();
    assert_eq!(s.kind(), ChoiceKind::PayUnlessCost);
    s.pick("pay", |_, o| *o == OptionDesc::Accept)
        .pay()
        .target_player(A);
    assert_eq!(s.st.stack.len(), 3);
    s.pass_all();
    assert_eq!(s.st.player(A).drawn_this_turn, 1);
    s.pass_all().pass_all();
    assert_eq!((s.st.player(A).life, s.st.player(B).life), (39, 39));
}

#[test]
fn once_each_turn_refreshes_even_on_an_opponents_turn() {
    let mut sc = scene(WATCH);
    sc.cards(A, Battlefield, &["Trial Bell", "Trial Bell"]);
    let mut s = Script::new(sc.build());
    s.activate("Trial Bell")
        .target_player(B)
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(A).drawn_this_turn, 1);
    for _ in 0..42 {
        if s.st.turn.active == B && s.who() == A {
            break;
        }
        match s.kind() {
            ChoiceKind::DeclareAttackers => s.respond(Response::Pick(vec![])),
            _ => s.pass(),
        };
    }
    assert_eq!(s.st.turn.active, B);
    s.activate("Trial Bell").target_player(B).pay();
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all().pass_all();
    assert_eq!(s.st.player(A).drawn_this_turn, 1);
}
