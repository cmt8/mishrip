//! D-424. See docs/rules-notes/d424-counter-sources.md.
use card_model::{CounterKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FIELD:&str="Name:Test Uneven Scales
ManaCost:0
Types:Enchantment
R:Event$ AddCounter | ActiveZones$ Battlefield | ValidSource$ You | ValidObject$ Permanent.inZoneBattlefield,Player | ReplaceWith$ More | Description$ Text.
SVar:More:DB$ ReplaceCounter | ValidSource$ You | Amount$ X
SVar:X:ReplaceCount$CounterNum/Twice
R:Event$ AddCounter | ActiveZones$ Battlefield | ValidSource$ Opponent | ValidObject$ Permanent.inZoneBattlefield,Player | ReplaceWith$ Less | Description$ Text.
SVar:Less:DB$ ReplaceCounter | ValidSource$ Opponent | Amount$ Y
SVar:Y:ReplaceCount$CounterNum/HalfDown
Oracle:Text.";
const PLUS:&str="Name:Test Quiet Growth
ManaCost:0
Types:Enchantment
R:Event$ AddCounter | ActiveZones$ Battlefield | ValidSource$ You | ValidObject$ Creature.YouCtrl+inZoneBattlefield,Planeswalker.YouCtrl+inZoneBattlefield,You | ReplaceWith$ More | Description$ Text.
SVar:More:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ X
SVar:X:ReplaceCount$CounterNum/Plus.1
Oracle:Text.";
const CLASS:&str="Name:Test Summer School
ManaCost:0
Types:Enchantment Class
K:Class:2:0:AddStaticAbility$ Shield
SVar:Shield:Mode$ Continuous | Affected$ Permanent.YouCtrl+HasCounters | AddKeyword$ Ward:1 | Description$ Text.
K:Class:3:0:AddReplacementEffect$ Gift
SVar:Gift:Event$ AddCounter | ActiveZones$ Battlefield | ValidSource$ You | ValidObject$ Permanent.inZoneBattlefield,Player | ReplaceWith$ More | Description$ Text.
SVar:More:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ X
SVar:X:ReplaceCount$CounterNum/Twice
Oracle:Text.";
const BODY: &str =
    "Name:Test Quiet Cat\nManaCost:0\nTypes:Creature Cat\nPT:2/3\nK:Vanishing:3\nOracle:Text.";
const WALKER: &str = "Name:Test Quiet Walker\nManaCost:0\nTypes:Legendary Planeswalker Ajani\nLoyalty:3\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const GIFT: &str = "Name:Test Glass Beads\nManaCost:0\nTypes:Instant\nA:SP$ PutCounter | ValidTgts$ Permanent | CounterType$ TIME | CounterNum$ 3 | SpellDescription$ Text.\nOracle:Text.";
const POISON: &str = "Name:Test Rainfall\nManaCost:0\nTypes:Instant\nA:SP$ Poison | ValidTgts$ Player | Num$ 3 | SpellDescription$ Text.\nOracle:Text.";
const GROW: &str = "Name:Test Dark Water\nManaCost:0\nTypes:Instant\nA:SP$ Proliferate | SpellDescription$ Text.\nOracle:Text.";
const FIELD_NAME: &str = "Test Uneven Scales";
const BONUS: &str = "Test Quiet Growth";
const CAT: &str = "Test Quiet Cat";
const PW: &str = "Test Quiet Walker";
fn scene(field: &str, active: PlayerId) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[field, PLUS, CLASS, BODY, WALKER, GIFT, POISON, GROW], &[]),
        424,
    );
    sc.turn(active, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 15);
    }
    sc
}
fn time(s: &Script, id: ObjectId) -> u32 {
    s.st.object(id).counters_of(CounterKind::TIME)
}
fn poison(s: &Script, p: PlayerId) -> u32 {
    s.st.player(p).counters_of(CounterKind::POISON)
}
#[test]
fn cr_122_6a_counts_the_placing_player_independently_from_both_recipients() {
    for (actor, n) in [(A, 6), (B, 1)] {
        for target in [A, B] {
            let mut sc = scene(FIELD, actor);
            let field = sc.card(A, Battlefield, FIELD_NAME);
            let cat = sc.card(target, Battlefield, CAT);
            sc.cards(actor, Hand, &["Test Glass Beads", "Test Rainfall"]);
            let mut s = Script::new(sc.build());
            let text = rules_text(s.st.card_def(field)).join(" ");
            assert!(
                text.contains("an opponent would put")
                    && text.contains("half that many")
                    && text.contains("rounded down"),
                "{text}"
            );
            s.cast("Test Glass Beads")
                .target_object(cat)
                .pay()
                .pass_all();
            assert_eq!(time(&s, cat), n);
            s.cast("Test Rainfall")
                .target_player(target)
                .pay()
                .pass_all();
            assert_eq!(poison(&s, target), n);
        }
    }
}
#[test]
fn cr_107_7_applies_to_starting_loyalty_and_the_cost_of_a_loyalty_ability() {
    for (actor, field, first, second) in [
        (A, FIELD_NAME, 6, 8),
        (B, FIELD_NAME, 1, 1),
        (A, BONUS, 4, 6),
        (B, BONUS, 3, 4),
    ] {
        let mut sc = scene(FIELD, actor);
        sc.card(A, Battlefield, field);
        sc.card(actor, Hand, PW);
        let mut s = Script::new(sc.build());
        s.cast(PW).pay().pass_all();
        let walker = s.find(actor, Battlefield, PW).unwrap();
        assert_eq!(s.st.object(walker).counters_of(CounterKind::LOYALTY), first);
        s.activate(PW);
        assert_eq!(
            s.st.object(walker).counters_of(CounterKind::LOYALTY),
            second
        );
        s.pass_all();
        assert_eq!(s.st.player(actor).life, 42);
    }
}
#[test]
fn cr_614_12_the_entry_replacement_uses_the_prospective_controllers_permanent() {
    for (actor, n) in [(A, 6), (B, 1)] {
        let mut sc = scene(FIELD, actor);
        sc.card(A, Battlefield, FIELD_NAME);
        sc.card(actor, Hand, CAT);
        let mut s = Script::new(sc.build());
        s.cast(CAT).pay().pass_all();
        assert_eq!(time(&s, s.find(actor, Battlefield, CAT).unwrap()), n);
    }
}
#[test]
fn filters_the_type_and_controller_of_the_recipient_and_checks_player_separately() {
    for (actor, target, n) in [(A, A, 4), (A, B, 3), (B, A, 3), (B, B, 3)] {
        let mut sc = scene(FIELD, actor);
        let field = sc.card(A, Battlefield, BONUS);
        let cat = sc.card(target, Battlefield, CAT);
        sc.cards(
            actor,
            Hand,
            &["Test Glass Beads", "Test Glass Beads", "Test Rainfall"],
        );
        let mut s = Script::new(sc.build());
        s.cast("Test Glass Beads")
            .target_object(cat)
            .pay()
            .pass_all();
        assert_eq!(time(&s, cat), n);
        s.cast("Test Rainfall")
            .target_player(target)
            .pay()
            .pass_all();
        assert_eq!(poison(&s, target), n);
        s.cast("Test Glass Beads")
            .target_object(field)
            .pay()
            .pass_all();
        assert_eq!(time(&s, field), 3);
    }
}
#[test]
fn cr_701_34a_proliferation_applies_to_each_kind_and_rounds_a_single_counter_down_to_none() {
    for (actor, n) in [(A, 3), (B, 1)] {
        let mut sc = scene(FIELD, actor);
        sc.card(A, Battlefield, FIELD_NAME);
        let cat = sc.card(B, Battlefield, CAT);
        for k in [CounterKind::TIME, CounterKind::PlusOne] {
            sc.counters(cat, k, 1);
        }
        sc.card(actor, Hand, "Test Dark Water");
        let mut st = sc.build();
        for k in [CounterKind::POISON, CounterKind::ENERGY] {
            st.players[B.index()].counters.insert(k, 1);
        }
        let mut s = Script::new(st);
        s.cast("Test Dark Water").pay().pass_all();
        assert_eq!(s.kind(), ChoiceKind::Proliferate);
        s.respond(Response::Pick(vec![0, 1]));
        assert_eq!(time(&s, cat), n);
        assert_eq!(s.st.object(cat).counters_of(CounterKind::PlusOne), n);
        assert_eq!(poison(&s, B), n);
        assert_eq!(s.st.player(B).counters_of(CounterKind::ENERGY), n);
    }
}
#[test]
fn cr_616_1_the_recipient_can_order_player_replacements_after_reloading() {
    for (first, n) in [(FIELD_NAME, 7), (BONUS, 8)] {
        let mut sc = scene(FIELD, A);
        sc.cards(A, Battlefield, &[FIELD_NAME, BONUS]);
        sc.card(A, Hand, "Test Rainfall");
        let mut s = Script::new(sc.build());
        s.cast("Test Rainfall").target_player(A).pay().pass_all();
        assert_eq!(s.kind(), ChoiceKind::ChooseReplacement);
        assert_eq!(s.who(), A);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut saved] {
            g.pick(
                "replacement",
                |s, o| matches!(o,OptionDesc::Replacement{source,..} if s.name(*source)==first),
            );
            assert_eq!(poison(g, A), n);
        }
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn level_three_grants_the_replacement() {
    for (level, n) in [(1, 3), (2, 3), (3, 6)] {
        let mut sc = scene(FIELD, A);
        sc.card(A, Battlefield, "Test Summer School");
        sc.card(A, Hand, "Test Rainfall");
        let mut s = Script::new(sc.build());
        for _ in 1..level {
            s.activate("Test Summer School").pay().pass_all();
        }
        s.cast("Test Rainfall").target_player(B).pay().pass_all();
        assert_eq!(poison(&s, B), n);
    }
}
#[test]
fn reject_inconsistent_source_filters_and_unsupported_recipients() {
    for bad in [
        FIELD.replace(
            "DB$ ReplaceCounter | ValidSource$ You",
            "DB$ ReplaceCounter | ValidSource$ Opponent",
        ),
        FIELD.replace("inZoneBattlefield", "inZoneGraveyard"),
        FIELD.replace("ValidObject$", "ValidCard$"),
        FIELD.replace("Permanent.inZoneBattlefield", "Permanent"),
        FIELD.replace("ValidSource$ Opponent", "ValidSource$ Player.Active"),
        PLUS.replace("ChooseCounter$ True", "ChooseCounter$ Unknown"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
#[test]
fn typed_permanent_only_replacements_do_not_modify_player_counters() {
    for object in ["ValidCard", "ValidObject"] {
        let script = FIELD
            .split("R:Event$ AddCounter | ActiveZones$ Battlefield | ValidSource$ Opponent")
            .next()
            .unwrap()
            .replace(
                "ValidObject$ Permanent.inZoneBattlefield,Player",
                &format!("{object}$ Creature.YouCtrl+inZoneBattlefield | ValidCounterType$ TIME"),
            )
            .replace(
                "ValidSource$ You | Amount$ X",
                "ValidCounterType$ TIME | Amount$ X",
            );
        let mut sc = scene(&(script + "Oracle:Text."), A);
        sc.card(A, Battlefield, FIELD_NAME);
        sc.cards(A, Hand, &[CAT, "Test Rainfall"]);
        let mut s = Script::new(sc.build());
        s.cast(CAT).pay().pass_all();
        assert_eq!(time(&s, s.find(A, Battlefield, CAT).unwrap()), 6);
        s.cast("Test Rainfall").target_player(B).pay().pass_all();
        assert_eq!(poison(&s, B), 3);
    }
}

// D-2207. In a game without teams the recipient must be
// controlled by the replacement's controller (CR 102.4).
#[test]
fn your_team_control_on_entry_and_later_in_a_free_for_all() {
    let field="Name:Test Orchard
ManaCost:2
Types:Enchantment
R:Event$ AddCounter | ActiveZones$ Battlefield | ValidCard$ Permanent.YourTeamCtrl+inZoneBattlefield | ReplaceWith$ More
SVar:More:DB$ ReplaceCounter | ChooseCounter$ True | Amount$ N
SVar:N:ReplaceCount$CounterNum/Plus.1
Oracle:Text.";
    const C: PlayerId = PlayerId(2);
    for actor in [A, B, C] {
        let mut sc = Scenario::new(
            GameConfig::commander(3),
            forge_test_catalog(&[field, BODY, GIFT, POISON], &[]),
            2207,
        );
        for p in [A, B, C] {
            sc.library(p, "Forest", 10);
        }
        sc.turn(actor, Step::PrecombatMain);
        let enchantment = sc.card(A, Battlefield, "Test Orchard");
        sc.cards(actor, Hand, &[CAT, "Test Glass Beads", "Test Rainfall"]);
        let mut s = Script::new(sc.build());
        let words = rules_text(s.st.card_def(enchantment)).join(" ");
        assert!(words.contains("permanent you control"), "{words}");
        s.cast(CAT).pay().pass_all();
        let cat = s.find(actor, Battlefield, CAT).unwrap();
        assert_eq!(time(&s, cat), if actor == A { 4 } else { 3 });
        s.cast("Test Glass Beads")
            .target_object(enchantment)
            .pay()
            .pass_all();
        assert_eq!(time(&s, enchantment), 4);
        s.cast("Test Rainfall").target_player(A).pay().pass_all();
        assert_eq!(poison(&s, A), 3);
    }
    for bad in [
        "YourTeamCtrl+OppCtrl",
        "OppCtrl+YourTeamCtrl",
        "TheirTeamCtrl",
    ] {
        assert!(!forge_test_blockers(&field.replace("YourTeamCtrl", bad)).is_empty());
    }
}
