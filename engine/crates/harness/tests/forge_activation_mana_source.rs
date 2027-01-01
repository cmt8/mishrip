//! D-2607. See docs/rules-notes/d2607-activated-grants.md.
use card_model::{
    AbilityId, CounterKind,
    ManaType::{self, *},
    describe::rules_text,
};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const NAME: &str = "Test Glass Elf";
const SOURCE:&str="Name:Test Glass Elf
ManaCost:3
Types:Creature Elf
PT:2/3
S:Mode$ ManaConvert | ValidPlayer$ You | ValidCard$ Card.Self | ValidSA$ Activated | ManaConversion$ Blue->AnyColor
A:AB$ Effect | ValidTgts$ Creature | Cost$ U | TgtZone$ Battlefield | RememberLKI$ Targeted | StaticAbilities$ Borrow | Duration$ UntilHostLeavesPlayOrEOT | SpellDescription$ Text.
SVar:Borrow:Mode$ Continuous | Affected$ Card.EffectSource | GainsAbilitiesOfDefined$ RememberedLKI
Oracle:Text.";
#[test]
fn source_mana_conversion_checks_every_parameter() {
    let valid = forge_test_blockers(SOURCE);
    assert!(valid.is_empty(), "{valid:?}");
    for (extra, expected) in [
        ("ValidSpell$ Spell", "param:static ManaConvert.ValidSpell"),
        (
            "ManaConversion$ AnyType->AnyType",
            "param:static ManaConvert.ManaConversion (twice)",
        ),
    ] {
        let card = SOURCE.replace("Blue->AnyColor", &format!("Blue->AnyColor | {extra}"));
        let blocked = forge_test_blockers(&card);
        assert!(
            blocked.iter().any(|cause| cause == expected),
            "{extra}: {blocked:?}"
        );
    }
}

const SEED:&str="Name:Test Seed Bear
ManaCost:2
Types:Creature Bear
PT:2/2
K:Vigilance
A:AB$ PutCounter | Cost$ R | CounterType$ P1P1 | CounterNum$ 1 | ActivationLimit$ 1 | SpellDescription$ Text.
Oracle:Text.";
const FILTER: &str = "Name:Test Spring Elf
ManaCost:2
Types:Creature Elf
PT:1/2
A:AB$ Mana | Cost$ R T | Produced$ W W | SpellDescription$ Text.
Oracle:Text.";
const KILL: &str = "Name:Test Sweep
ManaCost:0
Types:Instant
A:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.
Oracle:Text.";
const WORD: &str = "Name:Test Summer Day
ManaCost:W W
Types:Instant
A:SP$ GainLife | LifeAmount$ 1 | SpellDescription$ Text.
Oracle:Text.";
const LENS:&str="Name:Test Lens
ManaCost:3
Types:Artifact
S:Mode$ ManaConvert | ValidPlayer$ You | ValidCard$ Card.Self | ValidSA$ Activated | ManaConversion$ AnyType->AnyColor
S:Mode$ Continuous | AffectedDefined$ Self | EffectZone$ Battlefield | GainsAbilitiesOf$ Land
Oracle:Text.";
const MAYOR:&str="Name:Test Mayor
ManaCost:2
Types:Creature Human
PT:2/2
S:Mode$ CantBeActivated | AffectedZone$ Battlefield | ValidCard$ Land.OppCtrl | ValidSA$ Activated.!ManaAbility
S:Mode$ Continuous | AffectedDefined$ Self | EffectZone$ Battlefield | GainsAbilitiesOf$ Land.OppCtrl | GainsValidAbilities$ Activated.!ManaAbility
S:Mode$ ManaConvert | ValidPlayer$ You | ValidCard$ Card.Self | ValidSA$ Activated | ManaConversion$ AnyType->AnyType
Oracle:Text.";
const HILL: &str = "Name:Test Hill
ManaCost:no cost
Types:Land
A:AB$ GainLife | Cost$ R | LifeAmount$ 2 | SpellDescription$ Text.
A:AB$ Mana | Cost$ T | Produced$ G | SpellDescription$ Text.
Oracle:Text.";

fn setup(cards: &[&str], floating: &[ManaType]) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::constructed_1v1(),
        forge_test_catalog(cards, &[]),
        2607,
    );
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.turn(A, Step::PrecombatMain);
    for t in floating {
        sc.st.players[0].mana_pool.add(*t, 1);
    }
    sc
}
fn activate(s: &mut Script, source: ObjectId, id: AbilityId) {
    s.pick("activate", |_, o| {
        *o == OptionDesc::ActivateAbility {
            source,
            ability: id,
        }
    });
}
fn gain(s: &mut Script, source: ObjectId, target: ObjectId) {
    s.pick("learn",|_,o|matches!(o,OptionDesc::ActivateAbility{source:id,ability} if *id==source && ability.gained_from.is_none())).target_object(target).pay().pass_all();
}
fn available(s: &Script, id: ObjectId) -> Vec<AbilityId> {
    s.options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::ActivateAbility { source, ability } if *source == id => Some(*ability),
            _ => None,
        })
        .collect()
}
fn borrowed(s: &Script, id: ObjectId) -> Vec<AbilityId> {
    available(s, id)
        .into_iter()
        .filter(|a| a.gained_from.is_some())
        .collect()
}

#[test]
fn snapshot_acquires_only_activated_abilities_and_uses_the_recipients_own_resources() {
    let mut sc = setup(&[SOURCE, SEED, KILL], &[Blue; 4]);
    let id = sc.card(A, Battlefield, NAME);
    let donor = sc.card(B, Battlefield, "Test Seed Bear");
    sc.card(A, Hand, "Test Sweep");
    let mut s = Script::new(sc.build());
    let words = rules_text(s.st.card_def(id)).join(" ");
    assert!(
        words.contains("activated abilities of target creature") && words.contains("blue mana"),
        "{words}"
    );
    gain(&mut s, id, donor);
    gain(&mut s, id, donor);
    let ids = borrowed(&s, id);
    assert_eq!(ids.len(), 2);
    assert_ne!(ids[0], ids[1]);
    assert!(!chars(&s.st, id).has(card_model::Keyword::Vigilance));
    s.cast("Test Sweep").target_object(donor).pay().pass_all();
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        for &a in &ids {
            activate(g, id, a);
            g.pay().pass_all();
            assert!(!available(g, id).contains(&a));
        }
        assert_eq!(g.st.object(id).counters_of(CounterKind::PlusOne), 2);
        assert!(g.st.player(A).mana_pool.total() == 0);
        assert!(
            g.events
                .iter()
                .any(|e| matches!(e,Event::ManaPaid{player:A,mana,..} if mana==&[Blue]))
        );
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn target_can_be_self_and_repeated_grants_have_independent_limits() {
    let mut sc = setup(&[SOURCE, SEED], &[Blue; 8]);
    let id = sc.card(A, Battlefield, NAME);
    let donor = sc.card(B, Battlefield, "Test Seed Bear");
    let mut s = Script::new(sc.build());
    gain(&mut s, id, donor);
    gain(&mut s, id, donor);
    gain(&mut s, id, id);
    let card = s.st.object(donor).card;
    let ids: Vec<_> = borrowed(&s, id)
        .into_iter()
        .filter(|a| a.card == card)
        .collect();
    assert_eq!(ids.len(), 4);
    for a in ids {
        activate(&mut s, id, a);
        s.pay().pass_all();
    }
    assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 4);
    for _ in 0..24 {
        if s.st.turn.active != A {
            break;
        }
        match s.kind() {
            ChoiceKind::Priority => {
                s.pass_all();
            }
            ChoiceKind::DeclareAttackers => {
                s.respond(Response::Pick(vec![]));
            }
            _ => panic!("{:?}", s.kind()),
        }
    }
    assert_eq!(s.st.turn.active, B);
    assert!(
        chars(&s.st, id)
            .abilities
            .iter()
            .all(|a| a.gained_from.is_none())
    );
}

#[test]
fn neither_departed_recipient_nor_illegal_donor_grants_abilities() {
    for drop_source in [false, true] {
        let mut sc = setup(&[SOURCE, SEED, KILL], &[Blue; 2]);
        let id = sc.card(A, Battlefield, NAME);
        let donor = sc.card(B, Battlefield, "Test Seed Bear");
        sc.card(A, Hand, "Test Sweep");
        let mut s = Script::new(sc.build());
        s.activate(NAME)
            .target_object(donor)
            .pay()
            .cast("Test Sweep")
            .target_object(if drop_source { id } else { donor })
            .pay()
            .pass_all()
            .pass_all();
        assert!(s.st.continuous.is_empty());
        assert!(borrowed(&s, id).is_empty());
    }
}

#[test]
fn only_this_permanent_can_use_the_named_color_and_colorless_requirements_remain() {
    for (fund, cost, legal) in [
        (Green, "R", false),
        (Blue, "R", true),
        (Blue, "C", false),
        (Colorless, "C", true),
    ] {
        let donor = SEED.replace("Cost$ R", &format!("Cost$ {cost}"));
        let mut sc = setup(&[SOURCE, &donor], &[Blue, fund]);
        let id = sc.card(A, Battlefield, NAME);
        let other = sc.card(A, Battlefield, "Test Seed Bear");
        let donor = sc.card(B, Battlefield, "Test Seed Bear");
        let mut s = Script::new(sc.build());
        gain(&mut s, id, donor);
        assert_eq!(!borrowed(&s, id).is_empty(), legal);
        assert_eq!(!available(&s, other).is_empty(), fund == Colorless);
    }
}

#[test]
fn split_substitutes_preserve_actual_types_and_can_resume_mid_payment() {
    let donor = SEED.replace("Cost$ R", "Cost$ W U R C");
    let mut sc = setup(
        &[SOURCE, &donor],
        &[Blue, Blue, Blue, Blue, White, Red, Colorless],
    );
    let id = sc.card(A, Battlefield, NAME);
    let donor = sc.card(B, Battlefield, "Test Seed Bear");
    let mut s = Script::new(sc.build());
    gain(&mut s, id, donor);
    let a = borrowed(&s, id)[0];
    activate(&mut s, id, a);
    s.pay();
    assert_eq!(s.kind(), ChoiceKind::SpendMana { mana: White });
    s.respond(Response::Allocate(vec![0, 1]));
    assert_eq!(s.kind(), ChoiceKind::SpendMana { mana: Red });
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.respond(Response::Allocate(vec![1, 0]));
        assert!(g.events.iter().any(
            |e| matches!(e,Event::ManaPaid{player:A,mana,..} if mana==&[Blue,Blue,Red,Colorless])
        ));
        g.pass_all();
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn nested_mana_abilities_can_spend_only_their_own_permissions() {
    for (learn, land, can) in [
        (true, "Island", true),
        (false, "Island", false),
        (true, "Forest", false),
    ] {
        let mut sc = setup(&[SOURCE, FILTER, WORD], &[Blue]);
        let id = sc.card(A, Battlefield, NAME);
        let donor = sc.card(if learn { B } else { A }, Battlefield, "Test Spring Elf");
        sc.card(A, Hand, "Test Summer Day");
        sc.card(A, Battlefield, land);
        let mut s = Script::new(sc.build());
        if learn {
            gain(&mut s, id, donor);
        }
        assert_eq!(s.can_cast("Test Summer Day"), can);
        if can {
            s.cast("Test Summer Day")
                .tap("Island", Blue)
                .tap(NAME, White)
                .pay()
                .pass_all();
            assert_eq!(s.st.player(A).life, 21);
            assert!(s.st.object(id).tapped);
            assert!(!s.st.object(donor).tapped);
        }
    }
}

#[test]
fn mana_ability_offers_native_and_substitute_choices_when_both_can_finish() {
    let mut sc = setup(&[SOURCE, FILTER, WORD], &[Blue, Blue, Red]);
    let id = sc.card(A, Battlefield, NAME);
    let donor = sc.card(B, Battlefield, "Test Spring Elf");
    sc.card(A, Hand, "Test Summer Day");
    let mut s = Script::new(sc.build());
    gain(&mut s, id, donor);
    s.cast("Test Summer Day").tap(NAME, White);
    assert!(s.options().contains(&OptionDesc::Mana { mana: Blue }));
    assert!(s.options().contains(&OptionDesc::Mana { mana: Red }));
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for (g, used, spare) in [(&mut s, Blue, Red), (&mut replay, Red, Blue)] {
        g.pick("color", |_, o| *o == OptionDesc::Mana { mana: used })
            .pay()
            .pass_all();
        assert_eq!(g.st.player(A).mana_pool.amounts[spare.index()], 1);
        assert_eq!(g.st.player(A).life, 21);
    }
}

#[test]
fn any_color_and_any_type_differ_on_colorless_costs_and_live_donors() {
    for (card, name, cost, allowed, mana) in [
        (LENS, "Test Lens", "R", true, true),
        (LENS, "Test Lens", "C", false, true),
        (MAYOR, "Test Mayor", "C", true, false),
    ] {
        let hill = HILL.replace("Cost$ R", &format!("Cost$ {cost}"));
        let mut sc = setup(&[card, &hill], &[Blue]);
        let source = sc.card(A, Battlefield, name);
        sc.card(B, Battlefield, "Test Hill");
        let mut s = Script::new(sc.build());
        let offered = borrowed(&s, source);
        assert_eq!(!offered.is_empty(), allowed);
        assert_eq!(
            s.has(
                |_, o| matches!(o,OptionDesc::TapForMana{source:id,mana:Green,..} if *id==source)
            ),
            mana
        );
        if allowed {
            activate(&mut s, source, offered[0]);
            s.pay().pass_all();
            assert_eq!(s.st.player(A).life, 22);
        }
    }
}

#[test]
fn reject_unknown_mana_conversions_and_non_snapshot_grants() {
    for bad in [
        SOURCE.replace("Blue->AnyColor", "Blue->AnyType"),
        SOURCE.replace("ValidSA$ Activated", "ValidSA$ Spell"),
        SOURCE.replace("RememberLKI$ Targeted", "RememberLKI$ Self"),
        SOURCE.replace("UntilHostLeavesPlayOrEOT", "Permanent"),
        SOURCE.replace("Card.EffectSource", "Card.IsRemembered"),
        SOURCE.replace("ValidPlayer$ You", "ValidPlayer$ Opponent"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}

#[test]
fn restricted_blue_can_cover_a_colored_symbol_but_not_the_generic_part() {
    let silo = "Name:Test Ice Tower
ManaCost:2
Types:Artifact
A:AB$ Mana | Cost$ T | Produced$ U | RestrictValid$ CantPayGenericCosts | SpellDescription$ Text.
Oracle:Text.";
    let bear = SEED.replace("Cost$ R", "Cost$ 1 R");
    for ordinary in [false, true] {
        let mut sc = setup(&[SOURCE, &bear, silo], &[Blue]);
        let id = sc.card(A, Battlefield, NAME);
        let donor = sc.card(B, Battlefield, "Test Seed Bear");
        sc.card(A, Battlefield, "Test Ice Tower");
        sc.card(
            A,
            Battlefield,
            if ordinary { "Forest" } else { "Test Ice Tower" },
        );
        let mut s = Script::new(sc.build());
        gain(&mut s, id, donor);
        let options = borrowed(&s, id);
        assert_eq!(!options.is_empty(), ordinary);
        if ordinary {
            activate(&mut s, id, options[0]);
            s.tap("Test Ice Tower", Blue)
                .tap("Forest", Green)
                .pay()
                .pass_all();
            assert_eq!(s.st.object(id).counters_of(CounterKind::PlusOne), 1);
        }
    }
}
