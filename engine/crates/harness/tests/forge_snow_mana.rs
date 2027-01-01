//! D-1417. Snow describes the source. Each unit actually spent counts once.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, mana::ManaType::Green,
    player_view, testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{
    forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script,
    text::option_line,
};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const SEARCH: &str = "Name:Test Snow Atlas\nManaCost:G\nTypes:Snow Sorcery\n\
A:SP$ ChangeZone | Origin$ Library | Destination$ Hand | ChangeType$ Permanent.Snow,Legendary,Saga | ChangeNum$ 1 | SubAbility$ Warm | SpellDescription$ Text.\n\
SVar:Warm:DB$ GainLife | Defined$ You | LifeAmount$ Paid\nSVar:Paid:Count$CastTotalManaSpent Snow\nOracle:Search your library for a matching card, reveal it, put it into your hand, then shuffle.";
const LOOK: &str = "Name:Test Snow Lens\nManaCost:2\nTypes:Snow Instant\nA:SP$ Scry | ScryNum$ Paid | SubAbility$ Take | SpellDescription$ Text.\nSVar:Take:DB$ Draw | NumCards$ 1\nSVar:Paid:Count$CastTotalManaSpent Snow\nOracle:Text.";
const BURN: &str = "Name:Test Snow Flare\nManaCost:2\nTypes:Snow Sorcery\n\
A:SP$ DealDamage | ValidTgts$ Creature | NumDmg$ 1 | SubAbility$ Fuel | SpellDescription$ Text.\n\
SVar:Fuel:DB$ Mana | Produced$ C | Amount$ Paid | PersistentMana$ True\nSVar:Paid:Count$CastTotalManaSpent Snow\nOracle:Text.";
const CHIP: &str = "Name:Test Ice Shard\nManaCost:1\nTypes:Snow Artifact\nA:AB$ Mana | Cost$ T Sac<1/CARDNAME> | Produced$ G | SpellDescription$ Text.\nOracle:Text.";
const CAVE: &str = "Name:Test Frozen Cavern\nManaCost:no cost\nTypes:Snow Land\nA:AB$ Mana | Cost$ T | Produced$ G | Amount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const SAGA: &str = "Name:Test Dawn Song\nManaCost:1\nTypes:Enchantment Saga\nK:Chapter:2:Read,Read\nSVar:Read:DB$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:Text.";
const BIRD: &str =
    "Name:Test White Owl\nManaCost:1\nTypes:Legendary Creature Bird\nPT:2/4\nOracle:";
const COPY: &str = "Name:Test Snow Echo\nManaCost:0\nTypes:Instant\nA:SP$ CopySpellAbility | ValidTgts$ Instant,Sorcery | TargetType$ Spell | SpellDescription$ Text.\nOracle:Text.";
const KILL: &str = "Name:Test Sudden Thaw\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const ATLAS: &str = "Test Snow Atlas";
const SHARD: &str = "Test Ice Shard";
const CAVERN: &str = "Test Frozen Cavern";
const LENS: &str = "Test Snow Lens";
const FLARE: &str = "Test Snow Flare";
const OWL: &str = "Test White Owl";
fn scene() -> Scenario {
    for text in [LOOK, BURN] {
        assert_eq!(forge_test_blockers(text), Vec::<String>::new(), "{text}");
    }
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(
            &[SEARCH, LOOK, BURN, CHIP, CAVE, SAGA, BIRD, COPY, KILL],
            &[],
        ),
        1417,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 10);
    }
    sc.cards(
        A,
        Hand,
        &[ATLAS, LENS, FLARE, "Test Snow Echo", "Test Sudden Thaw"],
    );
    sc
}
#[test]
fn choose_same_color_after_sacrifice_and_pay_only_for_the_unit_used() {
    for snow in [false, true] {
        let mut sc = scene();
        sc.cards(A, Battlefield, &[SHARD, "Forest"]);
        sc.cards(A, Library, &[SHARD, OWL, "Test Dawn Song", LENS]);
        let mut s = Script::new(sc.build());
        let text = rules_text(s.st.card_def(s.find(A, Hand, ATLAS).unwrap())).join(" ");
        assert!(
            text.contains("{S}") && text.contains("snow permanent") && text.contains("Saga"),
            "{text}"
        );
        s.tap(SHARD, Green).tap("Forest", Green).cast(ATLAS);
        assert_eq!(s.kind(), ChoiceKind::SpendMana { mana: Green });
        let view = player_view(&s.st, A);
        assert!(matches!(s.options()[1],OptionDesc::PoolMana{origin,..} if origin.snow));
        assert!(option_line(&view, &s.options()[1]).contains("snow"));
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            g.respond(Response::Allocate(if snow {
                vec![0, 1]
            } else {
                vec![1, 0]
            }));
            assert_eq!(g.st.stack[0].facts.paid_from.snow, u32::from(snow));
            g.pass_all();
            assert_eq!(g.kind(), ChoiceKind::SearchLibrary);
            assert_eq!(g.options().len(), 3);
            assert!(!g.has(|s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)==LENS)));
            if snow {
                g.respond(Response::Pick(vec![]));
            } else {
                g.pick(
                    "take saga",
                    |s, o| matches!(o,OptionDesc::Card{card} if s.name(*card)=="Test Dawn Song"),
                );
            }
            assert_eq!(g.count(|e| matches!(e, Event::Shuffled { .. })), 1);
            assert_eq!(g.st.player(A).life, 40 + i32::from(snow));
        }
        assert_eq!(s.st.state_hash(), replay.st.state_hash());
    }
}
#[test]
fn generic_costs_count_units_and_spell_copies_spend_nothing() {
    let mut sc = scene();
    sc.card(A, Battlefield, CAVERN);
    let mut s = Script::new(sc.build());
    s.tap(CAVERN, Green).cast(LENS);
    assert_eq!(s.st.stack[0].facts.paid_from.snow, 2);
    s.cast("Test Snow Echo").target(LENS).pass_all();
    assert_eq!(s.st.stack.last().unwrap().facts.paid_from.snow, 0);
    s.pass_all();
    assert_eq!(s.count(|e| matches!(e, Event::Drew { player: A, .. })), 1);
    s.pass_all();
    assert_eq!(s.kind(), ChoiceKind::ScryBottom);
    assert_eq!(s.options().len(), 2);
}
#[test]
fn a_snow_spell_can_produce_snow_mana_but_a_copy_and_illegal_target_produce_none() {
    for remove in [false, true] {
        let mut sc = scene();
        sc.card(A, Battlefield, CAVERN);
        let owl = sc.card(B, Battlefield, OWL);
        let mut s = Script::new(sc.build());
        s.tap(CAVERN, Green).cast(FLARE).target_object(owl);
        if remove {
            s.cast("Test Sudden Thaw").target_object(owl).pass_all();
        } else {
            s.cast("Test Snow Echo").target(FLARE).pass_all().pass_all();
            assert_eq!(s.st.object(owl).damage_marked, 1);
        }
        assert_eq!(s.st.player(A).mana_pool.total(), 0);
        s.pass_all();
        assert_eq!(s.st.player(A).mana_pool.total(), if remove { 0 } else { 2 });
        if !remove {
            s.pass_all();
            assert_eq!(s.st.player(A).mana_pool.total(), 2);
            s.cast(LENS).pay();
            assert_eq!(s.st.stack[0].facts.paid_from.snow, 2);
        }
    }
}
#[test]
fn unrecognized_expressions_remain_blocked() {
    for bad in [
        SEARCH
            .replace(",Saga", "")
            .replace("Spent Snow", "Spent Snow.YouCtrl"),
        LOOK.replace("Spent Snow", "Spent Land"),
        BURN.replace("PersistentMana$ True", "PersistentMana$ False"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty());
    }
}

// D-2740. See docs/rules-notes/d2740-snow-return.md.
const WINTER: &str = "Name:Test Winter\nManaCost:2\nTypes:Snow Sorcery\n\
    A:SP$ Charm | Choices$ Beasts,Walkers | SubAbility$ Tail\n\
    SVar:Beasts:DB$ DestroyAll | ValidCards$ Creature | SubAbility$ Rise | SpellDescription$ Text.\n\
    SVar:Walkers:DB$ DestroyAll | ValidCards$ Planeswalker | SubAbility$ Rise | SpellDescription$ Text.\n\
    SVar:Rise:DB$ ChangeZone | Origin$ Graveyard | Destination$ Battlefield | Hidden$ True | Mandatory$ True | ChangeType$ Creature.YouOwn+cmcLEPaid,Planeswalker.YouOwn+cmcLEPaid | ChangeTypeDesc$ Text.\n\
    SVar:Tail:DB$ Cleanup | SpellDescription$ Text.\n\
    SVar:Paid:Count$CastTotalManaSpent Snow\nOracle:Choose one. Return a card from your graveyard.";
const GUIDE: &str = "Name:Test Ice Guide\nManaCost:2\nTypes:Legendary Planeswalker Ajani\nLoyalty:4\nA:AB$ GainLife | Cost$ AddCounter<1/LOYALTY> | Planeswalker$ True | LifeAmount$ 1 | SpellDescription$ Text.\nOracle:Text.";
const GIANT: &str = "Name:Test Ice Bear\nManaCost:3\nTypes:Creature Bear\nPT:3/3\nOracle:";
const SMALL: &str = "Name:Test Ice Mouse\nManaCost:X\nTypes:Creature Mouse\nPT:1/2\nOracle:";
fn winter() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&[WINTER, GUIDE, GIANT, SMALL, BIRD, CAVE, CHIP, COPY], &[]),
        2740,
    );
    sc.turn(A, Step::PrecombatMain);
    for p in [A, B] {
        sc.library(p, "Forest", 5);
    }
    sc.card(A, Hand, "Test Winter");
    sc
}

#[test]
fn choose_the_mode_before_payment_and_the_card_only_after_destruction() {
    for mode in [0, 1] {
        let (dying, other) = if mode == 0 {
            (OWL, "Test Ice Guide")
        } else {
            ("Test Ice Guide", OWL)
        };
        let mut sc = winter();
        sc.card(A, Battlefield, CAVERN);
        let id = sc.card(A, Battlefield, dying);
        if mode == 1 {
            sc.counters(id, card_model::CounterKind::LOYALTY, 4);
        }
        sc.cards(A, Graveyard, &[other, "Test Ice Bear", SHARD]);
        sc.card(B, Graveyard, dying);
        let mut s = Script::new(sc.build());
        s.tap(CAVERN, Green).cast("Test Winter").mode(mode).pay();
        assert_eq!(s.st.stack[0].facts.paid_from.snow, 2);
        s.pass_all();
        assert_eq!((s.kind(), s.who()), (ChoiceKind::ChooseCards, A));
        assert_eq!(s.options().len(), 2);
        assert!(s.find(A, Graveyard, dying).is_some());
        for name in [dying, other] {
            let mut g = Script::new(load_json(&save_json(&s.st)).unwrap());
            g.pick(
                "return",
                |g, o| matches!(o,OptionDesc::Card{card} if g.name(*card)==name),
            );
            assert_ne!(g.find(A, Battlefield, name).unwrap(), id);
            assert!(g.find(B, Graveyard, dying).is_some());
            assert!(g.find(A, Graveyard, "Test Ice Bear").is_some());
        }
    }
}

#[test]
fn no_destruction_required_and_zero_mana_still_returns_a_zero_value_card() {
    for snow in [false, true] {
        let mut sc = winter();
        sc.cards(A, Battlefield, &["Forest"; 2]);
        if snow {
            sc.card(A, Battlefield, SHARD);
        }
        sc.cards(A, Graveyard, &["Test Ice Mouse", OWL]);
        let mut s = Script::new(sc.build());
        if snow {
            s.tap(SHARD, Green).pay();
        }
        s.cast("Test Winter").mode(1).pay();
        assert_eq!(s.st.stack[0].facts.paid_from.snow, u32::from(snow));
        s.pass_all();
        if snow {
            s.pick(
                "one mana",
                |g, o| matches!(o,OptionDesc::Card{card} if g.name(*card)==OWL),
            );
        }
        assert!(
            s.find(A, Battlefield, if snow { OWL } else { "Test Ice Mouse" })
                .is_some()
        );
    }
}

#[test]
fn copies_share_the_mode_but_spent_no_snow_mana() {
    let mut sc = winter();
    sc.card(A, Battlefield, CAVERN);
    sc.card(A, Battlefield, OWL);
    sc.card(A, Hand, "Test Snow Echo");
    sc.card(A, Graveyard, "Test Ice Mouse");
    let mut s = Script::new(sc.build());
    s.tap(CAVERN, Green).cast("Test Winter").mode(0).pay();
    s.cast("Test Snow Echo")
        .target("Test Winter")
        .pass_all()
        .pass_all();
    assert!(s.find(A, Battlefield, "Test Ice Mouse").is_some());
    assert!(s.find(A, Graveyard, OWL).is_some());
    s.pass_all().pick(
        "one mana",
        |g, o| matches!(o,OptionDesc::Card{card} if g.name(*card)==OWL),
    );
    assert!(s.find(A, Battlefield, OWL).is_some());
}
#[test]
fn common_modal_description_cannot_hide_an_extra_instruction() {
    for bad in [
        WINTER.replace("DB$ Cleanup", "DB$ GainLife | LifeAmount$ 4"),
        WINTER.replace("DB$ Cleanup", "DB$ Cleanup | ClearRemembered$ True"),
        WINTER.replace("Creature | SubAbility$ Rise", "Creature"),
        WINTER.replace("cmcLEPaid", "cmcEQPaid"),
        WINTER.replace("Spent Snow", "Spent Snow.Artifact"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
