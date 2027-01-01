//! CR 118.9, 601.2, 702.119. See docs/rules-notes/d2402-granted-emerge.md.
use card_model::{OptionalCostKind, describe::rules_text};
use engine_core::{
    ChoiceKind, GameConfig, OptionDesc, PlayerId, Response, layers::chars, testing::Scenario,
    turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const WARDEN: &str = "Test Shale Warden";
const GIFT: &str = "Name:Test Shale Warden\nManaCost:4\nTypes:Creature Golem\nPT:3/3\n\
 K:Emerge:2\n\
 T:Mode$ SpellCast | ValidCard$ Card.Self | Execute$ Refill | TriggerDescription$ Text.\n\
 SVar:Refill:AB$ Draw | Cost$ ExileFromHand<1/All> | Defined$ You | NumCards$ 2\n\
 K:Flying\n\
 S:Mode$ Continuous | Affected$ Creature.YouCtrl+wasCast | AddKeyword$ Emerge:CardManaCost | AffectedZone$ Stack | EffectZone$ Battlefield | Description$ Text.\n\
 Oracle:Emerge {2}\\nWhen you cast this spell, you may exile your hand. If you do, draw two cards.\\nFlying\\nText.";
const BOAR: &str = "Test Shale Boar";
const CRITTER: &str = "Name:Test Shale Boar\nManaCost:4 G\nTypes:Creature Boar\nPT:4/4\nOracle:";
const KICK: &str = "Name:Test Shale Boar\nManaCost:4 G\nTypes:Creature Boar\nPT:4/4\nK:Kicker:1\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self+kicked | Execute$ Heal | TriggerDescription$ Text.\n\
 SVar:Heal:DB$ GainLife | LifeAmount$ 3\nOracle:Text.";
const RELIC: &str = "Name:Test Shale Relic\nManaCost:4 G\nTypes:Artifact\nOracle:";
const STOP: &str = "Name:Test Shale End\nManaCost:0\nTypes:Instant\nA:SP$ Counter | TargetType$ Spell | ValidTgts$ Card | SpellDescription$ Text.\nOracle:Text.";
fn scene(boar: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::free_for_all(2),
        forge_test_catalog(&[GIFT, boar, RELIC, STOP], &[]),
        2402,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Island", 12);
    }
    sc
}

#[test]
fn the_chosen_creature_can_grant_the_price_and_is_reserved_after_reload() {
    let mut sc = scene(CRITTER);
    let watcher = sc.card(A, Battlefield, WARDEN);
    sc.card(A, Battlefield, "Forest");
    sc.card(A, Hand, BOAR);
    sc.card(A, Hand, "Test Shale Relic");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(watcher)).join(" ");
    assert!(
        text.contains("emerge cost is equal to its mana cost"),
        "{text}"
    );
    assert!(!s.can_cast(BOAR));
    assert!(!s.can_cast_with("Test Shale Relic"));
    s.cast_with(BOAR);
    assert_eq!(s.options(), [OptionDesc::Card { card: watcher }]);
    s.respond(Response::Pick(vec![0]));
    let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
    for game in [&mut s, &mut replay] {
        game.pay();
        assert!(game.find(A, Graveyard, WARDEN).is_some());
        assert_eq!(chars(&game.st, game.st.stack[0].id).mana_value(), 5);
        game.pass_all();
        assert!(game.find(A, Battlefield, BOAR).is_some());
    }
    assert_eq!(save_json(&s.st), save_json(&replay.st));
}
#[test]
fn control_and_colored_mana_are_both_required() {
    for owner in [A, B] {
        let mut sc = scene(CRITTER);
        sc.card(owner, Battlefield, WARDEN);
        sc.card(A, Battlefield, BOAR);
        sc.card(A, Battlefield, if owner == A { "Island" } else { "Forest" });
        sc.card(A, Hand, BOAR);
        let s = Script::new(sc.build());
        assert!(!s.can_cast_with(BOAR));
    }
}
#[test]
fn emerge_sacrifice_does_not_replace_the_kicker_announcement() {
    let mut sc = scene(KICK);
    sc.card(A, Battlefield, WARDEN);
    sc.cards(A, Battlefield, &["Island", "Forest"]);
    sc.card(A, Hand, BOAR);
    let mut s = Script::new(sc.build());
    let life = s.st.player(A).life;
    s.cast_with(BOAR).respond(Response::Pick(vec![0]));
    assert_eq!(
        s.kind(),
        ChoiceKind::PayOptionalCost(OptionalCostKind::Kicker)
    );
    s.pick("pay", |_, o| matches!(o, OptionDesc::PayCost { .. }))
        .pay()
        .pass_all()
        .pass_all();
    assert_eq!(s.st.player(A).life, life + 3);
}
#[test]
fn x_remains_the_spell_choice_and_uses_the_sacrifices_discount() {
    let mut sc = scene(&CRITTER.replace("4 G", "X G"));
    sc.card(A, Battlefield, WARDEN);
    sc.card(A, Battlefield, "Forest");
    sc.card(A, Hand, BOAR);
    let mut s = Script::new(sc.build());
    s.cast_with(BOAR).respond(Response::Pick(vec![0]));
    assert_eq!(s.kind(), ChoiceKind::ChooseX);
    assert!(engine_core::step(&mut s.st, Response::Number(5)).is_err());
    s.respond(Response::Number(4)).pay();
    assert_eq!(chars(&s.st, s.st.stack[0].id).mana_value(), 5);
}
#[test]
fn cast_trigger_can_exile_an_empty_hand_or_be_declined() {
    for (cards, accept) in [(0, true), (3, true), (3, false)] {
        let mut sc = scene(CRITTER);
        sc.cards(A, Battlefield, &["Island"; 4]);
        sc.card(A, Hand, WARDEN);
        for _ in 0..cards {
            sc.card(A, Hand, BOAR);
        }
        let mut s = Script::new(sc.build());
        s.cast(WARDEN).pay().pass_all();
        assert_eq!(s.kind(), ChoiceKind::MayAbility);
        s.pick("choose", |_, o| {
            matches!(
                (o, accept),
                (OptionDesc::Accept, true) | (OptionDesc::Decline, false)
            )
        });
        assert_eq!(
            s.st.zones.list(Hand, A).len(),
            if accept { 2 } else { cards }
        );
        assert_eq!(
            s.st.zones.list(Exile, A).len(),
            if accept { cards } else { 0 }
        );
        assert!(s.st.zones.list(Graveyard, A).is_empty());
        assert_eq!(s.st.stack.len(), 1);
        s.pass_all();
        assert!(s.find(A, Battlefield, WARDEN).is_some());
    }
}
#[test]
fn countering_the_spell_leaves_the_cast_trigger() {
    let mut sc = scene(CRITTER);
    sc.cards(A, Battlefield, &["Island"; 4]);
    sc.card(A, Hand, WARDEN);
    sc.card(B, Hand, "Test Shale End");
    let mut s = Script::new(sc.build());
    s.cast(WARDEN).pay().pass();
    let spell = s.st.stack[0].id;
    s.cast("Test Shale End")
        .target_object(spell)
        .pass_all()
        .pass_all();
    assert!(s.find(A, Graveyard, WARDEN).is_some());
    s.pick("exile", |_, o| matches!(o, OptionDesc::Accept));
    assert_eq!(s.st.zones.list(Hand, A).len(), 2);
}
#[test]
fn unsupported_grant_and_draw_forms_are_blocked() {
    for bad in [
        GIFT.replace("Creature.YouCtrl", "Creature.OppCtrl"),
        GIFT.replace("AffectedZone$ Stack", "AffectedZone$ Hand"),
        GIFT.replace("Emerge:CardManaCost", "Emerge:3"),
        GIFT.replace("you may exile your hand", "you may exile a card"),
        GIFT.replace("Defined$ You", "Defined$ Opponent"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
#[test]
fn a_granted_price_and_the_creatures_printed_emerge_are_separate_alternatives() {
    let mut sc = scene(CRITTER);
    sc.card(A, Battlefield, WARDEN);
    let spell = sc.card(A, Hand, WARDEN);
    let mut s = Script::new(sc.build());
    let choices: Vec<_> = s
        .options()
        .iter()
        .filter_map(|o| match o {
            OptionDesc::CastWith { card, ability, .. } if *card == spell => Some(ability.granted),
            _ => None,
        })
        .collect();
    assert_eq!(choices, [false, true]);
    s.pick(
        "granted",
        |_, o| matches!(o,OptionDesc::CastWith {ability,..} if ability.granted),
    )
    .respond(Response::Pick(vec![0]))
    .pass_all();
    assert_eq!(s.kind(), ChoiceKind::MayAbility);
    s.pick("decline", |_, o| matches!(o, OptionDesc::Decline))
        .pass_all();
    assert!(s.find(A, Battlefield, WARDEN).is_some());
    assert!(s.find(A, Graveyard, WARDEN).is_some());
}
